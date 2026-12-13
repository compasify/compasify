import { Link } from '@inertiajs/react';
import { ExternalLink, FileText, Flag, Plus } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import {
    isSelectionConfirmed,
    reconcileIssueDrafts,
    setIssueFieldFailure,
    toggleIssueSelection,
    type IssuePreviewDrafts,
    type IssueSelectionField,
    type IssueSelections,
} from '@/lib/views/issuePreviewDrafts';
import { TipTapEditor, TipTapRenderer } from '@/components/editor/TipTapEditor';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { ConcurrencyBanner } from '@/components/issues/ConcurrencyBanner';
import { IssueCustomFields } from '@/components/issues/IssueCustomFields';
import { DevPanel } from '@/components/issues/DevPanel';
import { IssueChecklistPanel } from '@/components/issues/IssueChecklistPanel';
import { IssueActivityPanel } from '@/components/issues/IssueActivityPanel';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { AvailableTransitionDto, BoardIssueDto, BoardMetadata, BoardPermissions, SprintDto } from '@/types/board';
import type { LinkedPage } from '@/types/docs';
import type { DescriptionConflictPayload } from '@/types/issue';
import { TransitionScreenModal, type TransitionSubmitPayload } from './TransitionScreenModal';

export interface IssuePreviewData {
    issue: BoardIssueDto;
    description: { document: Record<string, unknown> | null; version: number };
    linkedDocs?: LinkedPage[];
    metadata: Pick<
        BoardMetadata,
        'users' | 'priorities' | 'resolutions' | 'teams' | 'components' | 'versions' | 'customFields'
    > & {
        labels?: BoardMetadata['labels'];
        epics: { id: number; key: string; summary: string }[];
    };
    sprints?: SprintDto[];
    permissions: Pick<BoardPermissions, 'canEdit' | 'canAssign' | 'canTransition' | 'canManageSprints'>;
}

const fieldLabels = {
    summary: 'globalCreate.summaryLabel',
    story_points: 'issues.storyPoints',
    start_date: 'issues.startDate',
    due_date: 'issues.dueDate',
    assignee_id: 'issues.assignee',
    priority_id: 'issues.priority',
    team_id: 'issues.team',
    resolution_id: 'issues.resolution',
    sprint_id: 'agile.reports.selectSprint',
    epic_id: 'issues.epicLink',
    labels: 'issues.labels',
    component_ids: 'issues.components',
    fix_version_ids: 'issues.fixVersions',
} as const;
type EditableField = keyof typeof fieldLabels;
type FieldValue = string | number | number[] | string[] | null;
const draftFields = {
    summary: 'summary',
    story_points: 'storyPoints',
    start_date: 'startDate',
    due_date: 'dueDate',
} as const;

export function IssueSlideOver({
    issue,
    description,
    linkedDocs = [],
    mode = 'sidebar',
    open,
    onClose,
    metadata,
    sprints = [],
    permissions,
    onUpdated: onIssueUpdated,
    refreshFailed,
}: Omit<IssuePreviewData, 'issue'> & {
    issue: BoardIssueDto | null;
    mode?: 'sidebar' | 'modal';
    open: boolean;
    refreshFailed?: boolean;
    onClose: () => void;
    onUpdated: (pageRefreshed?: boolean) => void;
}) {
    const { t } = useTranslation();
    const [drafts, setDrafts] = useState<IssuePreviewDrafts>({});
    const summary = issue?.summary ?? '';
    const storyPoints = issue?.story_points == null ? '' : String(issue.story_points);
    const startDate = issue?.start_date ?? '';
    const dueDate = issue?.due_date ?? '';
    const summaryDraft = drafts.summary ?? summary;
    const storyPointsDraft = drafts.storyPoints ?? storyPoints;
    const startDateDraft = drafts.startDate ?? startDate;
    const dueDateDraft = drafts.dueDate ?? dueDate;
    const [newLabel, setNewLabel] = useState('');
    const [togglingFlag, setTogglingFlag] = useState(false);
    const [pendingTransition, setPendingTransition] = useState<AvailableTransitionDto | null>(null);
    const [transitionOpen, setTransitionOpen] = useState(false);
    const [transitionErr, setTransitionErr] = useState<string | null>(null);
    const [submittingTransition, setSubmittingTransition] = useState(false);
    const [activityRevision, setActivityRevision] = useState(0);
    const [failures, setFailures] = useState<Partial<Record<EditableField, { message: string; value: FieldValue }>>>(
        {},
    );
    const fieldWrites = useRef(new Map<EditableField, Promise<void>>());
    const selectionDraft = useRef<IssueSelections>({});
    const [selections, setSelections] = useState<IssueSelections>({});
    const [descriptionError, setDescriptionError] = useState('');
    const [descriptionDraft, setDescriptionDraft] = useState(description);
    const [editingDescription, setEditingDescription] = useState(false);
    const [savingDescription, setSavingDescription] = useState(false);
    const [conflict, setConflict] = useState<DescriptionConflictPayload>();

    function onUpdated(pageRefreshed?: boolean) {
        setActivityRevision((value) => value + 1);
        onIssueUpdated(pageRefreshed);
    }

    useEffect(() => {
        setDrafts((current) => reconcileIssueDrafts(current, { summary, storyPoints, startDate, dueDate }));
    }, [summary, storyPoints, startDate, dueDate]);

    useEffect(() => {
        if (!issue) return;
        const saved = { component_ids: issue.components, fix_version_ids: issue.fix_versions };
        let next = selectionDraft.current;
        for (const field of ['component_ids', 'fix_version_ids'] as const) {
            const pending = next[field];
            if (pending && !fieldWrites.current.has(field) && isSelectionConfirmed(pending, saved[field])) {
                next = { ...next, [field]: undefined };
            }
        }
        if (next !== selectionDraft.current) {
            selectionDraft.current = next;
            setSelections(next);
        }
    }, [issue]);

    if (!open || !issue) return null;
    const issueId = issue.id;

    async function saveField(field: EditableField, value: FieldValue) {
        try {
            const response = await fetch(`/issues/${issueId}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ [field]: value }),
            });
            if (!response.ok || !response.headers.get('content-type')?.includes('application/json')) {
                const body = await response.json().catch(() => null);
                const message = [body?.errors?.[field]].flat()[0] ?? body?.message;
                throw new Error(typeof message === 'string' ? message : t('agile.board.updateFailed'));
            }
            setFailures((current) => setIssueFieldFailure(current, field));
            onUpdated();
        } catch (error) {
            setFailures((current) =>
                setIssueFieldFailure(current, field, {
                    value,
                    message: error instanceof Error ? error.message : t('agile.board.requestFailed'),
                }),
            );
        }
    }

    function patchField(field: EditableField, value: FieldValue) {
        const pending = (fieldWrites.current.get(field) ?? Promise.resolve()).then(() => saveField(field, value));
        fieldWrites.current.set(field, pending);
        void pending.finally(() => {
            if (fieldWrites.current.get(field) === pending) fieldWrites.current.delete(field);
        });
    }

    function revertField(field: EditableField) {
        if (fieldWrites.current.has(field)) return;
        if (field === 'summary' || field === 'story_points' || field === 'due_date') {
            setDrafts((current) => ({ ...current, [draftFields[field]]: undefined }));
        }
        if (field === 'component_ids' || field === 'fix_version_ids') {
            selectionDraft.current = { ...selectionDraft.current, [field]: undefined };
            setSelections(selectionDraft.current);
        }
        setFailures((current) => setIssueFieldFailure(current, field));
    }

    async function saveDescription(issueId: number, version = descriptionDraft.version) {
        setSavingDescription(true);
        setDescriptionError('');
        try {
            const response = await fetch(`/issues/${issueId}/description`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    description_json: descriptionDraft.document,
                    expected_description_version: version,
                }),
            });
            if (response.status === 409) {
                setConflict(await response.json());
            } else if (response.ok) {
                setEditingDescription(false);
                setConflict(undefined);
                onUpdated();
            } else {
                setDescriptionError(t('agile.board.updateFailed'));
            }
        } catch {
            setDescriptionError(t('agile.board.requestFailed'));
        } finally {
            setSavingDescription(false);
        }
    }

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

    function toggleSelection(field: IssueSelectionField, saved: { id: number }[], id: number) {
        const next = toggleIssueSelection(
            selectionDraft.current[field],
            saved.map((item) => item.id),
            id,
        );
        selectionDraft.current = { ...selectionDraft.current, [field]: next };
        setSelections(selectionDraft.current);
        patchField(field, next);
    }

    function toggleLabel(labelName: string) {
        if (!issue) return;
        const current = issue.labels.map((l) => l.name);
        const next = current.includes(labelName) ? current.filter((n) => n !== labelName) : [...current, labelName];
        patchField('labels', next);
    }

    function addCustomLabel() {
        const trimmed = newLabel.trim();
        if (!trimmed || !issue) return;
        const current = issue.labels.map((l) => l.name);
        if (!current.includes(trimmed)) {
            patchField('labels', [...current, trimmed]);
        }
        setNewLabel('');
    }

    async function toggleFlag() {
        if (!issue || togglingFlag || !permissions.canEdit) return;
        setTogglingFlag(true);
        try {
            const response = await fetch(`/issues/${issue.id}/flag`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ is_flagged: !issue.is_flagged }),
            });
            if (response.ok) onUpdated();
        } finally {
            setTogglingFlag(false);
        }
    }

    return (
        <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
            <DialogContent
                data-testid="issue-slide-over"
                data-mode={mode}
                aria-describedby={undefined}
                className={`flex flex-col bg-[var(--bg-canvas)] p-0 shadow-2xl ${
                    mode === 'modal'
                        ? 'max-h-[90dvh] max-w-3xl'
                        : 'top-0 right-0 left-auto h-dvh w-full translate-x-0 translate-y-0 rounded-none'
                }`}
            >
                <DialogTitle className="sr-only">
                    {issue.key} — {issue.summary}
                </DialogTitle>
                <div className="flex items-center justify-between border-b border-[var(--border-default)] py-3.5 pr-14 pl-5">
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
                        {permissions.canEdit && (
                            <Button
                                type="button"
                                size="sm"
                                variant={issue.is_flagged ? 'secondary' : 'ghost'}
                                disabled={togglingFlag}
                                onClick={() => void toggleFlag()}
                                className={`h-7 gap-1 px-2 text-xs ${issue.is_flagged ? 'text-[var(--warning-fg)]' : 'text-[var(--text-muted)]'}`}
                                title={issue.is_flagged ? t('agile.board.removeFlag') : t('agile.board.addFlag')}
                            >
                                <Flag className="h-3.5 w-3.5" />
                            </Button>
                        )}
                    </div>
                </div>

                <div className="flex-1 overflow-y-auto p-5 space-y-5">
                    <div className="space-y-1.5">
                        <Label className="text-xs text-[var(--text-muted)]">{t('globalCreate.summaryLabel')}</Label>
                        <Input
                            disabled={!permissions.canEdit}
                            value={summaryDraft}
                            onChange={(e) => {
                                const value = e.target.value;
                                setDrafts((current) => ({ ...current, summary: value }));
                            }}
                            onBlur={() => {
                                if (failures.summary) return;
                                const trimmed = summaryDraft.trim();
                                setDrafts((current) => ({
                                    ...current,
                                    summary: trimmed !== summary ? trimmed : undefined,
                                }));
                                if (trimmed !== issue.summary) {
                                    void patchField('summary', trimmed);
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

                    <div className="space-y-1.5">
                        <Label className="text-xs text-[var(--text-muted)]">{t('issues.description')}</Label>
                        {editingDescription ? (
                            <>
                                <TipTapEditor
                                    key={descriptionDraft.version}
                                    value={descriptionDraft.document}
                                    onChange={(document) =>
                                        setDescriptionDraft((current) => ({ ...current, document }))
                                    }
                                    minHeight="96px"
                                />
                                {conflict && (
                                    <ConcurrencyBanner
                                        conflict={conflict}
                                        saving={savingDescription}
                                        onReloadLatest={() => {
                                            setDescriptionDraft({
                                                document: conflict.current_description_json,
                                                version: conflict.current_description_version,
                                            });
                                            setConflict(undefined);
                                        }}
                                        onOverwrite={() =>
                                            void saveDescription(issue.id, conflict.current_description_version)
                                        }
                                    />
                                )}
                                {descriptionError && (
                                    <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                        {descriptionError}
                                    </p>
                                )}
                                <div className="flex justify-end gap-2">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        disabled={savingDescription}
                                        onClick={() => {
                                            setEditingDescription(false);
                                            setConflict(undefined);
                                        }}
                                    >
                                        {t('common.cancel')}
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        disabled={savingDescription || !!conflict}
                                        onClick={() => void saveDescription(issue.id)}
                                    >
                                        {t('common.save')}
                                    </Button>
                                </div>
                            </>
                        ) : (
                            <>
                                <TipTapRenderer doc={description.document} fallbackText={issue.description_text} />
                                {permissions.canEdit && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        onClick={() => {
                                            setDescriptionDraft(description);
                                            setDescriptionError('');
                                            setEditingDescription(true);
                                        }}
                                    >
                                        {t('common.edit')}
                                    </Button>
                                )}
                            </>
                        )}
                    </div>

                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.assignee')}</Label>
                            <Select
                                disabled={!permissions.canAssign}
                                value={issue.assignee_id ? String(issue.assignee_id) : 'unassigned'}
                                onValueChange={(v) =>
                                    void patchField('assignee_id', v === 'unassigned' ? null : Number(v))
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
                                onValueChange={(v) => void patchField('priority_id', Number(v))}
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
                                onChange={(e) => {
                                    const value = e.target.value;
                                    setDrafts((current) => ({ ...current, storyPoints: value }));
                                }}
                                onBlur={() => {
                                    if (failures.story_points) return;
                                    const raw = storyPointsDraft.trim();
                                    const next = raw ? Number(raw) : null;
                                    setDrafts((current) => ({
                                        ...current,
                                        storyPoints: next !== issue.story_points ? String(next ?? '') : undefined,
                                    }));
                                    if (next !== issue.story_points) {
                                        void patchField('story_points', next);
                                    }
                                }}
                                className="h-8 text-xs"
                            />
                        </div>

                        <div className="space-y-1">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.startDate')}</Label>
                            <Input
                                type="date"
                                disabled={!permissions.canEdit}
                                value={startDateDraft}
                                onChange={(e) => {
                                    const next = e.target.value;
                                    setDrafts((current) => ({ ...current, startDate: next }));
                                    if (!failures.start_date) patchField('start_date', next || null);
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
                                    setDrafts((current) => ({ ...current, dueDate: next }));
                                    if (!failures.due_date) patchField('due_date', next || null);
                                }}
                                className="h-8 text-xs"
                            />
                        </div>

                        {metadata.teams.length > 0 && (
                            <div className="space-y-1">
                                <Label className="text-xs text-[var(--text-muted)]">{t('issues.team')}</Label>
                                <Select
                                    disabled={!permissions.canEdit}
                                    value={issue.team_id ? String(issue.team_id) : 'none'}
                                    onValueChange={(v) => void patchField('team_id', v === 'none' ? null : Number(v))}
                                >
                                    <SelectTrigger className="h-8 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('common.none')}</SelectItem>
                                        {metadata.teams.map((tm) => (
                                            <SelectItem key={tm.id} value={String(tm.id)}>
                                                {tm.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        {metadata.resolutions.length > 0 && (
                            <div className="space-y-1">
                                <Label className="text-xs text-[var(--text-muted)]">{t('issues.resolution')}</Label>
                                <Select
                                    disabled={!permissions.canEdit}
                                    value={issue.resolution_id ? String(issue.resolution_id) : 'none'}
                                    onValueChange={(v) =>
                                        void patchField('resolution_id', v === 'none' ? null : Number(v))
                                    }
                                >
                                    <SelectTrigger className="h-8 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('common.none')}</SelectItem>
                                        {metadata.resolutions.map((r) => (
                                            <SelectItem key={r.id} value={String(r.id)}>
                                                {r.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        {sprints.length > 0 && (
                            <div className="space-y-1">
                                <Label className="text-xs text-[var(--text-muted)]">
                                    {t('agile.reports.selectSprint')}
                                </Label>
                                <Select
                                    disabled={!permissions.canManageSprints}
                                    value={issue.sprint_id ? String(issue.sprint_id) : 'backlog'}
                                    onValueChange={(v) =>
                                        void patchField('sprint_id', v === 'backlog' ? null : Number(v))
                                    }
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
                                    onValueChange={(v) => void patchField('epic_id', v === 'none' ? null : Number(v))}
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

                    <div className="space-y-1.5">
                        <Label className="text-xs text-[var(--text-muted)]">{t('issues.labels')}</Label>
                        <div className="flex flex-wrap gap-1.5">
                            {Array.from(
                                new Map([
                                    ...(metadata.labels ?? []).map((l) => [l.name, l] as const),
                                    ...issue.labels.map((l) => [l.name, l] as const),
                                ]).values(),
                            ).map((label) => {
                                const active = issue.labels.some((il) => il.name === label.name);
                                return (
                                    <button
                                        key={label.name}
                                        type="button"
                                        disabled={!permissions.canEdit}
                                        aria-pressed={active}
                                        onClick={() => toggleLabel(label.name)}
                                        className={`rounded-md border px-2 py-0.5 text-xs cursor-pointer transition-colors ${
                                            active
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'border-[var(--border-default)] text-[var(--text-secondary)]'
                                        }`}
                                    >
                                        {label.name}
                                    </button>
                                );
                            })}
                        </div>
                        {permissions.canEdit && (
                            <div className="flex items-center gap-1.5 pt-1">
                                <Input
                                    value={newLabel}
                                    onChange={(e) => setNewLabel(e.target.value)}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Enter') {
                                            e.preventDefault();
                                            addCustomLabel();
                                        }
                                    }}
                                    placeholder={t('issues.addLabelPlaceholder')}
                                    className="h-7 text-xs"
                                />
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    disabled={!newLabel.trim()}
                                    onClick={addCustomLabel}
                                    className="h-7 gap-1 px-2 text-xs"
                                >
                                    <Plus className="h-3 w-3" />
                                </Button>
                            </div>
                        )}
                    </div>

                    {metadata.components.length > 0 && (
                        <div className="space-y-1.5">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.components')}</Label>
                            <div className="flex flex-wrap gap-1.5">
                                {metadata.components.map((c) => {
                                    const active =
                                        selections.component_ids?.includes(c.id) ??
                                        issue.components.some((ic) => ic.id === c.id);
                                    function toggleLabel(labelName: string) {
                                        if (!issue) return;
                                        const current = issue.labels.map((l) => l.name);
                                        const next = current.includes(labelName)
                                            ? current.filter((n) => n !== labelName)
                                            : [...current, labelName];
                                        patchField('labels', next);
                                    }

                                    function addCustomLabel() {
                                        const trimmed = newLabel.trim();
                                        if (!trimmed || !issue) return;
                                        const current = issue.labels.map((l) => l.name);
                                        if (!current.includes(trimmed)) {
                                            patchField('labels', [...current, trimmed]);
                                        }
                                        setNewLabel('');
                                    }

                                    async function toggleFlag() {
                                        if (!issue || togglingFlag || !permissions.canEdit) return;
                                        setTogglingFlag(true);
                                        try {
                                            const response = await fetch(`/issues/${issue.id}/flag`, {
                                                method: 'PATCH',
                                                headers: buildJsonHeaders(),
                                                body: JSON.stringify({ is_flagged: !issue.is_flagged }),
                                            });
                                            if (response.ok) onUpdated();
                                        } finally {
                                            setTogglingFlag(false);
                                        }
                                    }

                                    return (
                                        <button
                                            key={c.id}
                                            type="button"
                                            disabled={!permissions.canEdit}
                                            aria-pressed={active}
                                            onClick={() => toggleSelection('component_ids', issue.components, c.id)}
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

                    <IssueCustomFields
                        key={issue.id}
                        issueId={issue.id}
                        fields={metadata.customFields ?? []}
                        values={issue.custom_fields}
                        users={metadata.users}
                        canEdit={permissions.canEdit}
                        onSaved={() => onUpdated()}
                    />

                    {metadata.versions.length > 0 && (
                        <div className="space-y-1.5">
                            <Label className="text-xs text-[var(--text-muted)]">{t('issues.fixVersions')}</Label>
                            <div className="flex flex-wrap gap-1.5">
                                {metadata.versions.map((v) => {
                                    const active =
                                        selections.fix_version_ids?.includes(v.id) ??
                                        issue.fix_versions.some((iv) => iv.id === v.id);
                                    function toggleLabel(labelName: string) {
                                        if (!issue) return;
                                        const current = issue.labels.map((l) => l.name);
                                        const next = current.includes(labelName)
                                            ? current.filter((n) => n !== labelName)
                                            : [...current, labelName];
                                        patchField('labels', next);
                                    }

                                    function addCustomLabel() {
                                        const trimmed = newLabel.trim();
                                        if (!trimmed || !issue) return;
                                        const current = issue.labels.map((l) => l.name);
                                        if (!current.includes(trimmed)) {
                                            patchField('labels', [...current, trimmed]);
                                        }
                                        setNewLabel('');
                                    }

                                    async function toggleFlag() {
                                        if (!issue || togglingFlag || !permissions.canEdit) return;
                                        setTogglingFlag(true);
                                        try {
                                            const response = await fetch(`/issues/${issue.id}/flag`, {
                                                method: 'PATCH',
                                                headers: buildJsonHeaders(),
                                                body: JSON.stringify({ is_flagged: !issue.is_flagged }),
                                            });
                                            if (response.ok) onUpdated();
                                        } finally {
                                            setTogglingFlag(false);
                                        }
                                    }

                                    return (
                                        <button
                                            key={v.id}
                                            type="button"
                                            disabled={!permissions.canEdit}
                                            aria-pressed={active}
                                            onClick={() => toggleSelection('fix_version_ids', issue.fix_versions, v.id)}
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

                    {linkedDocs.length > 0 && (
                        <div
                            className="border-t border-[var(--border-subtle)] pt-3 space-y-1.5"
                            data-testid="slideover-linked-docs"
                        >
                            <span className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-secondary)]">
                                <FileText className="h-3.5 w-3.5" />
                                <span>
                                    {t('docs.issuePanel.title')} ({linkedDocs.length})
                                </span>
                            </span>
                            <ul className="space-y-1">
                                {linkedDocs.map((doc) => (
                                    <li key={doc.id}>
                                        <Link
                                            href={doc.url}
                                            className="flex items-center gap-2 rounded-md px-1.5 py-1 text-xs text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                                        >
                                            <span className="w-4 text-center">{doc.icon_emoji ?? '📄'}</span>
                                            <span className="min-w-0 flex-1 truncate font-medium">
                                                {doc.title || t('docs.untitled')}
                                            </span>
                                            <span className="shrink-0 font-mono text-[10px] text-[var(--text-muted)]">
                                                {doc.project_key ?? t('docs.scopeWorkspace')}
                                            </span>
                                        </Link>
                                    </li>
                                ))}
                            </ul>
                        </div>
                    )}

                    <IssueActivityPanel key={issue.id} issueId={issue.id} revision={activityRevision} />
                    {(Object.keys(failures) as EditableField[]).map((field) => {
                        const failure = failures[field];
                        if (!failure) return null;
                        const retryValue =
                            field === 'summary'
                                ? summaryDraft.trim()
                                : field === 'story_points'
                                  ? storyPointsDraft.trim()
                                      ? Number(storyPointsDraft)
                                      : null
                                  : field === 'start_date'
                                    ? startDateDraft || null
                                    : field === 'due_date'
                                      ? dueDateDraft || null
                                      : failure.value;
                        return (
                            <div key={field} className="space-y-1">
                                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                    {t(fieldLabels[field])}: {failure.message}
                                </p>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => {
                                        if (fieldWrites.current.has(field)) return;
                                        if (
                                            field === 'summary' ||
                                            field === 'story_points' ||
                                            field === 'start_date' ||
                                            field === 'due_date'
                                        ) {
                                            setDrafts((current) => ({
                                                ...current,
                                                [draftFields[field]]: String(retryValue ?? ''),
                                            }));
                                        }
                                        patchField(field, retryValue);
                                    }}
                                >
                                    {t('projectUi.retryField')}
                                </Button>
                                <Button type="button" size="sm" variant="ghost" onClick={() => revertField(field)}>
                                    {t('projectUi.revertField')}
                                </Button>
                            </div>
                        );
                    })}
                    {refreshFailed && (
                        <p role="alert" className="text-xs text-[var(--danger-fg)]">
                            {t('agile.board.requestFailed')}
                        </p>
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
            </DialogContent>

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
        </Dialog>
    );
}
