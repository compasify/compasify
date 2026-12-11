import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Combobox } from '@/components/ui/combobox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import { defaultIssueType, issueTypesForProject } from '@/lib/project-issue-types';
import type { UserSummary } from '@/types/auth';
import type { DocIssuePreview } from '@/types/docs';
import type { IssueTypeDto, PriorityDto } from '@/types/issue';
import type { Project } from '@/types/org';

const SUMMARY_LIMIT = 200;
const UNASSIGNED = 'unassigned';

interface CreateMeta {
    projects: Project[];
    issueTypes: IssueTypeDto[];
    priorities: PriorityDto[];
    users: UserSummary[];
}

export type ConvertedIssue = { issue: DocIssuePreview; issue_id: number; issue_key: string };

export function splitSelection(text: string): { summary: string; overflow: boolean } {
    const firstLine =
        text
            .split('\n')
            .find((l) => l.trim())
            ?.trim() ?? '';
    const summary = firstLine.length > SUMMARY_LIMIT ? `${firstLine.slice(0, SUMMARY_LIMIT - 1)}…` : firstLine;
    return { summary, overflow: text.trim() !== summary };
}

function textToDoc(text: string) {
    return {
        type: 'doc',
        content: text
            .split('\n')
            .map((line) => (line.trim() ? { type: 'paragraph', content: [{ type: 'text', text: line }] } : null))
            .filter(Boolean),
    };
}

export function ConvertSelectionToIssueModal({
    open,
    onOpenChange,
    pageId,
    selectionText,
    defaultProjectId,
    onCreated,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    pageId: number;
    selectionText: string;
    defaultProjectId: number | null;
    onCreated: (result: ConvertedIssue) => void;
}) {
    const { t } = useTranslation();
    const [meta, setMeta] = useState<CreateMeta | null>(null);
    const [projectId, setProjectId] = useState('');
    const [issueTypeId, setIssueTypeId] = useState('');
    const [priorityId, setPriorityId] = useState('');
    const [assigneeId, setAssigneeId] = useState(UNASSIGNED);
    const [summary, setSummary] = useState('');
    const [includeDescription, setIncludeDescription] = useState(true);
    const [submitting, setSubmitting] = useState(false);
    const split = splitSelection(selectionText);

    useEffect(() => {
        if (!open) return;
        setSummary(split.summary);
        setIncludeDescription(split.overflow);
        if (meta) return;
        void docsRequest<CreateMeta>('GET', '/issues/create-meta').then((res) => {
            if (!res.ok || !res.data) {
                toast.error(res.message ?? t('docs.errors.generic'));
                return;
            }
            const data = res.data;
            setMeta(data);
            const project = data.projects.find((p) => p.id === defaultProjectId) ?? data.projects[0];
            if (project) setProjectId(String(project.id));
            const type = project
                ? defaultIssueType(issueTypesForProject(data.projects, data.issueTypes, project.id))
                : undefined;
            if (type) setIssueTypeId(String(type.id));
            const priority = data.priorities.find((p) => p.is_default) ?? data.priorities[0];
            if (priority) setPriorityId(String(priority.id));
        });
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [open]);

    const submit = async () => {
        if (!projectId || !summary.trim()) return;
        setSubmitting(true);
        const body: Record<string, unknown> = {
            project_id: Number(projectId),
            summary: summary.trim().slice(0, SUMMARY_LIMIT),
        };
        if (issueTypeId) body.issue_type_id = Number(issueTypeId);
        if (priorityId) body.priority_id = Number(priorityId);
        if (assigneeId !== UNASSIGNED) body.assignee_id = Number(assigneeId);
        if (includeDescription) body.description_json = textToDoc(selectionText);
        const res = await docsRequest<ConvertedIssue>('POST', `/docs/${pageId}/convert-to-issue`, body);
        setSubmitting(false);
        if (res.ok && res.data) {
            onCreated(res.data);
            onOpenChange(false);
            toast.success(t('docs.convert.created', { key: res.data.issue_key }));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-lg" data-testid="convert-to-issue-modal">
                <DialogHeader>
                    <DialogTitle>{t('docs.convert.title')}</DialogTitle>
                    <DialogDescription>{t('docs.convert.description')}</DialogDescription>
                </DialogHeader>
                {!meta ? (
                    <div className="space-y-3">
                        <Skeleton className="h-9 w-full" />
                        <Skeleton className="h-9 w-full" />
                        <Skeleton className="h-9 w-full" />
                    </div>
                ) : meta.projects.length === 0 ? (
                    <p className="text-sm text-[var(--text-secondary)]">{t('docs.convert.noProjects')}</p>
                ) : (
                    <div className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('docs.convert.project')}</Label>
                            <Combobox
                                options={meta.projects.map((p) => ({
                                    value: String(p.id),
                                    label: `${p.name} (${p.key})`,
                                    keywords: p.key,
                                }))}
                                value={projectId}
                                onValueChange={(next) => {
                                    setProjectId(next);
                                    const types = issueTypesForProject(meta.projects, meta.issueTypes, next);
                                    if (!types.some((it) => String(it.id) === issueTypeId)) {
                                        const type = defaultIssueType(types);
                                        setIssueTypeId(type ? String(type.id) : '');
                                    }
                                }}
                                placeholder={t('docs.convert.project')}
                                searchPlaceholder={t('common.search')}
                                emptyText={t('common.noResults')}
                                data-testid="convert-project"
                            />
                        </div>
                        <div className="grid grid-cols-2 gap-3">
                            <div className="space-y-1">
                                <Label>{t('docs.convert.issueType')}</Label>
                                <Select value={issueTypeId} onValueChange={setIssueTypeId}>
                                    <SelectTrigger data-testid="convert-issue-type">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {issueTypesForProject(meta.projects, meta.issueTypes, projectId)
                                            .filter((it) => !it.is_subtask)
                                            .map((it) => (
                                                <SelectItem key={it.id} value={String(it.id)}>
                                                    {it.name}
                                                </SelectItem>
                                            ))}
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('docs.convert.priority')}</Label>
                                <Select value={priorityId} onValueChange={setPriorityId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {meta.priorities.map((p) => (
                                            <SelectItem key={p.id} value={String(p.id)}>
                                                {p.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('docs.convert.assignee')}</Label>
                            <Combobox
                                options={[
                                    { value: UNASSIGNED, label: t('globalCreate.unassigned') },
                                    ...meta.users.map((u) => ({
                                        value: String(u.id),
                                        label: u.name,
                                        keywords: u.email,
                                    })),
                                ]}
                                value={assigneeId}
                                onValueChange={setAssigneeId}
                                searchPlaceholder={t('common.search')}
                                emptyText={t('common.noResults')}
                            />
                        </div>
                        <div className="space-y-1">
                            <div className="flex items-center justify-between">
                                <Label htmlFor="convert-summary">{t('docs.convert.summary')}</Label>
                                <span className="text-[11px] text-[var(--text-muted)]">
                                    {summary.length}/{SUMMARY_LIMIT}
                                </span>
                            </div>
                            <Input
                                id="convert-summary"
                                value={summary}
                                maxLength={SUMMARY_LIMIT}
                                onChange={(e) => setSummary(e.target.value)}
                                data-testid="convert-summary"
                            />
                        </div>
                        <label className="flex cursor-pointer items-start gap-2 text-xs text-[var(--text-secondary)]">
                            <input
                                type="checkbox"
                                checked={includeDescription}
                                onChange={(e) => setIncludeDescription(e.target.checked)}
                                className="mt-0.5 accent-[var(--accent-primary)]"
                            />
                            <span>{t('docs.convert.includeDescription')}</span>
                        </label>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="button"
                                disabled={submitting || !summary.trim() || !projectId}
                                onClick={() => void submit()}
                                data-testid="convert-submit"
                            >
                                {submitting ? t('common.creating') : t('docs.convert.submit')}
                            </Button>
                        </div>
                    </div>
                )}
            </DialogContent>
        </Dialog>
    );
}
