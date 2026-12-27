import { Head, Link } from '@inertiajs/react';
import { ArrowLeft, Zap } from 'lucide-react';
import type { ReactNode } from 'react';
import {
    SettingsCard,
    SettingsNote,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { type TranslationKey, useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { AutomationRuleDto, AutomationRuleRunDto, AutomationRunStatus } from '@/types/automation';
import type { Project } from '@/types/org';

/** Names for the node type at the end of a logged step such as `action_0_add_comment`. */
const NODE_LABELS: Record<string, TranslationKey> = {
    cql: 'ui.condCql',
    issue_fields: 'ui.condIssueFields',
    user_condition: 'ui.condUserCondition',
    related_issues: 'ui.condRelatedIssues',
    space: 'docsAutomation.cond_space',
    label: 'docsAutomation.cond_label',
    cql_matches: 'docsAutomation.cond_cql_matches',
    author_actor_type: 'docsAutomation.cond_author_actor_type',
    days_since_updated: 'docsAutomation.cond_days_since_updated',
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
    delay: 'automationV2.actDelay',
    lookup_issues: 'automationV2.actLookupIssues',
    create_issue: 'automationV2.actCreateIssue',
    if_else: 'automationV2.actIfElse',
    create_doc_from_template: 'docsAutomation.act_create_doc_from_template',
    attach_label: 'docsAutomation.act_attach_label',
    move_to_archive: 'docsAutomation.act_move_to_archive',
    request_approval: 'docsAutomation.act_request_approval',
    send_notification: 'docsAutomation.act_send_notification',
    sync_project_memory: 'docsAutomation.act_sync_project_memory',
};

const STEP_KINDS: Record<string, TranslationKey> = {
    condition: 'platform.automation.stepCondition',
    branch: 'platform.automation.stepBranch',
    action: 'platform.automation.stepAction',
};

function Wrapper({ project, children }: { project: Project | null; children: ReactNode }) {
    if (project) {
        return <ProjectLayout project={project}>{children}</ProjectLayout>;
    }
    return <OrgAdminLayout>{children}</OrgAdminLayout>;
}

function runBadgeVariant(status: AutomationRunStatus): 'success' | 'danger' | 'warning' | 'default' {
    if (status === 'success') return 'success';
    if (status === 'failed') return 'danger';
    if (status === 'skipped_cycle_guard' || status === 'partial') return 'warning';
    return 'default';
}

export default function AutomationAuditLog({
    project,
    rule,
    runs,
    ruleNames = {},
}: {
    project: Project | null;
    rule: AutomationRuleDto | null;
    runs: AutomationRuleRunDto[];
    ruleNames?: Record<string, string>;
}) {
    const { t, locale } = useTranslation();
    const basePath = project ? `/projects/${project.id}/automation` : '/admin/automation';

    const stepLabel = (step: string) => {
        if (step === 'trigger') return t('platform.automation.stepTrigger');
        if (step === 'cycle_guard') return t('platform.automation.stepLoopGuard');
        const [, kind, index, type] = /^(condition|branch|action)_(\d+)_(.+)$/.exec(step) ?? [];
        if (!kind) return step;
        const name = t(STEP_KINDS[kind], { n: Number(index) + 1 });
        return `${name} · ${NODE_LABELS[type] ? t(NODE_LABELS[type]) : type}`;
    };

    const stepStatusLabel = (status: string) => {
        const key = `platform.automation.stepStatus.${status}`;
        const label = t(key as TranslationKey);
        return label === key ? status : label;
    };

    const pageTitle = rule
        ? `${rule.name} · ${t('platform.automation.auditLog')}`
        : `${project?.name ?? ''} · ${t('projects.automationAudit.title')}`;

    const headingTitle = rule ? rule.name : t('projects.automationAudit.title');
    const headingSubtitle = rule
        ? t('platform.automation.auditLog')
        : t('projects.automationAudit.subtitle', { name: project?.name ?? '' });

    return (
        <Wrapper project={project}>
            <Head title={pageTitle} />
            <div data-testid="automation-audit-log">
                <Button variant="ghost" size="sm" className="mb-3 -ml-2.5" asChild>
                    <Link href={basePath}>
                        <ArrowLeft className="h-3.5 w-3.5" />
                        {rule ? t('platform.automation.title') : t('projects.automationAudit.backToRules')}
                    </Link>
                </Button>
                <SettingsPageHeader icon={Zap} title={headingTitle} subtitle={headingSubtitle} />

                {runs.length === 0 ? (
                    <SettingsCard>
                        <p className="px-5 py-10 text-center text-sm text-[var(--text-muted)]">
                            {rule ? t('platform.automation.noRuns') : t('projects.automationAudit.noRuns')}
                        </p>
                    </SettingsCard>
                ) : (
                    <SettingsCard title={t('platform.automation.runsListTitle')} count={runs.length}>
                        <SettingsRows>
                            {runs.map((run) => {
                                const steps = Array.isArray(run.steps_log)
                                    ? run.steps_log.filter((step) => step.step !== 'subtask_creation')
                                    : [];
                                return (
                                    <SettingsRow
                                        key={run.id}
                                        data-testid={`automation-run-${run.id}`}
                                        title={t('ui.automationRunNumber', { id: run.id })}
                                        meta={
                                            <>
                                                <Badge variant={runBadgeVariant(run.status)}>
                                                    {t(`ui.automationRunStatus.${run.status}`)}
                                                </Badge>
                                                {!rule && (
                                                    <span className="font-normal wrap-anywhere text-[var(--text-secondary)]">
                                                        {ruleNames[String(run.automation_rule_id)] ??
                                                            `#${run.automation_rule_id}`}
                                                    </span>
                                                )}
                                            </>
                                        }
                                        description={
                                            <span className="flex flex-wrap gap-x-3">
                                                <span>{new Date(run.started_at).toLocaleString(locale)}</span>
                                                <span className="tabular-nums">{run.duration_ms ?? 0}ms</span>
                                                <span>{t('ui.automationAttempts', { count: run.attempts })}</span>
                                                {run.trigger_issue_id && (
                                                    <span>
                                                        {t('ui.automationIssueNumber', { id: run.trigger_issue_id })}
                                                    </span>
                                                )}
                                                {run.workflow_run_id && (
                                                    <span>
                                                        {t('ui.automationWorkflow', {
                                                            name: run.workflow_run_id.slice(0, 8),
                                                        })}
                                                    </span>
                                                )}
                                            </span>
                                        }
                                    >
                                        {run.error_message && (
                                            <SettingsNote tone="danger" className="mt-3 wrap-anywhere">
                                                {run.error_message}
                                            </SettingsNote>
                                        )}
                                        {steps.length > 0 && (
                                            <ol className="mt-3 divide-y divide-[var(--border-subtle)] border-t border-[var(--border-subtle)] text-xs">
                                                {steps.map((s, idx) => (
                                                    <li
                                                        key={idx}
                                                        className="flex flex-wrap items-baseline gap-x-4 gap-y-0.5 py-2 sm:grid sm:grid-cols-[15rem_minmax(0,1fr)_auto]"
                                                    >
                                                        <span className="font-medium text-[var(--text-primary)]">
                                                            {s.step
                                                                ? stepLabel(s.step)
                                                                : t('platform.automation.stepAction', { n: idx + 1 })}
                                                        </span>
                                                        <span className="order-last w-full text-[var(--text-secondary)] wrap-anywhere sm:order-none sm:w-auto">
                                                            {s.detail}
                                                        </span>
                                                        {s.status && (
                                                            <span
                                                                className={
                                                                    s.status === 'failed'
                                                                        ? 'font-medium text-[var(--danger-fg)]'
                                                                        : 'text-[var(--text-muted)]'
                                                                }
                                                            >
                                                                {stepStatusLabel(s.status)}
                                                            </span>
                                                        )}
                                                    </li>
                                                ))}
                                            </ol>
                                        )}
                                    </SettingsRow>
                                );
                            })}
                        </SettingsRows>
                    </SettingsCard>
                )}
            </div>
        </Wrapper>
    );
}
