import { Link, router, usePage } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import {
    Archive,
    ArchiveRestore,
    ArrowRightLeft,
    Check,
    Clock,
    Copy,
    FileText,
    GitBranch,
    Layers,
    PauseCircle,
    Plus,
    Terminal,
    Trash2,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { TransitionScreenModal, type TransitionSubmitPayload } from '@/components/boards/TransitionScreenModal';
import { TipTapEditor, TipTapRenderer } from '@/components/editor/TipTapEditor';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { ManualTriggerBar } from '@/components/automation/ManualTriggerBar';
import { CommandWindowModal } from '@/components/issues/CommandWindowModal';
import { PluginIssueActionItems, PluginIssueDetailPanels } from '@/components/integrations/PluginUiSlotRenderer';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { SharedPageProps, UserSummary } from '@/types/auth';
import type { AvailableTransitionDto } from '@/types/board';
import type {
    ActivityDto,
    AttachmentDto,
    ChecklistItemDto,
    CommentDto,
    DescriptionConflictPayload,
    IssueDetailDto,
    IssueLinkDto,
    IssueMetadata,
    IssuePermissions,
    IssueSummaryDto,
    WorklogDto,
} from '@/types/issue';
import type { LinkedDocDto } from '@/types/issue';
import type { IssueDevLinkDto } from '@/types/automation';
import type { UiSlotPayload } from '@/types/integrations';
import type {
    ConfluenceInstanceDto,
    DevDeploymentDto,
    DevPipelineDto,
    GitLabRepoMappingDto,
    IssueConfluenceLinkDto,
} from '@/types/enterprise-integrations';
import { ActivityStream } from './ActivityStream';
import { AttachmentLightbox } from './AttachmentLightbox';
import { ConcurrencyBanner } from './ConcurrencyBanner';
import { ConfluencePagesPanel } from './ConfluencePagesPanel';
import { DevPanel } from './DevPanel';
import { IssueChecklistPanel } from './IssueChecklistPanel';
import { IssueLinksPanel } from './IssueLinksPanel';
import { IssueCustomFields } from './IssueCustomFields';
import { PresenceBar } from './PresenceBar';
import { WatchersVotersBar } from './WatchersVotersBar';
import { WorklogModal } from './WorklogModal';

function formatMinutes(minutes: number | null): string {
    if (!minutes || minutes <= 0) return '0m';
    const d = Math.floor(minutes / (8 * 60));
    const rem = minutes % (8 * 60);
    const h = Math.floor(rem / 60);
    const m = rem % 60;
    const parts: string[] = [];
    if (d > 0) parts.push(`${d}d`);
    if (h > 0) parts.push(`${h}h`);
    if (m > 0) parts.push(`${m}m`);
    return parts.join(' ');
}

export function IssueDetailView({
    issue,
    subtasks,
    epicChildren,
    comments,
    activities,
    attachments,
    links,
    worklogs,
    watchers,
    voters,
    devLinks = [],
    confluenceLinks = [],
    confluenceInstances = [],
    gitlabMappings = [],
    devPipelines = [],
    devDeployments = [],
    pluginSlots,
    isWatching,
    hasVoted,
    permissions,
    metadata,
    availableTransitions = [],
    linkedDocs = [],
    checklistItems,
}: {
    issue: IssueDetailDto;
    subtasks: IssueSummaryDto[];
    epicChildren: IssueSummaryDto[];
    comments: CommentDto[];
    activities: ActivityDto[];
    attachments: AttachmentDto[];
    links: IssueLinkDto[];
    worklogs: WorklogDto[];
    watchers: UserSummary[];
    voters: UserSummary[];
    devLinks?: IssueDevLinkDto[];
    confluenceLinks?: IssueConfluenceLinkDto[];
    confluenceInstances?: ConfluenceInstanceDto[];
    gitlabMappings?: GitLabRepoMappingDto[];
    devPipelines?: DevPipelineDto[];
    devDeployments?: DevDeploymentDto[];
    pluginSlots?: UiSlotPayload[];
    isWatching: boolean;
    hasVoted: boolean;
    permissions: IssuePermissions;
    metadata: IssueMetadata;
    availableTransitions?: AvailableTransitionDto[];
    linkedDocs?: LinkedDocDto[];
    checklistItems?: ChecklistItemDto[];
}) {
    const { t } = useTranslation();
    const pageProps = usePage<SharedPageProps>().props;
    const resolvedPluginSlots = pluginSlots ?? (pageProps.pluginSlots as UiSlotPayload[] | undefined) ?? [];

    const [copied, setCopied] = useState(false);
    const [commandWindowOpen, setCommandWindowOpen] = useState(false);
    const [editingSummary, setEditingSummary] = useState(false);
    const [summaryDraft, setSummaryDraft] = useState(issue.summary);

    const [editingDescription, setEditingDescription] = useState(false);
    const [descriptionDraft, setDescriptionDraft] = useState<Record<string, unknown> | null>(issue.description_json);
    const [expectedVersion, setExpectedVersion] = useState(issue.description_version);
    const [savingDesc, setSavingDesc] = useState(false);
    const [conflict, setConflict] = useState<DescriptionConflictPayload | null>(null);

    const [addingSubtask, setAddingSubtask] = useState(false);
    const [subtaskSummary, setSubtaskSummary] = useState('');

    const [worklogOpen, setWorklogOpen] = useState(false);
    const [moveOpen, setMoveOpen] = useState(false);
    const [deleteConfirmOpen, setDeleteConfirmOpen] = useState(false);
    const [moveTargetProjectId, setMoveTargetProjectId] = useState(
        String(metadata.projects.find((p) => p.id !== issue.project_id)?.id ?? issue.project_id),
    );
    const [newLabel, setNewLabel] = useState('');
    const [storyPointsDraft, setStoryPointsDraft] = useState(
        issue.story_points !== null && issue.story_points !== undefined ? String(issue.story_points) : '',
    );
    const [startDateDraft, setStartDateDraft] = useState(issue.start_date ?? '');
    const [dueDateDraft, setDueDateDraft] = useState(issue.due_date ?? '');
    const [pendingTransition, setPendingTransition] = useState<AvailableTransitionDto | null>(null);
    const [transitionModalOpen, setTransitionModalOpen] = useState(false);
    const [transitionErr, setTransitionErr] = useState<string | null>(null);
    const [transitioning, setTransitioning] = useState(false);

    const editingDescRef = useRef(editingDescription);
    editingDescRef.current = editingDescription;

    useEffect(() => {
        setSummaryDraft(issue.summary);
    }, [issue.summary]);

    useEffect(() => {
        setStoryPointsDraft(
            issue.story_points !== null && issue.story_points !== undefined ? String(issue.story_points) : '',
        );
    }, [issue.story_points]);

    useEffect(() => {
        setStartDateDraft(issue.start_date ?? '');
    }, [issue.start_date]);

    useEffect(() => {
        setDueDateDraft(issue.due_date ?? '');
    }, [issue.due_date]);

    useEffect(() => {
        if (!editingDescription) {
            setDescriptionDraft(issue.description_json);
            setExpectedVersion(issue.description_version);
        }
    }, [issue.description_json, issue.description_version, editingDescription]);

    useEcho<{ updated_fields?: string[] }>(`issues.${issue.id}`, ['IssueUpdated', 'IssueCommented'], () => {
        if (editingDescRef.current) {
            router.reload({
                only: ['comments', 'activities', 'attachments', 'links', 'worklogs', 'watchers', 'voters', 'devLinks'],
            });
        } else {
            router.reload({
                only: [
                    'issue',
                    'subtasks',
                    'epicChildren',
                    'comments',
                    'activities',
                    'attachments',
                    'links',
                    'worklogs',
                    'watchers',
                    'voters',
                    'devLinks',
                ],
            });
        }
    });

    const patchIssue = (payload: Record<string, unknown>) => {
        router.patch(`/issues/${issue.id}`, payload as never, { preserveScroll: true });
    };

    const saveSummary = () => {
        const trimmed = summaryDraft.trim();
        setEditingSummary(false);
        if (!trimmed || trimmed === issue.summary) {
            setSummaryDraft(issue.summary);
            return;
        }
        patchIssue({ summary: trimmed });
    };

    const saveDescription = async (versionOverride?: number) => {
        setSavingDesc(true);
        setConflict(null);
        try {
            const res = await fetch(`/issues/${issue.id}/description`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    description_json: descriptionDraft,
                    expected_description_version: versionOverride ?? expectedVersion,
                }),
            });

            if (res.status === 409) {
                const conflictData = (await res.json()) as DescriptionConflictPayload;
                setConflict(conflictData);
                return;
            }

            if (res.ok) {
                const data = (await res.json()) as { description_version: number };
                setExpectedVersion(data.description_version);
                setEditingDescription(false);
                router.reload({ only: ['issue', 'activities'] });
            }
        } finally {
            setSavingDesc(false);
        }
    };

    const reloadLatestDescription = () => {
        if (!conflict) return;
        setDescriptionDraft(conflict.current_description_json);
        setExpectedVersion(conflict.current_description_version);
        setConflict(null);
        router.reload({ only: ['issue', 'activities'] });
    };

    const createSubtask = (e: React.FormEvent) => {
        e.preventDefault();
        const subtaskType = metadata.issueTypes.find((it) => it.is_subtask || it.hierarchy_level === 0);
        if (!subtaskType || !subtaskSummary.trim()) return;
        router.post(
            `/projects/${issue.project_id}/issues`,
            {
                issue_type_id: subtaskType.id,
                summary: subtaskSummary.trim(),
                parent_id: issue.id,
            } as never,
            {
                preserveScroll: true,
                onSuccess: () => {
                    setSubtaskSummary('');
                    setAddingSubtask(false);
                },
            },
        );
    };

    const addLabel = (e: React.FormEvent) => {
        e.preventDefault();
        const name = newLabel.trim();
        if (!name) return;
        const next = Array.from(new Set([...issue.labels.map((l) => l.name), name]));
        setNewLabel('');
        patchIssue({ labels: next });
    };

    const removeLabel = (name: string) => {
        patchIssue({ labels: issue.labels.filter((l) => l.name !== name).map((l) => l.name) });
    };

    const executeTransition = async (payload: TransitionSubmitPayload) => {
        setTransitioning(true);
        setTransitionErr(null);
        try {
            const res = await fetch(`/issues/${issue.id}/transitions`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify(payload),
            });
            if (res.ok) {
                setTransitionModalOpen(false);
                setPendingTransition(null);
                router.reload();
                return;
            }
            const body = (await res.json().catch(() => ({}))) as {
                message?: string;
                error?: string;
                requires_screen?: boolean;
            };
            if (res.status === 422 && body.requires_screen && !transitionModalOpen && pendingTransition) {
                setTransitionModalOpen(true);
            }
            setTransitionErr(body.message || body.error || t('ui.transitionFailed'));
        } finally {
            setTransitioning(false);
        }
    };

    const handleTransitionSelect = (val: string) => {
        if (availableTransitions.length === 0) {
            patchIssue({ status_id: Number(val) });
            return;
        }
        const tr = availableTransitions.find((tItem) => String(tItem.id) === val);
        if (!tr) return;
        if (!tr.allowed) {
            setTransitionErr(tr.denial_reason || t('ui.transitionBlocked'));
            return;
        }
        setPendingTransition(tr);
        setTransitionErr(null);
        if (tr.requires_screen) {
            setTransitionModalOpen(true);
        } else {
            void executeTransition({
                transition_id: tr.id,
                to_status_id: tr.to_status_id,
                fields: {},
            });
        }
    };

    const toggleRelation = (field: 'component_ids' | 'fix_version_ids' | 'affects_version_ids', id: number) => {
        const currentIds =
            field === 'component_ids'
                ? issue.components.map((c) => c.id)
                : field === 'fix_version_ids'
                  ? issue.fix_versions.map((v) => v.id)
                  : issue.affects_versions.map((v) => v.id);
        const next = currentIds.includes(id) ? currentIds.filter((x) => x !== id) : [...currentIds, id];
        patchIssue({ [field]: next });
    };

    const submitMove = (e: React.FormEvent) => {
        e.preventDefault();
        router.post(
            `/issues/${issue.id}/move`,
            { target_project_id: Number(moveTargetProjectId) },
            { onSuccess: () => setMoveOpen(false) },
        );
    };

    const confirmDeleteIssue = () => {
        router.delete(`/issues/${issue.id}`, {
            onFinish: () => setDeleteConfirmOpen(false),
        });
    };

    const archiveIssue = () => {
        router.post(
            `/issues/${issue.id}/archive`,
            {},
            {
                preserveScroll: true,
                onSuccess: () => toast.success(t('issues.archivedSuccess', { key: issue.key })),
            },
        );
    };

    const restoreIssue = () => {
        router.delete(`/issues/${issue.id}/archive`, {
            preserveScroll: true,
            onSuccess: () => toast.success(t('issues.restoredSuccess', { key: issue.key })),
        });
    };

    const copyKey = () => {
        void navigator.clipboard?.writeText(issue.key);
        setCopied(true);
        setTimeout(() => setCopied(false), 1500);
    };

    const totalBudget = (issue.time_spent_minutes || 0) + (issue.remaining_estimate_minutes || 0);
    const spentPct = totalBudget > 0 ? Math.min(100, Math.round((issue.time_spent_minutes / totalBudget) * 100)) : 0;
    const isSubtask = issue.issue_type.is_subtask || issue.issue_type.hierarchy_level === 0;
    const isEpic = issue.issue_type.hierarchy_level >= 2;
    const otherProjects = metadata.projects.filter((p) => p.id !== issue.project_id);

    return (
        <div className="space-y-5" data-testid="issue-detail-view">
            {/* Top breadcrumb + presence + actions */}
            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-default)] pb-3">
                <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--text-muted)]">
                    <Link href="/projects" className="hover:underline">
                        {t('nav.projects')}
                    </Link>
                    <span>/</span>
                    <Link href={`/projects/${issue.project_id}/issues`} className="hover:underline font-medium">
                        {issue.project.name}
                    </Link>
                    {issue.epic && (
                        <>
                            <span>/</span>
                            <Link
                                href={`/browse/${issue.epic.key}`}
                                className="rounded bg-[#EAE6FF] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[#403294] dark:bg-[#2E254D] dark:text-[#C0B6F2]"
                            >
                                {issue.epic.key}
                            </Link>
                        </>
                    )}
                    {issue.parent && issue.parent.id !== issue.epic_id && (
                        <>
                            <span>/</span>
                            <Link href={`/browse/${issue.parent.key}`} className="font-mono hover:underline">
                                {issue.parent.key}
                            </Link>
                        </>
                    )}
                    <span>/</span>
                    <span className="inline-flex items-center gap-1.5 font-mono font-semibold text-[var(--text-primary)]">
                        <IssueTypeIcon
                            slug={issue.issue_type.slug}
                            icon={issue.issue_type.icon}
                            color={issue.issue_type.color}
                            size={15}
                            title={issue.issue_type.name}
                        />
                        <span data-testid="issue-key-badge">{issue.key}</span>
                    </span>
                    <button
                        type="button"
                        onClick={copyKey}
                        title={t('issues.copyKey')}
                        className="text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                        {copied ? <Check className="h-3.5 w-3.5 text-[#1F845A]" /> : <Copy className="h-3.5 w-3.5" />}
                    </button>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                    <PresenceBar issueId={issue.id} />
                    <WatchersVotersBar
                        issueId={issue.id}
                        watchers={watchers}
                        voters={voters}
                        isWatching={isWatching}
                        hasVoted={hasVoted}
                        canManageWatchers={permissions.canManageWatchers}
                        orgUsers={metadata.users}
                    />
                    <PluginIssueActionItems slots={resolvedPluginSlots} />
                    {permissions.canEdit &&
                        (issue.archived_at ? (
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={restoreIssue}
                                data-testid="issue-restore-btn"
                                className="h-8 gap-1.5 text-xs"
                            >
                                <ArchiveRestore className="h-3.5 w-3.5" />
                                <span>{t('issues.restore')}</span>
                            </Button>
                        ) : (
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={archiveIssue}
                                data-testid="issue-archive-btn"
                                className="h-8 gap-1.5 text-xs"
                            >
                                <Archive className="h-3.5 w-3.5" />
                                <span>{t('issues.archive')}</span>
                            </Button>
                        ))}
                    {permissions.canEdit && otherProjects.length > 0 && (
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={() => setMoveOpen(true)}
                            data-testid="move-issue-btn"
                            className="h-8 gap-1.5 text-xs"
                        >
                            <ArrowRightLeft className="h-3.5 w-3.5" />
                            <span>{t('issues.moveIssue')}</span>
                        </Button>
                    )}
                    <ManualTriggerBar
                        projectId={issue.project_id}
                        placement="issue_card"
                        issueId={issue.id}
                        onTriggered={() => router.reload()}
                    />
                    {permissions.canEdit && (
                        <>
                            <Button
                                type="button"
                                variant={issue.is_on_hold ? 'secondary' : 'ghost'}
                                size="sm"
                                onClick={() => patchIssue({ is_on_hold: !issue.is_on_hold })}
                                data-testid="toggle-on-hold-btn"
                                className="h-8 gap-1 text-xs"
                            >
                                <PauseCircle className="h-3.5 w-3.5" />
                                <span>{issue.is_on_hold ? t('powerUx.resume') : t('powerUx.onHold')}</span>
                            </Button>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                onClick={() => setCommandWindowOpen(true)}
                                data-testid="open-command-window-btn"
                                aria-label={t('powerUx.commandWindowTitle')}
                                title={`${t('powerUx.commandWindowTitle')} (Ctrl+Alt+J)`}
                                className="h-8 w-8"
                            >
                                <Terminal className="h-4 w-4" />
                            </Button>
                        </>
                    )}
                    {permissions.canDelete && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            onClick={() => setDeleteConfirmOpen(true)}
                            data-testid="delete-issue-btn"
                            aria-label={t('issues.deleteIssue')}
                            className="h-8 w-8 text-[var(--danger-fg)]"
                        >
                            <Trash2 className="h-4 w-4" />
                        </Button>
                    )}
                </div>
            </div>

            {issue.archived_at && (
                <div
                    data-testid="issue-archived-banner"
                    className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-amber-500/40 bg-amber-500/10 px-4 py-2.5 text-xs"
                >
                    <div className="flex items-center gap-2.5">
                        <Archive className="h-4 w-4 shrink-0 text-amber-600 dark:text-amber-400" />
                        <div>
                            <p className="font-semibold text-[var(--text-primary)]">{t('issues.archivedBanner')}</p>
                            <p className="text-[11px] text-[var(--text-muted)]">{t('issues.archivedNotice')}</p>
                        </div>
                    </div>
                    <div className="flex items-center gap-3">
                        <Link
                            href={`/projects/${issue.project_id}/archived`}
                            className="font-medium text-[var(--accent-fg)] hover:underline"
                        >
                            {t('projects.archivedPage.title')}
                        </Link>
                        {permissions.canEdit && (
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={restoreIssue}
                                data-testid="restore-issue-banner-btn"
                                className="h-7 gap-1 text-xs"
                            >
                                <ArchiveRestore className="h-3.5 w-3.5" />
                                <span>{t('issues.restore')}</span>
                            </Button>
                        )}
                    </div>
                </div>
            )}

            <div className="grid gap-6 lg:grid-cols-3">
                {/* Main Left Column */}
                <div className="space-y-6 lg:col-span-2">
                    {/* Summary */}
                    <div>
                        {editingSummary && permissions.canEdit ? (
                            <div className="flex items-center gap-2">
                                <Input
                                    value={summaryDraft}
                                    onChange={(e) => setSummaryDraft(e.target.value)}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Enter') saveSummary();
                                        if (e.key === 'Escape') {
                                            setSummaryDraft(issue.summary);
                                            setEditingSummary(false);
                                        }
                                    }}
                                    autoFocus
                                    className="text-xl font-bold"
                                    data-testid="issue-summary-input"
                                />
                                <Button type="button" size="sm" onClick={saveSummary}>
                                    {t('common.save')}
                                </Button>
                            </div>
                        ) : (
                            <h1
                                onClick={() => permissions.canEdit && setEditingSummary(true)}
                                data-testid="issue-summary-heading"
                                className={`text-2xl font-bold tracking-tight text-[var(--text-primary)] ${
                                    permissions.canEdit
                                        ? 'cursor-pointer rounded px-1 -mx-1 hover:bg-[var(--bg-surface)]'
                                        : ''
                                }`}
                            >
                                {issue.summary}
                            </h1>
                        )}
                    </div>

                    {/* Description with TipTap & 409 Conflict Banner */}
                    <div className="space-y-2.5">
                        <div className="flex items-center justify-between">
                            <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('issues.description')}{' '}
                                <span className="font-mono text-[10px]">(v{expectedVersion})</span>
                            </h2>
                            {permissions.canEdit && !editingDescription && (
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    onClick={() => {
                                        setDescriptionDraft(issue.description_json);
                                        setExpectedVersion(issue.description_version);
                                        setEditingDescription(true);
                                    }}
                                    data-testid="edit-description-btn"
                                    className="h-7 text-xs"
                                >
                                    {t('common.edit')}
                                </Button>
                            )}
                        </div>

                        {conflict && (
                            <ConcurrencyBanner
                                conflict={conflict}
                                onReloadLatest={reloadLatestDescription}
                                onOverwrite={() => void saveDescription(conflict.current_description_version)}
                                saving={savingDesc}
                            />
                        )}

                        {editingDescription ? (
                            <div className="space-y-2.5">
                                <TipTapEditor
                                    value={descriptionDraft}
                                    onChange={setDescriptionDraft}
                                    placeholder={t('issues.descriptionPlaceholder')}
                                    minHeight="160px"
                                    testId="description-tiptap-editor"
                                />
                                <div className="flex justify-end gap-2">
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        onClick={() => {
                                            setEditingDescription(false);
                                            setConflict(null);
                                            setDescriptionDraft(issue.description_json);
                                        }}
                                    >
                                        {t('common.cancel')}
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        disabled={savingDesc}
                                        onClick={() => void saveDescription()}
                                        data-testid="save-description-btn"
                                    >
                                        {savingDesc ? t('common.saving') : t('issues.saveDescription')}
                                    </Button>
                                </div>
                            </div>
                        ) : (
                            <div
                                onClick={() => {
                                    if (!permissions.canEdit) return;
                                    setDescriptionDraft(issue.description_json);
                                    setExpectedVersion(issue.description_version);
                                    setEditingDescription(true);
                                }}
                                data-testid="issue-description-view"
                                className={`rounded-md border border-transparent p-2 -mx-2 ${
                                    permissions.canEdit
                                        ? 'cursor-pointer hover:border-[var(--border-default)] hover:bg-[var(--bg-surface)]'
                                        : ''
                                }`}
                            >
                                {issue.description_json || issue.description_text ? (
                                    <TipTapRenderer
                                        doc={issue.description_json}
                                        fallbackText={issue.description_text}
                                    />
                                ) : (
                                    <p className="text-sm text-[var(--text-muted)]">{t('issues.addDescription')}</p>
                                )}
                            </div>
                        )}
                    </div>

                    {/* Checklist */}
                    <IssueChecklistPanel
                        issueId={issue.id}
                        initialItems={checklistItems}
                        users={metadata.users}
                        canEdit={permissions.canEdit}
                        isSubtask={isSubtask}
                        onSubtaskCreated={() => router.reload({ only: ['subtasks', 'checklistItems'] })}
                    />

                    {/* Hierarchy: Sub-tasks or Epic Child Issues */}
                    {!isSubtask && (
                        <div className="space-y-2.5">
                            <div className="flex items-center justify-between">
                                <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    {isEpic ? (
                                        <Layers className="h-3.5 w-3.5" />
                                    ) : (
                                        <GitBranch className="h-3.5 w-3.5" />
                                    )}
                                    <span>
                                        {isEpic ? t('issues.childIssues') : t('issues.subtasks')} (
                                        {isEpic ? epicChildren.length : subtasks.length})
                                    </span>
                                </h3>
                                {!isEpic && permissions.canEdit && (
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        onClick={() => setAddingSubtask((s) => !s)}
                                        data-testid="add-subtask-toggle"
                                        className="h-7 gap-1 text-xs"
                                    >
                                        <Plus className="h-3.5 w-3.5" />
                                        <span>{t('issues.addSubtask')}</span>
                                    </Button>
                                )}
                            </div>

                            {addingSubtask && (
                                <form onSubmit={createSubtask} className="flex items-center gap-2">
                                    <Input
                                        value={subtaskSummary}
                                        onChange={(e) => setSubtaskSummary(e.target.value)}
                                        placeholder={t('globalCreate.summaryPlaceholder')}
                                        className="h-8 text-xs"
                                        data-testid="subtask-summary-input"
                                        required
                                    />
                                    <Button
                                        type="submit"
                                        size="sm"
                                        className="h-8 text-xs"
                                        data-testid="subtask-submit-btn"
                                    >
                                        {t('common.create')}
                                    </Button>
                                </form>
                            )}

                            {(isEpic ? epicChildren : subtasks).length > 0 && (
                                <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)]">
                                    {(isEpic ? epicChildren : subtasks).map((child) => (
                                        <Link
                                            key={child.id}
                                            href={`/browse/${child.key}`}
                                            className="flex items-center justify-between gap-2 px-3 py-2 text-xs hover:bg-[var(--bg-surface)]"
                                        >
                                            <div className="flex items-center gap-2 min-w-0">
                                                <IssueTypeIcon
                                                    slug={child.issue_type.slug}
                                                    icon={child.issue_type.icon}
                                                    color={child.issue_type.color}
                                                    size={14}
                                                    title={child.issue_type.name}
                                                />
                                                <span className="font-mono font-semibold text-[var(--accent-fg)] shrink-0">
                                                    {child.key}
                                                </span>
                                                <span className="truncate text-[var(--text-primary)]">
                                                    {child.summary}
                                                </span>
                                            </div>
                                            <StatusBadge
                                                name={child.status.name}
                                                category={child.status.category}
                                                className="text-[10px]"
                                            />
                                        </Link>
                                    ))}
                                </div>
                            )}
                        </div>
                    )}

                    {/* Attachments with Lightbox */}
                    <AttachmentLightbox issueId={issue.id} attachments={attachments} canEdit={permissions.canEdit} />

                    {/* Linked Issues */}
                    <IssueLinksPanel issueId={issue.id} links={links} canLink={permissions.canLink} />

                    {/* Activity Stream (All / Comments / History / Worklog) */}
                    <ActivityStream
                        issueId={issue.id}
                        comments={comments}
                        activities={activities}
                        worklogs={worklogs}
                        canComment={permissions.canComment}
                    />
                </div>

                {/* Right Sidebar Details */}
                <div className="space-y-4">
                    <div className="space-y-1.5">
                        {availableTransitions.length > 0 ? (
                            <Select
                                disabled={!permissions.canTransition}
                                value=""
                                onValueChange={handleTransitionSelect}
                            >
                                <SelectTrigger className="h-9 font-semibold" data-testid="issue-status-select">
                                    <SelectValue placeholder={issue.status.name} />
                                </SelectTrigger>
                                <SelectContent>
                                    {availableTransitions.map((tr) => (
                                        <SelectItem key={tr.id} value={String(tr.id)} disabled={!tr.allowed}>
                                            {tr.name} → {tr.to_status.name}
                                            {!tr.allowed && tr.denial_reason ? ` (${tr.denial_reason})` : ''}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        ) : (
                            <Select
                                disabled={!permissions.canTransition}
                                value={String(issue.status_id)}
                                onValueChange={(val) => patchIssue({ status_id: Number(val) })}
                            >
                                <SelectTrigger className="h-9 font-semibold" data-testid="issue-status-select">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {metadata.statuses.map((st) => (
                                        <SelectItem key={st.id} value={String(st.id)}>
                                            {st.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                        {transitionErr && <p className="text-xs text-[var(--danger-fg)]">{transitionErr}</p>}
                    </div>

                    <Card>
                        <CardHeader className="py-3 px-4">
                            <CardTitle className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('issues.details')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3.5 px-4 pb-4 text-xs">
                            <div className="grid grid-cols-3 items-center gap-2">
                                <span className="text-[var(--text-muted)]">{t('issues.assignee')}</span>
                                <div className="col-span-2">
                                    <Select
                                        disabled={!permissions.canAssign}
                                        value={issue.assignee_id ? String(issue.assignee_id) : 'unassigned'}
                                        onValueChange={(val) =>
                                            patchIssue({ assignee_id: val === 'unassigned' ? null : Number(val) })
                                        }
                                    >
                                        <SelectTrigger className="h-8 text-xs" data-testid="issue-assignee-select">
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
                            </div>

                            <div className="grid grid-cols-3 items-center gap-2">
                                <span className="text-[var(--text-muted)]">{t('issues.team')}</span>
                                <div className="col-span-2">
                                    <Select
                                        disabled={!permissions.canAssign}
                                        value={issue.team_id ? String(issue.team_id) : 'none'}
                                        onValueChange={(val) =>
                                            patchIssue({ team_id: val === 'none' ? null : Number(val) })
                                        }
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('globalCreate.noTeam')}</SelectItem>
                                            {metadata.teams.map((tm) => (
                                                <SelectItem key={tm.id} value={String(tm.id)}>
                                                    @{tm.handle}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>

                            <div className="grid grid-cols-3 items-center gap-2">
                                <span className="text-[var(--text-muted)]">{t('issues.reporter')}</span>
                                <span className="col-span-2 font-medium text-[var(--text-primary)]">
                                    {issue.reporter.name}
                                </span>
                            </div>

                            <div className="grid grid-cols-3 items-center gap-2">
                                <span className="text-[var(--text-muted)]">{t('issues.priority')}</span>
                                <div className="col-span-2">
                                    <Select
                                        disabled={!permissions.canEdit}
                                        value={String(issue.priority_id)}
                                        onValueChange={(val) => patchIssue({ priority_id: Number(val) })}
                                    >
                                        <SelectTrigger className="h-8 text-xs" data-testid="issue-priority-select">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {metadata.priorities.map((pr) => (
                                                <SelectItem key={pr.id} value={String(pr.id)}>
                                                    <span className="inline-flex items-center gap-1.5">
                                                        <PriorityIcon slug={pr.slug} color={pr.color} size={13} />
                                                        <span>{pr.name}</span>
                                                    </span>
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>

                            {!isEpic && !isSubtask && (
                                <div className="grid grid-cols-3 items-center gap-2">
                                    <span className="text-[var(--text-muted)]">{t('issues.epicLink')}</span>
                                    <div className="col-span-2">
                                        <Select
                                            disabled={!permissions.canEdit}
                                            value={issue.epic_id ? String(issue.epic_id) : 'none'}
                                            onValueChange={(val) =>
                                                patchIssue({ epic_id: val === 'none' ? null : Number(val) })
                                            }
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
                                </div>
                            )}

                            {(issue.rollup_children_total ?? 0) > 0 && (
                                <div className="space-y-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 p-2.5 text-xs">
                                    <div className="flex items-center justify-between gap-2">
                                        <span className="font-semibold text-[var(--text-secondary)]">
                                            {t('planning.rollupProgress')} ({issue.rollup_children_done ?? 0}/
                                            {issue.rollup_children_total})
                                        </span>
                                        <span className="font-mono font-semibold text-[var(--accent-fg)]">
                                            {issue.rolled_up_percent_done ?? 0}%
                                        </span>
                                    </div>
                                    <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--border-default)]">
                                        <div
                                            className="h-full bg-[var(--accent-primary)] transition-all"
                                            style={{ width: `${issue.rolled_up_percent_done ?? 0}%` }}
                                        />
                                    </div>
                                    <div className="flex flex-wrap items-center justify-between gap-1 text-[11px] text-[var(--text-muted)]">
                                        <span>
                                            {issue.rolled_up_start_date ?? '—'} → {issue.rolled_up_due_date ?? '—'}
                                        </span>
                                        {permissions.canEdit && (
                                            <Select
                                                value={issue.rollup_progress_mode ?? 'weighted'}
                                                onValueChange={(val) => patchIssue({ rollup_progress_mode: val })}
                                            >
                                                <SelectTrigger className="h-6 w-28 text-[10px]">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="weighted">{t('planning.rollupWeighted')}</SelectItem>
                                                    <SelectItem value="average">{t('planning.rollupAverage')}</SelectItem>
                                                </SelectContent>
                                            </Select>
                                        )}
                                    </div>
                                </div>
                            )}

                            {metadata.projects.length > 1 && (
                                <div className="space-y-1.5">
                                    <span className="text-[var(--text-muted)]">{t('planning.multiHomingProjects')}</span>
                                    <div className="flex flex-wrap items-center gap-1.5">
                                        {(issue.placements ?? []).map((pl) => (
                                            <Badge key={pl.id} variant="outline" className="gap-1 text-[11px]">
                                                <span>
                                                    {pl.project_key} · {pl.project_name}
                                                </span>
                                                {permissions.canEdit && (
                                                    <button
                                                        type="button"
                                                        onClick={() =>
                                                            router.delete(`/issues/${issue.id}/placements/${pl.project_id}`, {
                                                                preserveScroll: true,
                                                            })
                                                        }
                                                        className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                        aria-label={t('common.remove')}
                                                    >
                                                        ×
                                                    </button>
                                                )}
                                            </Badge>
                                        ))}
                                        {permissions.canEdit && (
                                            <Select
                                                value=""
                                                onValueChange={(val) => {
                                                    if (!val) return;
                                                    router.post(
                                                        `/issues/${issue.id}/placements`,
                                                        { project_id: Number(val) },
                                                        { preserveScroll: true },
                                                    );
                                                }}
                                            >
                                                <SelectTrigger className="h-7 w-40 text-xs">
                                                    <SelectValue placeholder={t('planning.addPlacement')} />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {metadata.projects
                                                        .filter(
                                                            (p) =>
                                                                p.id !== issue.project_id &&
                                                                !(issue.placements ?? []).some(
                                                                    (pl) => pl.project_id === p.id,
                                                                ),
                                                        )
                                                        .map((p) => (
                                                            <SelectItem key={p.id} value={String(p.id)}>
                                                                {p.key} · {p.name}
                                                            </SelectItem>
                                                        ))}
                                                </SelectContent>
                                            </Select>
                                        )}
                                    </div>
                                </div>
                            )}

                            <div className="grid grid-cols-3 items-center gap-2">
                                <span className="text-[var(--text-muted)]">{t('issues.storyPoints')}</span>
                                <div className="col-span-2">
                                    <Input
                                        type="number"
                                        step="0.5"
                                        min="0"
                                        disabled={!permissions.canEdit}
                                        value={storyPointsDraft}
                                        onChange={(e) => setStoryPointsDraft(e.target.value)}
                                        onBlur={() => {
                                            const val = storyPointsDraft.trim();
                                            const next = val ? Number(val) : null;
                                            if (next !== issue.story_points) {
                                                patchIssue({ story_points: next });
                                            }
                                        }}
                                        className="h-8 text-xs"
                                    />
                                </div>
                            </div>

                            {metadata.sprints && metadata.sprints.length > 0 && (
                                <div className="grid grid-cols-3 items-center gap-2">
                                    <span className="text-[var(--text-muted)]">{t('ui.sprintLabel')}</span>
                                    <div className="col-span-2">
                                        <Select
                                            disabled={!permissions.canEdit}
                                            value={issue.sprint_id ? String(issue.sprint_id) : 'none'}
                                            onValueChange={(val) =>
                                                patchIssue({ sprint_id: val === 'none' ? null : Number(val) })
                                            }
                                        >
                                            <SelectTrigger className="h-8 text-xs" data-testid="issue-sprint-select">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="none">{t('common.none')}</SelectItem>
                                                {metadata.sprints.map((sp) => (
                                                    <SelectItem key={sp.id} value={String(sp.id)}>
                                                        {sp.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                </div>
                            )}

                            {metadata.components.length > 0 && (
                                <div className="grid grid-cols-3 items-start gap-2">
                                    <span className="pt-1 text-[var(--text-muted)]">{t('issues.components')}</span>
                                    <div className="col-span-2 flex flex-wrap gap-1">
                                        {metadata.components.map((c) => {
                                            const active = issue.components.some((ic) => ic.id === c.id);
                                            return (
                                                <button
                                                    key={c.id}
                                                    type="button"
                                                    disabled={!permissions.canEdit}
                                                    onClick={() => toggleRelation('component_ids', c.id)}
                                                    className={`rounded border px-1.5 py-0.5 text-[10px] cursor-pointer ${
                                                        active
                                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)] font-semibold'
                                                            : 'border-[var(--border-default)] text-[var(--text-muted)]'
                                                    }`}
                                                >
                                                    {c.name}
                                                </button>
                                            );
                                        })}
                                    </div>
                                </div>
                            )}

                            {metadata.versions.length > 0 && (
                                <>
                                    <div className="grid grid-cols-3 items-start gap-2">
                                        <span className="pt-1 text-[var(--text-muted)]">{t('issues.fixVersions')}</span>
                                        <div className="col-span-2 flex flex-wrap gap-1">
                                            {metadata.versions.map((v) => {
                                                const active = issue.fix_versions.some((iv) => iv.id === v.id);
                                                return (
                                                    <button
                                                        key={v.id}
                                                        type="button"
                                                        disabled={!permissions.canEdit}
                                                        onClick={() => toggleRelation('fix_version_ids', v.id)}
                                                        className={`rounded border px-1.5 py-0.5 text-[10px] cursor-pointer ${
                                                            active
                                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)] font-semibold'
                                                                : 'border-[var(--border-default)] text-[var(--text-muted)]'
                                                        }`}
                                                    >
                                                        {v.name}
                                                    </button>
                                                );
                                            })}
                                        </div>
                                    </div>

                                    <div className="grid grid-cols-3 items-start gap-2">
                                        <span className="pt-1 text-[var(--text-muted)]">
                                            {t('issues.affectsVersions')}
                                        </span>
                                        <div className="col-span-2 flex flex-wrap gap-1">
                                            {metadata.versions.map((v) => {
                                                const active = issue.affects_versions.some((iv) => iv.id === v.id);
                                                return (
                                                    <button
                                                        key={v.id}
                                                        type="button"
                                                        disabled={!permissions.canEdit}
                                                        onClick={() => toggleRelation('affects_version_ids', v.id)}
                                                        className={`rounded border px-1.5 py-0.5 text-[10px] cursor-pointer ${
                                                            active
                                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)] font-semibold'
                                                                : 'border-[var(--border-default)] text-[var(--text-muted)]'
                                                        }`}
                                                    >
                                                        {v.name}
                                                    </button>
                                                );
                                            })}
                                        </div>
                                    </div>
                                </>
                            )}

                            <div className="grid grid-cols-3 items-start gap-2">
                                <span className="pt-1 text-[var(--text-muted)]">{t('issues.labels')}</span>
                                <div className="col-span-2 space-y-1.5">
                                    <div className="flex flex-wrap gap-1">
                                        {issue.labels.map((l) => (
                                            <Badge key={l.id} variant="outline" className="gap-1 text-[10px]">
                                                <span>{l.name}</span>
                                                {permissions.canEdit && (
                                                    <button
                                                        type="button"
                                                        onClick={() => removeLabel(l.name)}
                                                        className="hover:text-[var(--danger-fg)] cursor-pointer"
                                                    >
                                                        ×
                                                    </button>
                                                )}
                                            </Badge>
                                        ))}
                                    </div>
                                    {permissions.canEdit && (
                                        <form onSubmit={addLabel} className="flex gap-1">
                                            <Input
                                                value={newLabel}
                                                onChange={(e) => setNewLabel(e.target.value)}
                                                placeholder={t('ui.addLabelPlaceholder')}
                                                className="h-7 text-xs"
                                            />
                                        </form>
                                    )}
                                </div>
                            </div>

                            <div className="grid grid-cols-3 items-center gap-2">
                                <span className="text-[var(--text-muted)]">{t('issues.startDate')}</span>
                                <div className="col-span-2">
                                    <Input
                                        type="date"
                                        disabled={!permissions.canEdit}
                                        value={startDateDraft}
                                        onChange={(e) => {
                                            setStartDateDraft(e.target.value);
                                            patchIssue({ start_date: e.target.value || null });
                                        }}
                                        className="h-8 text-xs"
                                    />
                                </div>
                            </div>

                            <div className="grid grid-cols-3 items-center gap-2">
                                <span className="text-[var(--text-muted)]">{t('issues.dueDate')}</span>
                                <div className="col-span-2">
                                    <Input
                                        type="date"
                                        disabled={!permissions.canEdit}
                                        value={dueDateDraft}
                                        onChange={(e) => {
                                            setDueDateDraft(e.target.value);
                                            patchIssue({ due_date: e.target.value || null });
                                        }}
                                        className="h-8 text-xs"
                                    />
                                </div>
                            </div>

                            <details className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 px-2.5 py-2">
                                <summary className="cursor-pointer text-[11px] font-semibold text-[var(--text-secondary)]">
                                    {t('planning.advancedScheduling')}
                                </summary>
                                <div className="mt-2.5 space-y-2.5 text-xs">
                                    <div className="grid grid-cols-3 items-center gap-2">
                                        <span className="text-[var(--text-muted)]">{t('planning.schedulingMode')}</span>
                                        <div className="col-span-2">
                                            <Select
                                                disabled={!permissions.canEdit}
                                                value={issue.scheduling_mode ?? 'auto'}
                                                onValueChange={(val) => patchIssue({ scheduling_mode: val })}
                                            >
                                                <SelectTrigger className="h-7 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="auto">{t('planning.modeAuto')}</SelectItem>
                                                    <SelectItem value="manual">{t('planning.modeManual')}</SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    </div>
                                    <div className="grid grid-cols-3 items-center gap-2">
                                        <span className="text-[var(--text-muted)]">{t('planning.constraintType')}</span>
                                        <div className="col-span-2">
                                            <Select
                                                disabled={!permissions.canEdit}
                                                value={issue.constraint_type ?? 'asap'}
                                                onValueChange={(val) => patchIssue({ constraint_type: val })}
                                            >
                                                <SelectTrigger className="h-7 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="asap">ASAP</SelectItem>
                                                    <SelectItem value="alap">ALAP</SelectItem>
                                                    <SelectItem value="snet">SNET</SelectItem>
                                                    <SelectItem value="snlt">SNLT</SelectItem>
                                                    <SelectItem value="fnet">FNET</SelectItem>
                                                    <SelectItem value="fnlt">FNLT</SelectItem>
                                                    <SelectItem value="mso">MSO</SelectItem>
                                                    <SelectItem value="mfo">MFO</SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    </div>
                                    {issue.constraint_type &&
                                        issue.constraint_type !== 'asap' &&
                                        issue.constraint_type !== 'alap' && (
                                            <div className="grid grid-cols-3 items-center gap-2">
                                                <span className="text-[var(--text-muted)]">
                                                    {t('planning.constraintDate')}
                                                </span>
                                                <div className="col-span-2">
                                                    <Input
                                                        type="date"
                                                        disabled={!permissions.canEdit}
                                                        value={issue.constraint_date ?? ''}
                                                        onChange={(e) =>
                                                            patchIssue({ constraint_date: e.target.value || null })
                                                        }
                                                        className="h-7 text-xs"
                                                    />
                                                </div>
                                            </div>
                                        )}
                                    <div className="grid grid-cols-3 items-center gap-2">
                                        <span className="text-[var(--text-muted)]">{t('planning.deadlineDate')}</span>
                                        <div className="col-span-2">
                                            <Input
                                                type="date"
                                                disabled={!permissions.canEdit}
                                                value={issue.deadline_date ?? ''}
                                                onChange={(e) => patchIssue({ deadline_date: e.target.value || null })}
                                                className="h-7 text-xs"
                                            />
                                        </div>
                                    </div>
                                    <div className="grid grid-cols-3 items-center gap-2">
                                        <span className="text-[var(--text-muted)]">{t('planning.taskType')}</span>
                                        <div className="col-span-2">
                                            <Select
                                                disabled={!permissions.canEdit}
                                                value={issue.task_type ?? 'fixed_units'}
                                                onValueChange={(val) => patchIssue({ task_type: val })}
                                            >
                                                <SelectTrigger className="h-7 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="fixed_units">Fixed Units</SelectItem>
                                                    <SelectItem value="fixed_duration">Fixed Duration</SelectItem>
                                                    <SelectItem value="fixed_work">Fixed Work</SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    </div>
                                    <div className="flex flex-wrap gap-3 pt-1">
                                        <label className="flex items-center gap-1.5 text-[11px]">
                                            <input
                                                type="checkbox"
                                                disabled={!permissions.canEdit}
                                                checked={Boolean(issue.is_milestone)}
                                                onChange={(e) => patchIssue({ is_milestone: e.target.checked })}
                                            />
                                            {t('planning.milestoneTask')}
                                        </label>
                                        <label className="flex items-center gap-1.5 text-[11px]">
                                            <input
                                                type="checkbox"
                                                disabled={!permissions.canEdit}
                                                checked={Boolean(issue.effort_driven)}
                                                onChange={(e) => patchIssue({ effort_driven: e.target.checked })}
                                            />
                                            {t('planning.effortDriven')}
                                        </label>
                                        <label className="flex items-center gap-1.5 text-[11px]">
                                            <input
                                                type="checkbox"
                                                disabled={!permissions.canEdit}
                                                checked={Boolean(issue.is_inactive)}
                                                onChange={(e) => patchIssue({ is_inactive: e.target.checked })}
                                            />
                                            {t('planning.inactiveTask')}
                                        </label>
                                    </div>
                                </div>
                            </details>

                            {metadata.securityLevels && metadata.securityLevels.length > 0 && (
                                <div className="grid grid-cols-3 items-center gap-2">
                                    <span className="text-[var(--text-muted)]">{t('search.admin.securityLevel')}</span>
                                    <div className="col-span-2">
                                        <Select
                                            disabled={!permissions.canEdit}
                                            value={issue.security_level_id ? String(issue.security_level_id) : 'none'}
                                            onValueChange={(val) =>
                                                patchIssue({ security_level_id: val === 'none' ? null : Number(val) })
                                            }
                                        >
                                            <SelectTrigger className="h-8 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="none">
                                                    {t('search.admin.noSecurityLevel')}
                                                </SelectItem>
                                                {metadata.securityLevels.map((lv) => (
                                                    <SelectItem key={lv.id} value={String(lv.id)}>
                                                        {lv.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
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
                                onSaved={() => router.reload({ only: ['issue', 'activities'] })}
                            />

                            {/* Development Panel */}
                            <div className="border-t border-[var(--border-subtle)] pt-3">
                                <DevPanel
                                    links={devLinks}
                                    canEdit={permissions.canEdit}
                                    issueId={issue.id}
                                    issueKey={issue.key}
                                    projectId={issue.project_id}
                                    gitlabMappings={gitlabMappings}
                                    pipelines={devPipelines}
                                    deployments={devDeployments}
                                />
                            </div>

                            {/* Confluence Pages Panel */}
                            <ConfluencePagesPanel
                                issueId={issue.id}
                                issueKey={issue.key}
                                issueSummary={issue.summary}
                                projectId={issue.project_id}
                                links={confluenceLinks}
                                instances={confluenceInstances}
                                canEdit={permissions.canEdit}
                            />

                            {/* Native Docs mentioning this issue */}
                            <div
                                className="border-t border-[var(--border-subtle)] pt-3 space-y-2"
                                data-testid="issue-linked-docs"
                            >
                                <span className="flex items-center gap-1 font-medium text-[var(--text-secondary)]">
                                    <FileText className="h-3.5 w-3.5" />
                                    <span>
                                        {t('docs.issuePanel.title')} ({linkedDocs.length})
                                    </span>
                                </span>
                                {linkedDocs.length === 0 ? (
                                    <p className="text-xs text-[var(--text-muted)]">{t('docs.issuePanel.empty')}</p>
                                ) : (
                                    <ul className="space-y-1">
                                        {linkedDocs.map((doc) => (
                                            <li key={doc.id}>
                                                <Link
                                                    href={doc.url}
                                                    data-testid={`issue-linked-doc-${doc.id}`}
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
                                )}
                            </div>

                            {/* Plugin Issue Detail Panels */}
                            <PluginIssueDetailPanels
                                slots={resolvedPluginSlots}
                                context={
                                    pageProps.auth?.user && pageProps.auth.activeOrganization && !issue.archived_at
                                        ? {
                                              issue: issue.id,
                                              actor: pageProps.auth.user.id,
                                              organization: pageProps.auth.activeOrganization.id,
                                              project: issue.project_id,
                                              canEdit: permissions.canEdit,
                                          }
                                        : undefined
                                }
                            />

                            {/* Time Tracking */}
                            <div className="border-t border-[var(--border-subtle)] pt-3 space-y-2">
                                <div className="flex items-center justify-between">
                                    <span className="flex items-center gap-1 font-medium text-[var(--text-secondary)]">
                                        <Clock className="h-3.5 w-3.5" />
                                        <span>{t('issues.timeTracking')}</span>
                                    </span>
                                    {permissions.canWork && (
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            onClick={() => setWorklogOpen(true)}
                                            data-testid="open-worklog-btn"
                                            className="h-6 px-2 text-[11px] text-[var(--accent-fg)]"
                                        >
                                            {t('issues.logWork')}
                                        </Button>
                                    )}
                                </div>
                                <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                    <div
                                        className="h-full bg-[var(--accent-primary)] transition-all"
                                        style={{ width: `${spentPct}%` }}
                                    />
                                </div>
                                <div className="flex justify-between text-[11px] text-[var(--text-muted)]">
                                    <span>
                                        {t('issues.timeSpent')}: {formatMinutes(issue.time_spent_minutes)}
                                    </span>
                                    <span>
                                        {t('issues.remainingEstimate')}:{' '}
                                        {formatMinutes(issue.remaining_estimate_minutes)}
                                    </span>
                                </div>
                            </div>

                            <div className="border-t border-[var(--border-subtle)] pt-2.5 space-y-1 text-[11px] text-[var(--text-muted)]">
                                <p>
                                    {t('issues.created')}: {new Date(issue.created_at).toLocaleString()}
                                </p>
                                <p>
                                    {t('issues.updated')}: {new Date(issue.updated_at).toLocaleString()}
                                </p>
                                {issue.resolved_at && (
                                    <p>
                                        {t('issues.resolved')}: {new Date(issue.resolved_at).toLocaleString()}
                                    </p>
                                )}
                            </div>
                        </CardContent>
                    </Card>
                </div>
            </div>

            <WorklogModal issueId={issue.id} open={worklogOpen} onOpenChange={setWorklogOpen} />

            <TransitionScreenModal
                open={transitionModalOpen}
                onOpenChange={setTransitionModalOpen}
                issueKey={issue.key}
                transition={pendingTransition}
                metadata={metadata}
                submitting={transitioning}
                error={transitionErr}
                onSubmit={(payload) => void executeTransition(payload)}
            />

            <Dialog open={moveOpen} onOpenChange={setMoveOpen}>
                <DialogContent className="max-w-sm" data-testid="move-issue-modal">
                    <DialogHeader>
                        <DialogTitle>{t('issues.moveIssue')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitMove} className="space-y-4">
                        <div className="space-y-1">
                            <Label>{t('issues.moveToProject')}</Label>
                            <Select value={moveTargetProjectId} onValueChange={setMoveTargetProjectId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {otherProjects.map((p) => (
                                        <SelectItem key={p.id} value={String(p.id)}>
                                            {p.name} ({p.key})
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setMoveOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" data-testid="move-issue-submit">
                                {t('issues.moveIssue')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <CommandWindowModal
                issueId={issue.id}
                issueKey={issue.key}
                open={commandWindowOpen}
                onOpenChange={setCommandWindowOpen}
            />

            <AlertDialog open={deleteConfirmOpen} onOpenChange={setDeleteConfirmOpen}>
                <AlertDialogContent data-testid="delete-issue-dialog">
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('issues.deleteIssue')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('issues.confirmDelete')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmDeleteIssue} data-testid="confirm-delete-issue-btn">
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}
