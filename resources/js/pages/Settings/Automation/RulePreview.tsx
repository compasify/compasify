import { FlaskConical } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { type TranslationKey, useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { AutomationRuleDto } from '@/types/automation';

export const previewCopy = {
    en: {
        title: 'Test rule',
        hint: 'Simulate this draft on an issue you can view, using your access. No actions are executed or saved.',
        unsupported: 'Test runs are available for issue created, transitioned, field changed, and comment added.',
        issueKey: 'Test issue key',
        watchedFields: 'Watched field keys (comma-separated)',
        watchedFieldsHint: 'Leave blank to match any changed field.',
        changedFields: 'Simulated changed field keys (comma-separated)',
        transitionHint: 'The test issue’s current status is used as the transition destination.',
        run: 'Run test',
        running: 'Running test…',
        matched: 'Matched',
        passed: 'Passed',
        not_matched: 'Did not match',
        resolved: 'Visible issues found',
        actions: 'Planned actions, in order',
        blocked: 'Blocked by permissions',
        noActions: 'No actions planned.',
        unavailableIssue: 'No issue you can view matches that key in this rule’s scope.',
        invalidDraft: 'Check the rule and test inputs, then try again.',
    },
    vi: {
        title: 'Chạy thử quy tắc',
        hint: 'Mô phỏng bản nháp trên công việc bạn có quyền xem. Chạy thử không thực thi hay lưu hành động.',
        unsupported: 'Có thể chạy thử các sự kiện tạo công việc, chuyển trạng thái, đổi trường và thêm bình luận.',
        issueKey: 'Mã công việc kiểm thử',
        watchedFields: 'Mã các trường theo dõi (phân cách bằng dấu phẩy)',
        watchedFieldsHint: 'Để trống để nhận thay đổi ở mọi trường.',
        changedFields: 'Mã các trường giả lập thay đổi (phân cách bằng dấu phẩy)',
        transitionHint: 'Chạy thử dùng trạng thái hiện tại của công việc làm trạng thái đích.',
        run: 'Chạy thử',
        running: 'Đang chạy thử…',
        matched: 'Khớp',
        passed: 'Đạt',
        not_matched: 'Không khớp',
        resolved: 'Số công việc có thể xem',
        actions: 'Hành động dự kiến theo thứ tự',
        blocked: 'Không đủ quyền thực hiện',
        noActions: 'Không có hành động dự kiến.',
        unavailableIssue: 'Không tìm thấy công việc bạn có quyền xem với mã này trong phạm vi quy tắc.',
        invalidDraft: 'Kiểm tra quy tắc và dữ liệu kiểm thử rồi thử lại.',
    },
};

const issueTriggers = ['issue_created', 'issue_transitioned', 'field_value_changed', 'comment_added'];

const nodeLabels: Record<string, TranslationKey> = {
    jql: 'ui.condJql',
    issue_fields: 'ui.condIssueFields',
    user_condition: 'ui.condUserCondition',
    related_issues: 'ui.condRelatedIssues',
    parent: 'ui.branchParent',
    sub_tasks: 'ui.branchSubtasks',
    epic_stories: 'ui.branchEpicChildren',
    linked_issues: 'ui.branchLinkedIssues',
    edit_issue: 'ui.actEditIssue',
    transition_issue: 'ui.actTransitionIssue',
    assign: 'ui.actAssignFull',
    create_subtasks: 'ui.actCreateSubtasks',
    add_comment: 'ui.actAddComment',
    send_email: 'ui.actSendEmail',
    send_webhook: 'ui.actSendWebhookFull',
    send_chat_message: 'enterpriseIntegrations.automation.actSendChatMessage',
    create_confluence_page: 'enterpriseIntegrations.automation.actCreateConfluencePage',
    plugin_action: 'integrations.automation.actPluginAction',
};

type Draft = Pick<AutomationRuleDto, 'project_id' | 'trigger_type' | 'trigger_config' | 'rule_tree'>;

interface Preview {
    steps: Array<{
        step: string;
        status: 'matched' | 'passed' | 'not_matched' | 'resolved';
        condition_type?: string;
        relation?: string;
        related_count?: number;
    }>;
    actions: Array<{ type: string | null; target_issue_key: string | null; blocked: boolean }>;
}

export function RulePreview({ basePath, draft }: { basePath: string; draft: Draft }) {
    const { t, locale } = useTranslation();
    const copy = previewCopy[locale];
    const [issueKey, setIssueKey] = useState('');
    const [changedFields, setChangedFields] = useState('');
    const [running, setRunning] = useState(false);
    const [response, setResponse] = useState<{ input: string; data?: Preview; error?: string }>();
    const supported = issueTriggers.includes(draft.trigger_type);
    const isFieldChange = draft.trigger_type === 'field_value_changed';
    const input = JSON.stringify({
        ...draft,
        issue_key: issueKey.trim(),
        changed_fields: isFieldChange ? changedFields.trim() : null,
    });
    const currentResponse = response?.input === input ? response : undefined;
    const label = (node: string) => (Object.hasOwn(nodeLabels, node) ? t(nodeLabels[node]) : node);

    async function runTest(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        setResponse(undefined);
        setRunning(true);
        try {
            const result = await fetch(`${basePath}/preview`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: input,
            });
            if (result.ok) {
                setResponse({ input, data: (await result.json()) as Preview });
            } else {
                const error =
                    result.status === 404
                        ? copy.unavailableIssue
                        : result.status === 422
                          ? copy.invalidDraft
                          : t('errors.serverErrorTitle');
                setResponse({ input, error });
            }
        } catch {
            setResponse({ input, error: t('errors.serverErrorTitle') });
        } finally {
            setRunning(false);
        }
    }

    return (
        <Card className="mt-5">
            <CardHeader className="pb-2">
                <CardTitle className="flex items-center gap-2 text-sm">
                    <FlaskConical className="h-4 w-4" />
                    {copy.title}
                </CardTitle>
            </CardHeader>
            <CardContent className="space-y-3">
                <p className="text-sm text-[var(--text-muted)]">{supported ? copy.hint : copy.unsupported}</p>
                {supported && (
                    <form onSubmit={runTest} className="flex flex-wrap items-end gap-3">
                        <div className="space-y-1">
                            <Label htmlFor="automation-test-issue">{copy.issueKey}</Label>
                            <Input
                                id="automation-test-issue"
                                value={issueKey}
                                onChange={(e) => setIssueKey(e.target.value)}
                                placeholder="ABC-123"
                                maxLength={80}
                                required
                            />
                        </div>
                        {isFieldChange && (
                            <div className="space-y-1">
                                <Label htmlFor="automation-test-fields">{copy.changedFields}</Label>
                                <Input
                                    id="automation-test-fields"
                                    value={changedFields}
                                    onChange={(e) => setChangedFields(e.target.value)}
                                    placeholder="status_id"
                                    maxLength={1000}
                                    required
                                />
                            </div>
                        )}
                        <Button type="submit" variant="outline" disabled={running || !issueKey.trim()}>
                            {running ? copy.running : copy.run}
                        </Button>
                    </form>
                )}
                {draft.trigger_type === 'issue_transitioned' && (
                    <p className="text-xs text-[var(--text-muted)]">{copy.transitionHint}</p>
                )}
                {currentResponse?.error && (
                    <p role="alert" className="text-sm text-[var(--danger-fg)]">
                        {currentResponse.error}
                    </p>
                )}
                {currentResponse?.data && (
                    <div aria-live="polite" className="space-y-3 rounded-md border p-3 text-sm">
                        <ol className="list-decimal space-y-1 pl-5">
                            {currentResponse.data.steps.map((step) => (
                                <li key={step.step}>
                                    {step.condition_type || step.relation
                                        ? label(step.condition_type ?? step.relation ?? '')
                                        : t('platform.automation.trigger')}
                                    : {copy[step.status]}
                                    {step.related_count !== undefined && `: ${step.related_count}`}
                                </li>
                            ))}
                        </ol>
                        {currentResponse.data.actions.length > 0 ? (
                            <div>
                                <h3 className="font-medium">{copy.actions}</h3>
                                <ol className="list-decimal space-y-1 pl-5">
                                    {currentResponse.data.actions.map((action, index) => (
                                        <li key={index}>
                                            {label(action.type ?? '')}
                                            {action.target_issue_key && ` · ${action.target_issue_key}`}
                                            {action.blocked && ` · ${copy.blocked}`}
                                        </li>
                                    ))}
                                </ol>
                            </div>
                        ) : (
                            <p>{copy.noActions}</p>
                        )}
                    </div>
                )}
            </CardContent>
        </Card>
    );
}
