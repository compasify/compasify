import { Link, router } from '@inertiajs/react';
import { ExternalLink, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { CustomFieldInput } from '@/components/issues/CustomFieldRenderer';
import { DevPanel } from '@/components/issues/DevPanel';
import { IssueChecklistPanel } from '@/components/issues/IssueChecklistPanel';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { AvailableTransitionDto, BoardIssueDto, BoardMetadata, BoardPermissions, SprintDto } from '@/types/board';
import { TransitionScreenModal, type TransitionSubmitPayload } from './TransitionScreenModal';

export function IssueSlideOver({
    issue,
    open,
    onClose,
    metadata,
    sprints = [],
    permissions,
    onUpdated,
}: {
    issue: BoardIssueDto | null;
    open: boolean;
    onClose: () => void;
    metadata: BoardMetadata;
    sprints?: SprintDto[];
    permissions: BoardPermissions;
    onUpdated: () => void;
}) {
    const { t } = useTranslation();
    const [summaryDraft, setSummaryDraft] = useState('');
    const [storyPointsDraft, setStoryPointsDraft] = useState('');
    const [dueDateDraft, setDueDateDraft] = useState('');
    const [pendingTransition, setPendingTransition] = useState<AvailableTransitionDto | null>(null);
    const [transitionOpen, setTransitionOpen] = useState(false);
    const [transitionErr, setTransitionErr] = useState<string | null>(null);
    const [submittingTransition, setSubmittingTransition] = useState(false);

    useEffect(() => {
        if (issue) {
            setSummaryDraft(issue.summary);
            setStoryPointsDraft(
                issue.story_points !== null && issue.story_points !== undefined ? String(issue.story_points) : '',
            );
            setDueDateDraft(issue.due_date ?? '');
        }
    }, [issue]);

    if (!open || !issue) return null;

    const patchField = (payload: Record<string, unknown>) => {
        router.patch(`/issues/${issue.id}`, payload as never, {
            preserveScroll: true,
            onSuccess: () => onUpdated(),
        });
    };

    const executeTransition = async (payload: TransitionSubmitPayload) => {
        setSubmittingTransition(true);
        setTransitionErr(null);
        try {
            const res = await fetch(`/issues/${issue.id}/transitions`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify(payload),
            });
            if (res.ok) {
                setTransitionOpen(false);
                setPendingTransition(null);
                onUpdated();
                return;
            }
            const body = (await res.json().catch(() => ({}))) as {
                message?: string;
                error?: string;
                requires_screen?: boolean;
            };
            if (res.status === 422 && body.requires_screen && !transitionOpen && pendingTransition) {
                setTransitionOpen(true);
            }
            setTransitionErr(body.message || body.error || t('ui.transitionFailed'));
        } finally {
            setSubmittingTransition(false);
        }
    };

    const handleSelectTransition = (transitionIdStr: string) => {
        const tr = issue.available_transitions.find((tr) => String(tr.id) === transitionIdStr);
        if (!tr) return;
        if (!tr.allowed) {
            setTransitionErr(tr.denial_reason || t('ui.transitionNotAllowed'));
            return;
        }
        setPendingTransition(tr);
        setTransitionErr(null);
        if (tr.requires_screen) {
            setTransitionOpen(true);
        } else {
            void executeTransition({
                transition_id: tr.id,
                to_status_id: tr.to_status_id,
                fields: {},
            });
        }
    };

    const toggleComponent = (compId: number) => {
        const exists = issue.components.some((c) => c.id === compId);
        const next = exists
            ? issue.components.filter((c) => c.id !== compId).map((c) => c.id)
            : [...issue.components.map((c) => c.id), compId];
        patchField({ component_ids: next });
    };

    const toggleFixVersion = (verId: number) => {
        const exists = issue.fix_versions.some((v) => v.id === verId);
        const next = exists
            ? issue.fix_versions.filter((v) => v.id !== verId).map((v) => v.id)
            : [...issue.fix_versions.map((v) => v.id), verId];
        patchField({ fix_version_ids: next });
    };

    return (
        <>
            <div
                className="fixed inset-0 z-40 bg-black/25 backdrop-blur-[1px]"
                onClick={onClose}
                data-testid="issue-slide-over-backdrop"
            />
            <aside
                data-testid="issue-slide-over"
                className="fixed inset-y-0 right-0 z-50 flex w-full max-w-lg flex-col border-l border-[var(--border-default)] bg-[var(--bg-canvas)] shadow-2xl"
            >
                <div className="flex items-center justify-between border-b border-[var(--border-default)] px-5 py-3.5">
                    <div className="flex items-center gap-2">
                        <IssueTypeIcon
                            slug={issue.issue_type.slug}
                            icon={issue.issue_type.icon}
                            color={issue.issue_type.color}
                            size={15}
                            title={issue.issue_type.name}
                        />
                        <Link
                            href={`/browse/${issue.key}`}
                            className="inline-flex items-center gap-1 font-mono text-sm font-bold text-[var(--accent-fg)] hover:underline"
                        >
                            <span>{issue.key}</span>
                            <ExternalLink className="h-3.5 w-3.5" />
                        </Link>
                        <StatusBadge
                            name={issue.status.name}
                            category={issue.status.category}
                            className="text-[10px]"
                        />
                    </div>
                    <Button type="button" variant="ghost" size="icon" onClick={onClose} aria-label={t('common.close')}>
                        <X className="h-4 w-4" />
                    </Button>
                </div>

                <div className="flex-1 overflow-y-auto p-5 space-y-5">
                    <div className="space-y-1.5">
                        <Label className="text-xs text-[var(--text-muted)]">{t('globalCreate.summaryLabel')}</Label>
                        <Input
                            disabled={!permissions.canEdit}
                            value={summaryDraft}
                            onChange={(e) => setSummaryDraft(e.target.value)}
                            onBlur={() => {
                                const trimmed = summaryDraft.trim();
                                if (trimmed && trimmed !== issue.summary) {
                                    patchField({ summary: trimmed });
                                }
                            }}
                            className="font-semibold"
                        />
                    </div>

                    <div className="space-y-1.5">
                        <Label className="text-xs text-[var(--text-muted)]">{t('issues.status')}</Label>
                        <Select disabled={!permissions.canTransition} value="" onValueChange={handleSelectTransition}>
                            <SelectTrigger data-testid="slideover-transition-select">
                                <SelectValue placeholder={issue.status.name} />
                            </SelectTrigger>
                            <SelectContent>
                                {issue.available_transitions.map((tr) => (
                                    <SelectItem key={tr.id} value={String(tr.id)} disabled={!tr.allowed}>
                                        {tr.name} → {tr.to_status.name}
                                        {!tr.allowed && tr.denial_reason ? ` (${tr.denial_reason})` : ''}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                        {transitionErr && <p className="text-xs text-[var(--danger-fg)]">{transitionErr}</p>}
                    </div>

                    {issue.description_text && (
                        <div className="space-y-1">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.description')}</Label>
                            <p className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 text-sm whitespace-pre-wrap">
                                {issue.description_text}
                            </p>
                        </div>
                    )}

                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.assignee')}</Label>
                            <Select
                                disabled={!permissions.canAssign}
                                value={issue.assignee_id ? String(issue.assignee_id) : 'unassigned'}
                                onValueChange={(v) =>
                                    patchField({ assignee_id: v === 'unassigned' ? null : Number(v) })
                                }
                            >
                                <SelectTrigger className="h-8 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="unassigned">{t('globalCreate.unassigned')}</SelectItem>
                                    {metadata.users.map((u) => (
                                        <SelectItem key={u.id} value={String(u.id)}>
                                            {u.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="space-y-1">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.priority')}</Label>
                            <Select
                                disabled={!permissions.canEdit}
                                value={String(issue.priority_id)}
                                onValueChange={(v) => patchField({ priority_id: Number(v) })}
                            >
                                <SelectTrigger className="h-8 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {metadata.priorities.map((p) => (
                                        <SelectItem key={p.id} value={String(p.id)}>
                                            <span className="inline-flex items-center gap-1.5">
                                                <PriorityIcon slug={p.slug} color={p.color} size={13} />
                                                <span>{p.name}</span>
                                            </span>
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="space-y-1">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.storyPoints')}</Label>
                            <Input
                                type="number"
                                step="0.5"
                                min="0"
                                disabled={!permissions.canEdit}
                                value={storyPointsDraft}
                                onChange={(e) => setStoryPointsDraft(e.target.value)}
                                onBlur={() => {
                                    const raw = storyPointsDraft.trim();
                                    const next = raw ? Number(raw) : null;
                                    if (next !== issue.story_points) {
                                        patchField({ story_points: next });
                                    }
                                }}
                                className="h-8 text-xs"
                            />
                        </div>

                        <div className="space-y-1">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.dueDate')}</Label>
                            <Input
                                type="date"
                                disabled={!permissions.canEdit}
                                value={dueDateDraft}
                                onChange={(e) => {
                                    const next = e.target.value;
                                    setDueDateDraft(next);
                                    patchField({ due_date: next || null });
                                }}
                                className="h-8 text-xs"
                            />
                        </div>

                        {sprints.length > 0 && (
                            <div className="space-y-1">
                                <Label className="text-xs text-[var(--text-muted)]">
                                    {t('agile.reports.selectSprint')}
                                </Label>
                                <Select
                                    disabled={!permissions.canManageSprints}
                                    value={issue.sprint_id ? String(issue.sprint_id) : 'backlog'}
                                    onValueChange={(v) => patchField({ sprint_id: v === 'backlog' ? null : Number(v) })}
                                >
                                    <SelectTrigger className="h-8 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="backlog">{t('agile.backlog.backlogSection')}</SelectItem>
                                        {sprints.map((s) => (
                                            <SelectItem key={s.id} value={String(s.id)}>
                                                {s.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        {issue.issue_type.hierarchy_level === 1 && (
                            <div className="space-y-1">
                                <Label className="text-xs text-[var(--text-muted)]">{t('issues.epicLink')}</Label>
                                <Select
                                    disabled={!permissions.canEdit}
                                    value={issue.epic_id ? String(issue.epic_id) : 'none'}
                                    onValueChange={(v) => patchField({ epic_id: v === 'none' ? null : Number(v) })}
                                >
                                    <SelectTrigger className="h-8 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('common.none')}</SelectItem>
                                        {metadata.epics.map((ep) => (
                                            <SelectItem key={ep.id} value={String(ep.id)}>
                                                {ep.key} — {ep.summary}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}
                    </div>

                    {metadata.components.length > 0 && (
                        <div className="space-y-1.5">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.components')}</Label>
                            <div className="flex flex-wrap gap-1.5">
                                {metadata.components.map((c) => {
                                    const active = issue.components.some((ic) => ic.id === c.id);
                                    return (
                                        <button
                                            key={c.id}
                                            type="button"
                                            disabled={!permissions.canEdit}
                                            onClick={() => toggleComponent(c.id)}
                                            className={`rounded-md border px-2 py-1 text-xs cursor-pointer transition-colors ${
                                                active
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] text-[var(--text-secondary)]'
                                            }`}
                                        >
                                            {c.name}
                                        </button>
                                    );
                                })}
                            </div>
                        </div>
                    )}

                    {metadata.customFields && metadata.customFields.length > 0 && (
                        <div className="space-y-2.5 border-t border-[var(--border-subtle)] pt-3">
                            <Label className="text-xs text-[var(--text-muted)]">{t('nav.customFields')}</Label>
                            {metadata.customFields.map((cf) => {
                                const key = `cf_${cf.id}`;
                                const val = issue.custom_fields?.[key];
                                return (
                                    <div key={cf.id} className="space-y-1">
                                        <span className="text-[11px] text-[var(--text-secondary)]">{cf.name}</span>
                                        <CustomFieldInput
                                            field={cf}
                                            value={val}
                                            users={metadata.users}
                                            disabled={!permissions.canEdit}
                                            onChange={(nextVal) =>
                                                patchField({
                                                    custom_fields: {
                                                        [key]: nextVal,
                                                    },
                                                })
                                            }
                                        />
                                    </div>
                                );
                            })}
                        </div>
                    )}

                    {metadata.versions.length > 0 && (
                        <div className="space-y-1.5">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.fixVersions')}</Label>
                            <div className="flex flex-wrap gap-1.5">
                                {metadata.versions.map((v) => {
                                    const active = issue.fix_versions.some((iv) => iv.id === v.id);
                                    return (
                                        <button
                                            key={v.id}
                                            type="button"
                                            disabled={!permissions.canEdit}
                                            onClick={() => toggleFixVersion(v.id)}
                                            className={`rounded-md border px-2 py-1 text-xs cursor-pointer transition-colors ${
                                                active
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] text-[var(--text-secondary)]'
                                            }`}
                                        >
                                            {v.name}
                                        </button>
                                    );
                                })}
                            </div>
                        </div>
                    )}

                    <div className="border-t border-[var(--border-subtle)] pt-3">
                        <IssueChecklistPanel
                            issueId={issue.id}
                            users={metadata.users}
                            canEdit={permissions.canEdit}
                            isSubtask={Boolean(issue.issue_type.is_subtask || issue.issue_type.hierarchy_level === 0)}
                            compact
                            onSubtaskCreated={onUpdated}
                        />
                    </div>

                    {issue.dev_links && issue.dev_links.length > 0 && (
                        <div className="border-t border-[var(--border-subtle)] pt-3">
                            <DevPanel links={issue.dev_links} compact />
                        </div>
                    )}

                    <div className="pt-2 border-t border-[var(--border-subtle)] flex justify-between items-center">
                        <Badge variant="outline" className="text-[11px]">
                            {issue.issue_type.name}
                        </Badge>
                        <Link
                            href={`/browse/${issue.key}`}
                            className="inline-flex items-center gap-1 text-xs font-medium text-[var(--accent-fg)] hover:underline"
                        >
                            <span>{t('search.navigator.openFullIssue')}</span>
                            <ExternalLink className="h-3 w-3" />
                        </Link>
                    </div>
                </div>
            </aside>

            <TransitionScreenModal
                open={transitionOpen}
                onOpenChange={setTransitionOpen}
                issueKey={issue.key}
                transition={pendingTransition}
                metadata={metadata}
                submitting={submittingTransition}
                error={transitionErr}
                onSubmit={(payload) => void executeTransition(payload)}
            />
        </>
    );
}
