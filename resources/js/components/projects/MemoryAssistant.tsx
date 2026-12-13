import { Form, Link } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { openIssueCreate } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';

export const memoryCopy = {
    en: {
        decision: 'Decision',
        legacySourceNotice:
            'Older entries whose issue source was stored only as a key are hidden because the original issue cannot be verified.',
        newDecision: 'Record a decision',
        decisionText: 'Decision and rationale',
        source: 'Source',
        sourceHint: 'Use issue:PROJ-42 or doc:123 (the number in the project document URL).',
        submit: 'Save for review',
        states: { pending: 'Pending', approved: 'Approved', rejected: 'Rejected', revoked: 'Revoked' },
        draft: 'Draft an issue from a description',
        aiHint: 'AI sends your description to the Ollama service on this server. Processing follows the service configuration. Review the draft before saving.',
        manualHint: 'Use the first line as the title and carry the full text into the issue form. Local AI is off.',
        description: 'Work description',
        prepare: 'Prepare draft',
        prepareWithAi: 'Prepare draft with AI',
        draftError: 'Could not prepare the draft. Try again or use your text as written.',
        prepareWithoutAi: 'Use text as written',
        sprint: 'Sprint summary and risks',
        choose: 'Choose a sprint',
        load: 'Summarize',
        sprintError: 'Could not load this sprint summary. Try again.',
        counts: (total: number, done: number, remaining: number) =>
            `${total} visible issues · ${done} done · ${remaining} remaining`,
        snapshot: 'Based on current sprint membership and the issues you can view.',
        noRisks: 'No risks detected among visible issues.',
        closed: 'Risk warnings apply to open and planned sprints.',
        sprintStates: { future: 'Planned', active: 'Active', closed: 'Closed' },
        reasons: {
            blocked: 'Blocked by visible unfinished work',
            flagged: 'Flagged',
            unassigned: 'Unassigned',
            overdue: 'Overdue',
            after_sprint: 'Due after the sprint ends',
        },
    },
    vi: {
        decision: 'Quyết định',
        legacySourceNotice: 'Các mục cũ chỉ lưu mã công việc làm nguồn được ẩn vì không thể xác minh công việc gốc.',
        newDecision: 'Lưu quyết định',
        decisionText: 'Quyết định và lý do',
        source: 'Nguồn',
        sourceHint: 'Nhập issue:PROJ-42 hoặc doc:123 (số trong URL tài liệu dự án).',
        submit: 'Lưu để duyệt',
        states: {
            pending: 'Chờ duyệt',
            approved: 'Đã duyệt',
            rejected: 'Đã từ chối',
            revoked: 'Đã thu hồi',
        },
        draft: 'Soạn công việc từ mô tả',
        aiHint: 'AI gửi mô tả bạn nhập đến dịch vụ Ollama trên máy chủ này. Việc xử lý phụ thuộc vào cấu hình dịch vụ. Hãy kiểm tra bản nháp trước khi lưu.',
        manualHint: 'Dùng dòng đầu làm tiêu đề và đưa toàn bộ nội dung vào biểu mẫu. AI cục bộ đang tắt.',
        description: 'Mô tả công việc',
        prepare: 'Soạn bản nháp',
        prepareWithAi: 'Soạn bản nháp bằng AI',
        draftError: 'Không thể soạn bản nháp. Hãy thử lại hoặc dùng nguyên văn mô tả.',
        prepareWithoutAi: 'Dùng nguyên văn mô tả',
        sprint: 'Tóm tắt sprint và rủi ro',
        choose: 'Chọn sprint',
        load: 'Tóm tắt',
        sprintError: 'Không thể tải bản tóm tắt sprint. Hãy thử lại.',
        counts: (total: number, done: number, remaining: number) =>
            `${total} công việc có quyền xem · ${done} đã xong · ${remaining} còn lại`,
        snapshot: 'Dựa trên các công việc bạn có quyền xem hiện đang thuộc sprint.',
        noRisks: 'Không phát hiện rủi ro trong các công việc bạn có quyền xem.',
        closed: 'Cảnh báo rủi ro chỉ áp dụng cho sprint đang chạy hoặc dự kiến.',
        sprintStates: { future: 'Dự kiến', active: 'Đang chạy', closed: 'Đã đóng' },
        reasons: {
            blocked: 'Bị chặn bởi công việc chưa xong mà bạn có quyền xem',
            flagged: 'Đã gắn cờ',
            unassigned: 'Chưa phân công',
            overdue: 'Quá hạn',
            after_sprint: 'Hạn xử lý sau khi sprint kết thúc',
        },
    },
};

type MemoryCopy = typeof memoryCopy.en;

export interface SprintOption {
    id: number;
    name: string;
    state: 'future' | 'active' | 'closed';
}

interface Summary {
    sprint_id: number;
    total: number;
    done: number;
    remaining: number;
    risks: {
        key: string;
        summary: string;
        reasons: (keyof MemoryCopy['reasons'])[];
        id: number;
        blockers: [number, string][];
    }[];
}

export function MemoryAssistant({
    projectId,
    canPropose,
    canCreate,
    aiEnabled,
    sprints,
}: {
    projectId: number;
    canPropose: boolean;
    canCreate: boolean;
    aiEnabled: boolean;
    sprints: SprintOption[];
}) {
    const { locale } = useTranslation();
    const copy = memoryCopy[locale];
    const path = `/projects/${projectId}/memory`;
    return (
        <div className="grid gap-3 lg:grid-cols-2">
            {canPropose && <DecisionForm path={path} copy={copy} />}
            {canCreate && <DraftForm path={path} projectId={projectId} aiEnabled={aiEnabled} copy={copy} />}
            {sprints.length > 0 && <SprintSummary path={path} sprints={sprints} copy={copy} />}
        </div>
    );
}

function DecisionForm({ path, copy }: { path: string; copy: MemoryCopy }) {
    return (
        <details className="rounded-lg border p-4">
            <summary className="cursor-pointer text-sm font-semibold">{copy.newDecision}</summary>
            <Form action={path} method="post" resetOnSuccess className="mt-3 space-y-3">
                {({ errors, processing }) => (
                    <>
                        <div className="space-y-2">
                            <Label htmlFor="memory-decision">{copy.decisionText}</Label>
                            <Textarea id="memory-decision" name="content" required maxLength={8000} />
                            {errors.content && (
                                <p role="alert" className="text-destructive text-sm">
                                    {errors.content}
                                </p>
                            )}
                        </div>
                        <div className="space-y-2">
                            <Label htmlFor="memory-source">{copy.source}</Label>
                            <Input
                                id="memory-source"
                                name="source_ref"
                                required
                                maxLength={80}
                                aria-describedby="memory-source-hint"
                            />
                            <p id="memory-source-hint" className="text-muted-foreground text-sm">
                                {copy.sourceHint}
                            </p>
                            {errors.source_ref && (
                                <p role="alert" className="text-destructive text-sm">
                                    {errors.source_ref}
                                </p>
                            )}
                            {errors.project && (
                                <p role="alert" className="text-destructive text-sm">
                                    {errors.project}
                                </p>
                            )}
                        </div>
                        <Button size="sm" type="submit" disabled={processing}>
                            {copy.submit}
                        </Button>
                    </>
                )}
            </Form>
        </details>
    );
}

function DraftForm({
    path,
    projectId,
    aiEnabled,
    copy,
}: {
    path: string;
    projectId: number;
    aiEnabled: boolean;
    copy: MemoryCopy;
}) {
    const [description, setDescription] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState(false);
    const pending = useRef<AbortController | null>(null);
    const descriptionRevision = useRef(0);
    useEffect(() => () => pending.current?.abort(), []);

    async function prepare(useAi: boolean) {
        if (pending.current) return;
        const controller = new AbortController();
        const revision = descriptionRevision.current;
        pending.current = controller;
        setBusy(true);
        setError(false);
        try {
            const response = await fetch(`${path}/issue-draft`, {
                method: 'POST',
                signal: controller.signal,
                headers: buildJsonHeaders(),
                body: JSON.stringify({ description, use_ai: useAi }),
            });
            if (!response.ok) throw new Error('Issue draft request failed');
            const data: { summary: string; description: string } = await response.json();
            if (controller.signal.aborted) return;
            openIssueCreate({
                projectId,
                lockProject: true,
                summary: data.summary,
                description_json: {
                    type: 'doc',
                    content: data.description.split(/\r?\n/).map((line) => ({
                        type: 'paragraph',
                        ...(line ? { content: [{ type: 'text', text: line }] } : {}),
                    })),
                },
                redirect_back: true,
                onCreated: () => {
                    if (descriptionRevision.current === revision) setDescription('');
                },
            });
        } catch {
            if (!controller.signal.aborted) setError(true);
        } finally {
            pending.current = null;
            if (!controller.signal.aborted) setBusy(false);
        }
    }

    return (
        <details className="rounded-lg border p-4">
            <summary className="cursor-pointer text-sm font-semibold">{copy.draft}</summary>
            <div className="mt-3 space-y-2" aria-busy={busy}>
                <p id="memory-draft-hint" className="text-muted-foreground text-sm">
                    {aiEnabled ? copy.aiHint : copy.manualHint}
                </p>
                <Label htmlFor="memory-draft">{copy.description}</Label>
                <Textarea
                    id="memory-draft"
                    maxLength={4000}
                    value={description}
                    disabled={busy}
                    aria-describedby="memory-draft-hint"
                    onChange={(event) => {
                        descriptionRevision.current += 1;
                        setDescription(event.target.value);
                    }}
                />
                {error && (
                    <p role="alert" className="text-destructive text-sm">
                        {copy.draftError}
                    </p>
                )}
                <div className="flex flex-wrap gap-2">
                    <Button size="sm" disabled={busy || !description.trim()} onClick={() => void prepare(aiEnabled)}>
                        {aiEnabled ? copy.prepareWithAi : copy.prepare}
                    </Button>
                    {aiEnabled && (
                        <Button
                            size="sm"
                            variant="outline"
                            disabled={busy || !description.trim()}
                            onClick={() => void prepare(false)}
                        >
                            {copy.prepareWithoutAi}
                        </Button>
                    )}
                </div>
            </div>
        </details>
    );
}

function SprintSummary({ path, sprints, copy }: { path: string; sprints: SprintOption[]; copy: MemoryCopy }) {
    const initial = sprints.find((sprint) => sprint.state === 'active')?.id ?? sprints[0].id;
    const [selected, setSelected] = useState(String(initial));
    const [summary, setSummary] = useState<Summary>();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState(false);

    async function load() {
        setBusy(true);
        setError(false);
        setSummary(undefined);
        try {
            const response = await fetch(`${path}/sprints/${selected}`, {
                headers: { Accept: 'application/json' },
            });
            if (!response.ok) throw new Error('Sprint summary request failed');
            setSummary(await response.json());
        } catch {
            setError(true);
        } finally {
            setBusy(false);
        }
    }

    return (
        <details className="rounded-lg border p-4 lg:col-span-2">
            <summary className="cursor-pointer text-sm font-semibold">{copy.sprint}</summary>
            <div className="mt-3 space-y-3" aria-busy={busy}>
                <div className="flex flex-wrap items-center gap-2">
                    <Label htmlFor="memory-sprint">{copy.choose}</Label>
                    <Select
                        disabled={busy}
                        value={selected}
                        onValueChange={(value) => {
                            setSelected(value);
                            setSummary(undefined);
                            setError(false);
                        }}
                    >
                        <SelectTrigger id="memory-sprint">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            {sprints.map((sprint) => (
                                <SelectItem key={sprint.id} value={String(sprint.id)}>
                                    {sprint.name} · {copy.sprintStates[sprint.state]}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                    <Button size="sm" disabled={busy} onClick={() => void load()}>
                        {copy.load}
                    </Button>
                </div>
                {error && (
                    <p role="alert" className="text-destructive text-sm">
                        {copy.sprintError}
                    </p>
                )}
                {summary && (
                    <div className="space-y-2" aria-live="polite">
                        <p className="text-sm font-semibold">
                            {copy.counts(summary.total, summary.done, summary.remaining)}
                        </p>
                        <p className="text-muted-foreground text-sm">{copy.snapshot}</p>
                        {summary.risks.length > 0 ? (
                            <ul className="space-y-2">
                                {summary.risks.map((risk) => (
                                    <li key={risk.key} className="rounded-md border p-3 text-sm">
                                        <Link href={`${path}/issues/${risk.id}`} className="text-primary underline">
                                            {risk.key}
                                        </Link>
                                        {' · '}
                                        {risk.summary}
                                        <p className="text-muted-foreground">
                                            {risk.reasons.map((reason) => copy.reasons[reason]).join(' · ')}
                                        </p>
                                        {risk.blockers.map(([id, key]) => (
                                            <Link
                                                key={id}
                                                href={`${path}/issues/${id}`}
                                                className="text-primary mr-2 underline"
                                            >
                                                {key}
                                            </Link>
                                        ))}
                                    </li>
                                ))}
                            </ul>
                        ) : (
                            <p className="text-sm">
                                {sprints.find((sprint) => sprint.id === summary.sprint_id)?.state === 'closed'
                                    ? copy.closed
                                    : copy.noRisks}
                            </p>
                        )}
                    </div>
                )}
            </div>
        </details>
    );
}
