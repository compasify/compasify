import {
    closestCenter,
    DndContext,
    type DragEndEvent,
    KeyboardSensor,
    PointerSensor,
    useSensor,
    useSensors,
} from '@dnd-kit/core';
import {
    arrayMove,
    SortableContext,
    sortableKeyboardCoordinates,
    useSortable,
    verticalListSortingStrategy,
} from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { Link, router, usePage } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import {
    Archive,
    ArchiveRestore,
    ArrowRightLeft,
    Brush,
    Check,
    ChevronDown,
    ChevronRight,
    Clock,
    Copy,
    CopyPlus,
    Download,
    Ellipsis,
    ExternalLink,
    Eye,
    EyeOff,
    FileSpreadsheet,
    Flag,
    FlagOff,
    GitBranch,
    Globe,
    GripVertical,
    HelpCircle,
    Layers,
    Link2,
    ListChecks,
    Lock,
    Paperclip,
    PauseCircle,
    Plus,
    Printer,
    Settings2,
    Terminal,
    ThumbsUp,
    Trash2,
    X,
} from 'lucide-react';
import { type ReactNode, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { TransitionScreenModal, type TransitionSubmitPayload } from '@/components/boards/TransitionScreenModal';
import { TipTapEditor, TipTapRenderer } from '@/components/editor/TipTapEditor';
import { DocPageIcon, DocsIcon } from '@/components/icons/DocsIcons';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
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
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders, extractApiError } from '@/lib/http';
import {
    buildSidebarCardsStorageKey,
    loadSidebarCardOrder,
    saveSidebarCardOrder,
    type SidebarCardId,
} from '@/lib/issueLayout';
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
    IssueWebLinkDto,
    WorklogDto,
} from '@/types/issue';
import { IssueDocDraft } from './IssueDocDraft';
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
import { ChildIssuesColumnPicker, ChildIssuesTable, useChildTableColumns } from './ChildIssuesTable';
import { ConcurrencyBanner } from './ConcurrencyBanner';
import { ConfluencePagesPanel } from './ConfluencePagesPanel';
import { DevPanel } from './DevPanel';
import { IssueAutomationPanel } from './IssueAutomationPanel';
import { IssueChecklistPanel } from './IssueChecklistPanel';
import { IssueDetailsSidebarFields } from './IssueDetailsSidebarFields';
import { IssueLinksPanel } from './IssueLinksPanel';
import { PresenceBar } from './PresenceBar';
import {
    AddStatusModal,
    EditStatusModal,
    StatusCategoryIcon,
    statusBarToneClass,
    statusButtonToneClass,
    statusLozengeToneClass,
    ViewWorkflowModal,
} from './StatusWorkflowModals';
import { WatchersVotersBar } from './WatchersVotersBar';
import { WorklogModal } from './WorklogModal';
import { IssueDesigns } from './IssueDesigns';
import type { DesignSummary } from '@/types/design';

const NO_DESIGNS: DesignSummary[] = [];

function FieldHint({ text }: { text: string }) {
    return (
        <Tooltip>
            <TooltipTrigger asChild>
                <button
                    type="button"
                    aria-label={text}
                    onClick={(e) => e.stopPropagation()}
                    className="inline-flex cursor-help items-center text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)] print:hidden"
                >
                    <HelpCircle className="h-3 w-3" />
                </button>
            </TooltipTrigger>
            <TooltipContent className="max-w-xs leading-snug">{text}</TooltipContent>
        </Tooltip>
    );
}

function SortableSidebarCard({
    id,
    dragLabel,
    children,
}: {
    id: SidebarCardId;
    dragLabel: string;
    children: (dragHandle: ReactNode) => ReactNode;
}) {
    const { attributes, listeners, setNodeRef, setActivatorNodeRef, transform, transition, isDragging } = useSortable({
        id,
    });
    const style = {
        transform: CSS.Transform.toString(transform),
        transition,
    };

    const dragHandle = (
        <Tooltip>
            <TooltipTrigger asChild>
                <button
                    ref={setActivatorNodeRef}
                    type="button"
                    data-testid={`sidebar-card-drag-${id}`}
                    aria-label={dragLabel}
                    onClick={(e) => e.stopPropagation()}
                    className="inline-flex size-5 shrink-0 cursor-grab items-center justify-center rounded text-[var(--text-muted)] opacity-0 transition-opacity hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)] group-hover/scard:opacity-100 group-focus-within/scard:opacity-100 active:cursor-grabbing print:hidden"
                    {...attributes}
                    {...listeners}
                >
                    <GripVertical className="size-3.5" />
                </button>
            </TooltipTrigger>
            <TooltipContent>{dragLabel}</TooltipContent>
        </Tooltip>
    );

    return (
        <div
            ref={setNodeRef}
            style={style}
            className={`group/scard ${isDragging ? 'relative z-20 opacity-95 shadow-lg' : ''}`}
        >
            {children(dragHandle)}
        </div>
    );
}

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

function formatRelativeTime(iso: string, locale: string): string {
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return iso;
    const diffSeconds = Math.round((date.getTime() - Date.now()) / 1000);
    const abs = Math.abs(diffSeconds);
    const rtf = new Intl.RelativeTimeFormat(locale === 'vi' ? 'vi' : 'en', { numeric: 'auto' });
    if (abs < 60) return rtf.format(diffSeconds, 'second');
    const diffMinutes = Math.round(diffSeconds / 60);
    if (Math.abs(diffMinutes) < 60) return rtf.format(diffMinutes, 'minute');
    const diffHours = Math.round(diffSeconds / 3600);
    if (Math.abs(diffHours) < 24) return rtf.format(diffHours, 'hour');
    const diffDays = Math.round(diffSeconds / 86400);
    if (Math.abs(diffDays) < 7) return rtf.format(diffDays, 'day');
    const diffWeeks = Math.round(diffDays / 7);
    if (Math.abs(diffWeeks) < 5) return rtf.format(diffWeeks, 'week');
    const diffMonths = Math.round(diffDays / 30);
    if (Math.abs(diffMonths) < 12) return rtf.format(diffMonths, 'month');
    const diffYears = Math.round(diffDays / 365);
    return rtf.format(diffYears, 'year');
}

function hasNonEmptyRichContent(node: unknown): boolean {
    if (!node || typeof node !== 'object') return false;
    const rec = node as { type?: unknown; text?: unknown; content?: unknown[] };
    if (typeof rec.text === 'string' && rec.text.trim().length > 0) return true;
    if (
        typeof rec.type === 'string' &&
        !['doc', 'paragraph', 'hardBreak', 'text'].includes(rec.type) &&
        (rec.type !== 'heading' || (Array.isArray(rec.content) && rec.content.length > 0))
    ) {
        return true;
    }
    return Array.isArray(rec.content) && rec.content.some(hasNonEmptyRichContent);
}

function isEditableEventTarget(target: EventTarget | null): boolean {
    if (typeof HTMLElement === 'undefined' || !(target instanceof HTMLElement)) return false;
    if (target.isContentEditable) return true;
    const tag = target.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;
    return Boolean(target.closest('[contenteditable="true"], [role="textbox"], .ProseMirror'));
}

export interface IssueDetailData {
    issue: IssueDetailDto;
    subtasks: IssueSummaryDto[];
    epicChildren: IssueSummaryDto[];
    comments: CommentDto[];
    activities: ActivityDto[];
    attachments: AttachmentDto[];
    links: IssueLinkDto[];
    webLinks?: IssueWebLinkDto[];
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
    designs?: DesignSummary[];
    checklistItems?: ChecklistItemDto[];
    aiEnabled?: boolean;
    maxUploadBytes?: number;
}

const INITIAL_VISIBLE_CHILDREN = 5;

export type IssueDetailLayout = 'page' | 'modal' | 'sidebar';
export type IssueDetailAction = 'comment' | 'worklog' | 'attachment' | 'link' | 'web-link' | 'move';

export interface IssueDetailViewProps extends IssueDetailData {
    layout?: IssueDetailLayout;
    initialAction?: IssueDetailAction | null;
    headerControls?: ReactNode;
    onMutated?: (pageRefreshed?: boolean) => void;
    onClose?: () => void;
    onSelectIssue?: (target: { id: number; fullUrl: string }) => void;
    refreshFailed?: boolean;
}

export function IssueDetailView({
    issue,
    subtasks,
    epicChildren,
    comments,
    activities,
    attachments,
    links,
    webLinks = [],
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
    designs: givenDesigns = NO_DESIGNS,
    checklistItems,
    aiEnabled = false,
    maxUploadBytes,
    layout = 'page',
    initialAction = null,
    headerControls,
    onMutated,
    onClose,
    onSelectIssue,
    refreshFailed,
}: IssueDetailViewProps) {
    const isOverlay = layout !== 'page';
    const { t, locale } = useTranslation();
    const pageProps = usePage<SharedPageProps>().props;
    const resolvedPluginSlots = pluginSlots ?? (pageProps.pluginSlots as UiSlotPayload[] | undefined) ?? [];

    const [copied, setCopied] = useState(false);
    const [commandWindowOpen, setCommandWindowOpen] = useState(false);
    const [editingSummary, setEditingSummary] = useState(false);
    const [summaryDraft, setSummaryDraft] = useState(issue.summary);

    const [editingDescription, setEditingDescription] = useState(false);
    const [descriptionExpanded, setDescriptionExpanded] = useState(true);
    const [descriptionDraft, setDescriptionDraft] = useState<Record<string, unknown> | null>(issue.description_json);
    const [expectedVersion, setExpectedVersion] = useState(issue.description_version);
    const [savingDesc, setSavingDesc] = useState(false);
    const [conflict, setConflict] = useState<DescriptionConflictPayload | null>(null);

    const [addingSubtask, setAddingSubtask] = useState(false);
    const [subtaskSummary, setSubtaskSummary] = useState('');
    const [childTypeId, setChildTypeId] = useState<string>(() => {
        const firstStandard = metadata.issueTypes.find((it) => !it.is_subtask && it.hierarchy_level === 1);
        return firstStandard ? String(firstStandard.id) : '';
    });
    const [updatingChildId, setUpdatingChildId] = useState<number | null>(null);
    const childTableColumns = useChildTableColumns();
    const [showAllChildren, setShowAllChildren] = useState(false);
    const [hideDoneChildren, setHideDoneChildren] = useState(false);
    const [childrenExpanded, setChildrenExpanded] = useState(true);
    const [detailsExpanded, setDetailsExpanded] = useState(true);
    const [advancedSchedulingExpanded, setAdvancedSchedulingExpanded] = useState(false);
    const [linkedDocsExpanded, setLinkedDocsExpanded] = useState(() => linkedDocs.length > 0);
    const [timeTrackingExpanded, setTimeTrackingExpanded] = useState(true);
    const [focusFieldRequest, setFocusFieldRequest] = useState<{ key: string; nonce: number } | null>(null);
    const [checklistAddNonce, setChecklistAddNonce] = useState(0);
    const [designAddRequest, setDesignAddRequest] = useState(0);
    const [designs, setDesigns] = useState(givenDesigns);
    useEffect(() => setDesigns(givenDesigns), [givenDesigns]);
    const [commentFocusNonce, setCommentFocusNonce] = useState(0);
    const [revealedSections, setRevealedSections] = useState(() => ({
        checklist: false,
        attachments: initialAction === 'attachment',
        links: initialAction === 'link' || initialAction === 'web-link',
    }));
    const [attachmentAddRequest, setAttachmentAddRequest] = useState<{ mode: 'file' | 'link' | null; nonce: number }>(
        () => ({
            mode: initialAction === 'attachment' ? 'file' : null,
            nonce: initialAction === 'attachment' ? 1 : 0,
        }),
    );
    const [linkAddRequest, setLinkAddRequest] = useState<{ mode: 'issue' | 'web' | null; nonce: number }>(() => ({
        mode: initialAction === 'link' ? 'issue' : initialAction === 'web-link' ? 'web' : null,
        nonce: initialAction === 'link' || initialAction === 'web-link' ? 1 : 0,
    }));
    const skipQuickAddFocusRef = useRef(false);

    const [worklogOpen, setWorklogOpen] = useState(initialAction === 'worklog' && permissions.canWork);
    const [moveOpen, setMoveOpen] = useState(
        initialAction === 'move' && permissions.canEdit && metadata.projects.some((p) => p.id !== issue.project_id),
    );
    const [deleteConfirmOpen, setDeleteConfirmOpen] = useState(false);
    const [cloneOpen, setCloneOpen] = useState(false);
    const [cloneSummary, setCloneSummary] = useState('');
    const [cloneLinkToSource, setCloneLinkToSource] = useState(true);
    const [cloneIncludeSubtasks, setCloneIncludeSubtasks] = useState(false);
    const [cloneIncludeLinks, setCloneIncludeLinks] = useState(false);
    const [cloneSubmitting, setCloneSubmitting] = useState(false);
    const [cloneError, setCloneError] = useState('');
    const [moveTargetProjectId, setMoveTargetProjectId] = useState(
        String(metadata.projects.find((p) => p.id !== issue.project_id)?.id ?? issue.project_id),
    );
    const [pendingTransition, setPendingTransition] = useState<AvailableTransitionDto | null>(null);
    const [transitionModalOpen, setTransitionModalOpen] = useState(false);
    const [transitionErr, setTransitionErr] = useState<string | null>(null);
    const [transitioning, setTransitioning] = useState(false);
    const [addStatusOpen, setAddStatusOpen] = useState(false);
    const [editStatusOpen, setEditStatusOpen] = useState(false);
    const [viewWorkflowOpen, setViewWorkflowOpen] = useState(false);

    const editingDescRef = useRef(editingDescription);
    editingDescRef.current = editingDescription;

    useEffect(() => {
        setShowAllChildren(false);
        setHideDoneChildren(false);
        setChildrenExpanded(true);
        setDescriptionExpanded(true);
        setAdvancedSchedulingExpanded(false);
        setLinkedDocsExpanded(linkedDocs.length > 0);
        setTimeTrackingExpanded(true);
        setAddingSubtask(false);
        setSubtaskSummary('');
        setRevealedSections({
            checklist: false,
            attachments: initialAction === 'attachment',
            links: initialAction === 'link' || initialAction === 'web-link',
        });
    }, [issue.id, initialAction, linkedDocs.length]);

    useEffect(() => {
        setSummaryDraft(issue.summary);
    }, [issue.summary]);

    useEffect(() => {
        if (!initialAction || typeof document === 'undefined') return;
        const targetId =
            initialAction === 'attachment'
                ? 'issue-attachments-section'
                : initialAction === 'link' || initialAction === 'web-link'
                  ? 'issue-links-section'
                  : initialAction === 'comment'
                    ? 'issue-activity-section'
                    : null;
        if (!targetId) return;
        const frame = requestAnimationFrame(() => {
            document.getElementById(targetId)?.scrollIntoView({ behavior: 'smooth', block: 'center' });
        });
        return () => cancelAnimationFrame(frame);
    }, [initialAction, issue.id]);

    useEffect(() => {
        if (!editingDescription) {
            setDescriptionDraft(issue.description_json);
            setExpectedVersion(issue.description_version);
        }
    }, [issue.description_json, issue.description_version, editingDescription]);

    useEcho<{ updated_fields?: string[] }>(`issues.${issue.id}`, ['IssueUpdated', 'IssueCommented'], () => {
        if (onMutated) {
            onMutated(true);
            return;
        }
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
        router.patch(`/issues/${issue.id}`, payload as never, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: onMutated ? () => onMutated(true) : undefined,
        });
    };

    const handleRelatedIssueClick = (event: React.MouseEvent<Element>, target: { id: number; key: string }) => {
        if (!onSelectIssue || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) {
            return;
        }
        event.preventDefault();
        onSelectIssue({ id: target.id, fullUrl: `/browse/${target.key}` });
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
                if (onMutated) onMutated(false);
                else router.reload({ only: ['issue', 'activities'] });
                return;
            }
            const reason = extractApiError(await res.json().catch(() => null), t('issues.descriptionSaveFailed'));
            toast.error(res.status === 422 ? reason : t('issues.descriptionSaveFailed'));
        } catch {
            toast.error(t('issues.descriptionSaveFailed'));
        } finally {
            setSavingDesc(false);
        }
    };

    const reloadLatestDescription = () => {
        if (!conflict) return;
        setDescriptionDraft(conflict.current_description_json);
        setExpectedVersion(conflict.current_description_version);
        setConflict(null);
        if (onMutated) onMutated(false);
        else router.reload({ only: ['issue', 'activities'] });
    };

    const createSubtask = (e: React.FormEvent) => {
        e.preventDefault();
        const trimmed = subtaskSummary.trim();
        if (!trimmed) return;
        const targetType = isEpic
            ? (epicChildTypes.find((it) => String(it.id) === childTypeId) ?? epicChildTypes[0])
            : subtaskType;
        if (!targetType) return;
        router.post(
            `/projects/${issue.project_id}/issues`,
            {
                issue_type_id: targetType.id,
                summary: trimmed,
                ...(isEpic ? { epic_id: issue.id } : { parent_id: issue.id }),
                ...(isOverlay ? { redirect_back: true } : {}),
            } as never,
            {
                preserveState: true,
                preserveScroll: true,
                onSuccess: () => {
                    setSubtaskSummary('');
                    setAddingSubtask(false);
                    setChildrenExpanded(true);
                    setShowAllChildren(true);
                    onMutated?.(true);
                },
            },
        );
    };

    const handleChildPatch = async (child: IssueSummaryDto, payload: Record<string, unknown>) => {
        if (updatingChildId !== null) return;
        setUpdatingChildId(child.id);
        try {
            const res = await fetch(`/issues/${child.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify(payload),
            });
            if (!res.ok) {
                const body = (await res.json().catch(() => ({}))) as {
                    message?: string;
                    error?: string;
                    errors?: Record<string, string[] | string>;
                };
                const firstErr = body.errors ? Object.values(body.errors)[0] : undefined;
                const message =
                    (Array.isArray(firstErr) ? firstErr[0] : firstErr) ||
                    body.message ||
                    body.error ||
                    t('agile.board.requestFailed');
                toast.error(message);
                return;
            }
            if (onMutated) onMutated(true);
            else router.reload({ only: ['subtasks', 'epicChildren', 'activities'] });
        } catch {
            toast.error(t('agile.board.requestFailed'));
        } finally {
            setUpdatingChildId(null);
        }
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
                if (onMutated) onMutated(false);
                else router.reload();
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

    const submitMove = async (e: React.FormEvent) => {
        e.preventDefault();
        if (isOverlay) {
            try {
                const res = await fetch(`/issues/${issue.id}/move`, {
                    method: 'POST',
                    headers: buildJsonHeaders(),
                    body: JSON.stringify({ target_project_id: Number(moveTargetProjectId) }),
                });
                if (res.ok) {
                    const moved = (await res.json().catch(() => null)) as { key?: string } | null;
                    setMoveOpen(false);
                    if (moved?.key) {
                        toast.success(`${t('issues.moveIssue')}: ${moved.key}`);
                    }
                    onClose?.();
                    onMutated?.(false);
                } else {
                    toast.error(t('agile.board.requestFailed'));
                }
            } catch {
                toast.error(t('agile.board.requestFailed'));
            }
            return;
        }
        router.post(
            `/issues/${issue.id}/move`,
            { target_project_id: Number(moveTargetProjectId) },
            { onSuccess: () => setMoveOpen(false) },
        );
    };

    const confirmDeleteIssue = () => {
        router.delete(isOverlay ? `/issues/${issue.id}?redirect_back=1` : `/issues/${issue.id}`, {
            preserveScroll: true,
            onSuccess: () => {
                setDeleteConfirmOpen(false);
                if (isOverlay) onClose?.();
            },
            onFinish: () => setDeleteConfirmOpen(false),
        });
    };

    const archiveIssue = () => {
        router.post(
            `/issues/${issue.id}/archive`,
            {},
            {
                preserveState: true,
                preserveScroll: true,
                onSuccess: () => {
                    toast.success(t('issues.archivedSuccess', { key: issue.key }));
                    onMutated?.(true);
                },
            },
        );
    };

    const restoreIssue = () => {
        router.delete(`/issues/${issue.id}/archive`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: () => {
                toast.success(t('issues.restoredSuccess', { key: issue.key }));
                onMutated?.(true);
            },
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

    const notifyInertiaMutated = onMutated ? () => onMutated(true) : undefined;
    const containerClass = isOverlay ? 'flex h-full min-h-0 flex-col print:block print:h-auto' : 'space-y-5';
    const headerClass =
        layout === 'modal'
            ? 'flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-[var(--border-default)] bg-[var(--bg-surface)]/50 py-3 pr-14 pl-6 print:border-b print:bg-transparent print:px-0'
            : layout === 'sidebar'
              ? 'flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[var(--border-default)] bg-[var(--bg-surface)]/50 py-3 pr-14 pl-5 print:border-b print:bg-transparent print:px-0'
              : 'flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-default)] pb-3';
    const bodyGridClass =
        layout === 'modal'
            ? 'min-h-0 flex-1 overflow-y-auto lg:grid lg:grid-cols-[minmax(0,1.65fr)_minmax(330px,1fr)] lg:overflow-hidden print:block print:overflow-visible'
            : layout === 'sidebar'
              ? 'min-h-0 flex-1 overflow-y-auto px-5 py-5 space-y-6 print:overflow-visible print:px-0'
              : 'grid gap-6 lg:grid-cols-3 print:block print:space-y-6';
    const mainColumnClass =
        layout === 'modal'
            ? 'lg:flex lg:h-full lg:min-h-0 lg:flex-col lg:overflow-hidden lg:border-r lg:border-[var(--border-default)] print:block print:h-auto print:overflow-visible print:border-r-0'
            : layout === 'sidebar'
              ? 'space-y-6'
              : 'space-y-6 lg:col-span-2';
    const summaryBarClass =
        layout === 'modal'
            ? 'sticky top-0 z-10 shrink-0 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)]/95 px-6 py-3 backdrop-blur-xs print:static print:border-b-0 print:bg-transparent print:px-0'
            : undefined;
    const mainBodyClass =
        layout === 'modal'
            ? 'space-y-6 px-6 py-5 lg:min-h-0 lg:flex-1 lg:overflow-y-auto print:overflow-visible print:px-0'
            : 'space-y-6';
    const detailsColumnClass =
        layout === 'modal'
            ? 'border-t border-[var(--border-default)] bg-[var(--bg-surface)]/30 lg:flex lg:h-full lg:min-h-0 lg:flex-col lg:overflow-hidden lg:border-t-0 print:block print:h-auto print:overflow-visible print:border-t print:bg-transparent'
            : 'space-y-4';
    const detailsBodyClass =
        layout === 'modal'
            ? 'space-y-4 px-5 pt-4 pb-5 lg:min-h-0 lg:flex-1 lg:overflow-y-auto print:overflow-visible print:px-0'
            : 'space-y-4';
    const currentUserId = pageProps.auth?.user?.id ?? null;
    const canAccessAdmin = Boolean(pageProps.canAccessAdmin);
    const sidebarCardsStorageKey = useMemo(
        () => buildSidebarCardsStorageKey(currentUserId, issue.project_id),
        [currentUserId, issue.project_id],
    );
    const [sidebarCardOrder, setSidebarCardOrder] = useState<SidebarCardId[]>(() =>
        loadSidebarCardOrder(sidebarCardsStorageKey),
    );
    useEffect(() => {
        setSidebarCardOrder(loadSidebarCardOrder(sidebarCardsStorageKey));
    }, [sidebarCardsStorageKey]);
    const sidebarCardSensors = useSensors(
        useSensor(PointerSensor, { activationConstraint: { distance: 5 } }),
        useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
    );
    const handleSidebarCardDragEnd = (event: DragEndEvent) => {
        const { active, over } = event;
        if (!over || active.id === over.id) return;
        setSidebarCardOrder((prev) => {
            const oldIndex = prev.indexOf(active.id as SidebarCardId);
            const newIndex = prev.indexOf(over.id as SidebarCardId);
            if (oldIndex < 0 || newIndex < 0) return prev;
            const next = arrayMove(prev, oldIndex, newIndex);
            saveSidebarCardOrder(sidebarCardsStorageKey, next);
            return next;
        });
    };
    const canAssignToMe = Boolean(
        permissions.canAssign &&
        currentUserId &&
        issue.assignee_id !== currentUserId &&
        metadata.users.some((u) => u.id === currentUserId),
    );
    const subtaskType = metadata.issueTypes.find((it) => it.is_subtask || it.hierarchy_level === 0);
    const epicChildTypes = metadata.issueTypes.filter((it) => !it.is_subtask && it.hierarchy_level === 1);
    const switchableIssueTypes = isSubtask
        ? metadata.issueTypes.filter((it) => it.is_subtask || it.hierarchy_level === 0)
        : isEpic
          ? metadata.issueTypes.filter((it) => it.hierarchy_level >= 2)
          : epicChildTypes;
    const childItems = isEpic ? epicChildren : subtasks;
    const doneChildrenCount = childItems.filter((c) => c.status.category === 'done').length;
    const inProgressChildrenCount = childItems.filter((c) => c.status.category === 'in_progress').length;
    const doneChildrenPct = childItems.length > 0 ? Math.round((doneChildrenCount / childItems.length) * 100) : 0;
    const inProgressChildrenPct =
        childItems.length > 0 ? Math.round((inProgressChildrenCount / childItems.length) * 100) : 0;
    const canAddSubtask =
        !isSubtask && permissions.canEdit && (isEpic ? epicChildTypes.length > 0 : Boolean(subtaskType));
    const canQuickAdd = permissions.canEdit || permissions.canLink || permissions.canWork;
    const hasDescription = Boolean(issue.description_text?.trim()) || hasNonEmptyRichContent(issue.description_json);
    const showChecklistSection =
        checklistItems === undefined || checklistItems.length > 0 || revealedSections.checklist;
    const showAttachmentsSection = attachments.length > 0 || revealedSections.attachments;
    const showLinksSection = links.length > 0 || webLinks.length > 0 || revealedSections.links;
    const showSubtasksSection = !isSubtask && (childItems.length > 0 || addingSubtask);
    const revealSection = (key: 'checklist' | 'attachments' | 'links') =>
        setRevealedSections((prev) => (prev[key] ? prev : { ...prev, [key]: true }));

    const scrollToSection = (sectionId: string, focusSelector?: string) => {
        if (typeof document === 'undefined') return;
        requestAnimationFrame(() => {
            const section = document.getElementById(sectionId);
            section?.scrollIntoView({ behavior: 'smooth', block: 'center' });
            if (focusSelector) {
                section?.querySelector<HTMLElement>(focusSelector)?.focus();
            }
        });
    };

    const toggleWatch = () => {
        if (isWatching) {
            router.delete(`/issues/${issue.id}/watchers`, {
                preserveState: true,
                preserveScroll: true,
                onSuccess: notifyInertiaMutated,
            });
        } else {
            router.post(
                `/issues/${issue.id}/watchers`,
                {},
                { preserveState: true, preserveScroll: true, onSuccess: notifyInertiaMutated },
            );
        }
    };

    const toggleVote = () => {
        if (hasVoted) {
            router.delete(`/issues/${issue.id}/votes`, {
                preserveState: true,
                preserveScroll: true,
                onSuccess: notifyInertiaMutated,
            });
        } else {
            router.post(
                `/issues/${issue.id}/votes`,
                {},
                { preserveState: true, preserveScroll: true, onSuccess: notifyInertiaMutated },
            );
        }
    };

    const toggleFlag = async () => {
        try {
            const res = await fetch(`/issues/${issue.id}/flag`, {
                method: issue.is_flagged ? 'DELETE' : 'POST',
                headers: buildJsonHeaders(),
            });
            if (!res.ok) {
                toast.error(t('agile.board.requestFailed'));
                return;
            }
            toast.success(t(issue.is_flagged ? 'agile.board.removeFlag' : 'agile.board.addFlag'));
            if (onMutated) onMutated(false);
            else router.reload();
        } catch {
            toast.error(t('agile.board.requestFailed'));
        }
    };

    const copyIssueLink = async () => {
        if (typeof window === 'undefined') return;
        const url = `${window.location.origin}/browse/${issue.key}`;
        try {
            await navigator.clipboard.writeText(url);
            toast.success(t('docs.share.linkCopied'));
        } catch {
            toast.error(t('projectUi.copyFailed'));
        }
    };

    const openCloneDialog = () => {
        setCloneSummary(`CLONE - ${issue.summary}`.slice(0, 500));
        setCloneLinkToSource(true);
        setCloneIncludeSubtasks(false);
        setCloneIncludeLinks(false);
        setCloneError('');
        setCloneOpen(true);
    };

    const submitClone = async (e: React.FormEvent) => {
        e.preventDefault();
        if (cloneSubmitting) return;
        const trimmed = cloneSummary.trim();
        if (!trimmed) {
            setCloneError(t('issues.cloneFailed'));
            return;
        }
        setCloneSubmitting(true);
        setCloneError('');
        try {
            const res = await fetch(`/issues/${issue.id}/clone`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    summary: trimmed,
                    link_to_source: cloneLinkToSource,
                    include_subtasks: cloneIncludeSubtasks,
                    include_links: cloneIncludeLinks,
                }),
            });
            const body = (await res.json().catch(() => ({}))) as {
                id?: number;
                key?: string;
                url?: string;
                message?: string;
                error?: string;
            };
            if (!res.ok || !body.key) {
                setCloneError(body.message || body.error || t('issues.cloneFailed'));
                return;
            }
            toast.success(t('issues.clonedToast', { key: body.key }));
            setCloneOpen(false);
            onMutated?.(false);
            const nextUrl = body.url || `/browse/${body.key}`;
            if (isOverlay && body.id && onSelectIssue) {
                onSelectIssue({ id: body.id, fullUrl: nextUrl });
            } else if (!isOverlay) {
                router.visit(nextUrl);
            }
        } catch {
            setCloneError(t('issues.cloneFailed'));
        } finally {
            setCloneSubmitting(false);
        }
    };

    const canClone = permissions.canCreate ?? permissions.canEdit;
    const canAddRestriction =
        permissions.canEdit && Boolean(metadata.securityLevels && metadata.securityLevels.length > 0);
    const canAddParent = permissions.canEdit && !isEpic && !isSubtask && metadata.epics.length > 0;
    const canMove = permissions.canEdit && otherProjects.length > 0;
    const hasLifecycleActions = canAddParent || canClone || canMove || permissions.canEdit || permissions.canDelete;
    const exportHref = (format: 'excel_csv' | 'csv' | 'json') =>
        `/issues/export?${new URLSearchParams({ jql: `key = "${issue.key}"`, format }).toString()}`;

    const shortcutHandlersRef = useRef<{ handle: (key: string) => boolean }>({
        handle: () => false,
    });
    shortcutHandlersRef.current = {
        handle: (key: string) => {
            if (
                worklogOpen ||
                moveOpen ||
                deleteConfirmOpen ||
                cloneOpen ||
                transitionModalOpen ||
                addStatusOpen ||
                editStatusOpen ||
                viewWorkflowOpen
            ) {
                return false;
            }
            if (key === 'w') {
                toggleWatch();
                return true;
            }
            if (key === 'q' && permissions.canWork) {
                setWorklogOpen(true);
                return true;
            }
            if (key === 'i' && canAssignToMe && currentUserId) {
                patchIssue({ assignee_id: currentUserId });
                return true;
            }
            if (key === 'e' && permissions.canEdit && !editingSummary) {
                setEditingSummary(true);
                return true;
            }
            if (key === 'm' && permissions.canComment) {
                setCommentFocusNonce((n) => n + 1);
                return true;
            }
            if (key === 'a' && permissions.canAssign) {
                setDetailsExpanded(true);
                setFocusFieldRequest((prev) => ({ key: 'assignee', nonce: (prev?.nonce ?? 0) + 1 }));
                return true;
            }
            if (key === 'p' && permissions.canEdit) {
                setDetailsExpanded(true);
                setFocusFieldRequest((prev) => ({ key: 'priority', nonce: (prev?.nonce ?? 0) + 1 }));
                return true;
            }
            if (key === 'f' && permissions.canEdit) {
                setDetailsExpanded(true);
                setFocusFieldRequest((prev) => ({ key: 'due_date', nonce: (prev?.nonce ?? 0) + 1 }));
                return true;
            }
            if (key === 'l' && permissions.canEdit) {
                setDetailsExpanded(true);
                setFocusFieldRequest((prev) => ({ key: 'labels', nonce: (prev?.nonce ?? 0) + 1 }));
                return true;
            }
            return false;
        },
    };

    useEffect(() => {
        if (typeof window === 'undefined') return;
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey || event.repeat) return;
            if (isEditableEventTarget(event.target)) return;
            if (document.querySelector('[data-radix-popper-content-wrapper]')) return;
            if (shortcutHandlersRef.current.handle(event.key.toLowerCase())) {
                event.preventDefault();
            }
        };
        window.addEventListener('keydown', onKeyDown);
        return () => window.removeEventListener('keydown', onKeyDown);
    }, []);

    const statusBarTone = statusBarToneClass(issue.status.category);
    const statusBtnTone = statusButtonToneClass(issue.status.category);

    const statusActionBar = (
        <div
            className={
                layout === 'modal'
                    ? `sticky top-0 z-10 shrink-0 space-y-1.5 border-b px-5 py-3 backdrop-blur-xs transition-colors print:static print:bg-transparent print:px-0 ${statusBarTone}`
                    : `space-y-1.5 rounded-lg border px-3 py-2 transition-colors print:border-0 print:bg-transparent print:px-0 ${statusBarTone}`
            }
            data-testid="issue-status-bar"
            data-status-category={issue.status.category}
        >
            <div className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2">
                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <button
                                type="button"
                                data-testid="issue-status-select"
                                data-status-category={issue.status.category}
                                aria-label={t('issues.statusActions.changeStatus', { status: issue.status.name })}
                                className={`inline-flex h-8 w-auto min-w-[104px] max-w-full cursor-pointer items-center justify-between gap-1.5 rounded-md border px-2.5 text-xs font-semibold transition-colors ${statusBtnTone}`}
                            >
                                <span className="inline-flex min-w-0 items-center gap-1.5">
                                    <StatusCategoryIcon category={issue.status.category} className="size-3.5" />
                                    <span className="truncate">{issue.status.name}</span>
                                </span>
                                <ChevronDown className="size-3.5 shrink-0 opacity-75" />
                            </button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="start" className="w-60 text-xs" data-testid="issue-status-menu">
                            {permissions.canTransition &&
                                (availableTransitions.length > 0
                                    ? availableTransitions.map((tr) => {
                                          const showTransitionName =
                                              tr.name.trim().toLowerCase() !== tr.to_status.name.trim().toLowerCase();
                                          return (
                                              <DropdownMenuItem
                                                  key={tr.id}
                                                  disabled={!tr.allowed}
                                                  onSelect={() => handleTransitionSelect(String(tr.id))}
                                                  className="flex flex-col items-start gap-0.5 py-1.5"
                                              >
                                                  <span className="inline-flex items-center gap-1.5">
                                                      <span
                                                          className={`inline-flex items-center gap-1.5 rounded border px-2 py-0.5 text-xs font-semibold ${statusLozengeToneClass(tr.to_status.category)}`}
                                                      >
                                                          <StatusCategoryIcon
                                                              category={tr.to_status.category}
                                                              className="size-3"
                                                          />
                                                          <span>{tr.to_status.name}</span>
                                                      </span>
                                                      {showTransitionName && (
                                                          <span className="text-[11px] text-[var(--text-muted)]">
                                                              {tr.name}
                                                          </span>
                                                      )}
                                                  </span>
                                                  {!tr.allowed && tr.denial_reason && (
                                                      <span className="text-[10px] text-[var(--text-muted)]">
                                                          {tr.denial_reason}
                                                      </span>
                                                  )}
                                              </DropdownMenuItem>
                                          );
                                      })
                                    : metadata.statuses
                                          .filter((st) => st.id !== issue.status_id)
                                          .map((st) => (
                                              <DropdownMenuItem
                                                  key={st.id}
                                                  onSelect={() => patchIssue({ status_id: st.id })}
                                                  className="py-1.5"
                                              >
                                                  <span
                                                      className={`inline-flex items-center gap-1.5 rounded border px-2 py-0.5 text-xs font-semibold ${statusLozengeToneClass(st.category)}`}
                                                  >
                                                      <StatusCategoryIcon category={st.category} className="size-3" />
                                                      <span>{st.name}</span>
                                                  </span>
                                              </DropdownMenuItem>
                                          )))}
                            {permissions.canTransition && <DropdownMenuSeparator />}
                            {canAccessAdmin && (
                                <>
                                    <DropdownMenuItem
                                        data-testid="status-menu-add-status"
                                        onSelect={() => {
                                            skipQuickAddFocusRef.current = true;
                                            setAddStatusOpen(true);
                                        }}
                                    >
                                        {t('issues.statusActions.addStatus')}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        data-testid="status-menu-edit-status"
                                        onSelect={() => {
                                            skipQuickAddFocusRef.current = true;
                                            setEditStatusOpen(true);
                                        }}
                                    >
                                        {t('issues.statusActions.editStatus')}
                                    </DropdownMenuItem>
                                </>
                            )}
                            <DropdownMenuItem
                                data-testid="status-menu-view-workflow"
                                onSelect={() => {
                                    skipQuickAddFocusRef.current = true;
                                    setViewWorkflowOpen(true);
                                }}
                            >
                                {t('issues.statusActions.viewWorkflow')}
                            </DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenu>
                    {issue.is_flagged && (
                        <span
                            title={t('issues.flaggedBadge')}
                            aria-label={t('issues.flaggedBadge')}
                            data-testid="issue-flagged-indicator"
                            className="inline-flex size-6 shrink-0 items-center justify-center rounded bg-amber-500/15 text-amber-600 dark:text-amber-400"
                        >
                            <Flag className="size-3.5 fill-current" />
                        </span>
                    )}
                </div>

                <div className="flex shrink-0 items-center gap-1.5 print:hidden">
                    <WatchersVotersBar
                        issueId={issue.id}
                        watchers={watchers}
                        voters={voters}
                        isWatching={isWatching}
                        hasVoted={hasVoted}
                        canManageWatchers={permissions.canManageWatchers}
                        orgUsers={metadata.users}
                        showVote={false}
                        onUpdated={notifyInertiaMutated}
                    />
                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <Button
                                type="button"
                                variant="outline"
                                size="icon"
                                aria-label={t('listCells.actions')}
                                title={t('listCells.actions')}
                                data-testid="issue-more-btn"
                                className="size-8 shrink-0 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                            >
                                <Ellipsis className="size-4" />
                            </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent
                            align="end"
                            className="w-56 text-xs"
                            data-testid="issue-more-menu"
                            onCloseAutoFocus={(event) => {
                                if (skipQuickAddFocusRef.current) {
                                    event.preventDefault();
                                    skipQuickAddFocusRef.current = false;
                                }
                            }}
                        >
                            <DropdownMenuItem onSelect={toggleWatch}>
                                {isWatching ? (
                                    <EyeOff className="size-3.5 text-[var(--text-muted)]" />
                                ) : (
                                    <Eye className="size-3.5 text-[var(--text-muted)]" />
                                )}
                                {t(isWatching ? 'issues.unwatch' : 'issues.watch')}
                                <span className="ml-auto font-mono text-[10px] text-[var(--text-muted)]">W</span>
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={toggleVote} data-testid="vote-btn">
                                <ThumbsUp className="size-3.5 text-[var(--text-muted)]" />
                                {t(hasVoted ? 'issues.unvote' : 'issues.vote')} ({voters.length})
                            </DropdownMenuItem>
                            {permissions.canEdit && (
                                <DropdownMenuItem onSelect={() => void toggleFlag()} data-testid="issue-flag-btn">
                                    {issue.is_flagged ? (
                                        <FlagOff className="size-3.5 text-[var(--text-muted)]" />
                                    ) : (
                                        <Flag className="size-3.5 text-[var(--text-muted)]" />
                                    )}
                                    {t(issue.is_flagged ? 'agile.board.removeFlag' : 'agile.board.addFlag')}
                                </DropdownMenuItem>
                            )}

                            {permissions.canWork && (
                                <>
                                    <DropdownMenuSeparator />
                                    <DropdownMenuItem
                                        onSelect={() => {
                                            skipQuickAddFocusRef.current = true;
                                            setWorklogOpen(true);
                                        }}
                                    >
                                        <Clock className="size-3.5 text-[var(--text-muted)]" />
                                        {t('issues.logWorkTitle')}
                                        <span className="ml-auto font-mono text-[10px] text-[var(--text-muted)]">
                                            Q
                                        </span>
                                    </DropdownMenuItem>
                                </>
                            )}

                            {canAddRestriction && (
                                <>
                                    <DropdownMenuSeparator />
                                    <DropdownMenuItem
                                        onSelect={() => {
                                            skipQuickAddFocusRef.current = true;
                                            setDetailsExpanded(true);
                                            setFocusFieldRequest((prev) => ({
                                                key: 'security_level',
                                                nonce: (prev?.nonce ?? 0) + 1,
                                            }));
                                        }}
                                    >
                                        <Lock className="size-3.5 text-[var(--text-muted)]" />
                                        {t('issues.addRestriction')}
                                    </DropdownMenuItem>
                                </>
                            )}

                            {hasLifecycleActions && <DropdownMenuSeparator />}
                            {canAddParent && (
                                <DropdownMenuItem
                                    onSelect={() => {
                                        skipQuickAddFocusRef.current = true;
                                        setDetailsExpanded(true);
                                        setFocusFieldRequest((prev) => ({
                                            key: 'epic',
                                            nonce: (prev?.nonce ?? 0) + 1,
                                        }));
                                    }}
                                >
                                    <Layers className="size-3.5 text-[var(--text-muted)]" />
                                    {t('issues.addParent')}
                                </DropdownMenuItem>
                            )}
                            {canClone && (
                                <DropdownMenuItem
                                    data-testid="clone-issue-btn"
                                    onSelect={() => {
                                        skipQuickAddFocusRef.current = true;
                                        openCloneDialog();
                                    }}
                                >
                                    <CopyPlus className="size-3.5 text-[var(--text-muted)]" />
                                    {t('issues.cloneIssue')}
                                </DropdownMenuItem>
                            )}
                            {canMove && (
                                <DropdownMenuItem
                                    data-testid="move-issue-btn"
                                    onSelect={() => {
                                        skipQuickAddFocusRef.current = true;
                                        setMoveOpen(true);
                                    }}
                                >
                                    <ArrowRightLeft className="size-3.5 text-[var(--text-muted)]" />
                                    {t('issues.moveIssue')}
                                </DropdownMenuItem>
                            )}
                            {permissions.canEdit &&
                                (issue.archived_at ? (
                                    <DropdownMenuItem onSelect={restoreIssue} data-testid="issue-restore-btn">
                                        <ArchiveRestore className="size-3.5 text-[var(--text-muted)]" />
                                        {t('issues.restore')}
                                    </DropdownMenuItem>
                                ) : (
                                    <DropdownMenuItem onSelect={archiveIssue} data-testid="issue-archive-btn">
                                        <Archive className="size-3.5 text-[var(--text-muted)]" />
                                        {t('issues.archive')}
                                    </DropdownMenuItem>
                                ))}
                            {permissions.canDelete && (
                                <DropdownMenuItem
                                    data-testid="delete-issue-btn"
                                    className="text-[var(--danger-fg)] focus:text-[var(--danger-fg)]"
                                    onSelect={() => {
                                        skipQuickAddFocusRef.current = true;
                                        setDeleteConfirmOpen(true);
                                    }}
                                >
                                    <Trash2 className="size-3.5" />
                                    {t('issues.deleteIssue')}
                                </DropdownMenuItem>
                            )}

                            {(permissions.canAdminister || canAccessAdmin) && (
                                <>
                                    <DropdownMenuSeparator />
                                    <DropdownMenuItem asChild>
                                        <Link
                                            href={`/projects/${issue.project_id}/settings?section=issues&work_type=${issue.issue_type_id}`}
                                            onClick={isOverlay ? onClose : undefined}
                                            data-testid="issue-configure-btn"
                                        >
                                            <Settings2 className="size-3.5 text-[var(--text-muted)]" />
                                            {t('issues.configure')}
                                        </Link>
                                    </DropdownMenuItem>
                                </>
                            )}

                            <DropdownMenuSeparator />
                            <DropdownMenuItem onSelect={() => void copyIssueLink()}>
                                <Link2 className="size-3.5 text-[var(--text-muted)]" />
                                {t('agile.board.copyLink')}
                            </DropdownMenuItem>
                            <DropdownMenuSub>
                                <DropdownMenuSubTrigger>
                                    <Download className="size-3.5 text-[var(--text-muted)]" />
                                    {t('issues.exportTo')}
                                </DropdownMenuSubTrigger>
                                <DropdownMenuSubContent className="w-44 text-xs">
                                    <DropdownMenuItem asChild>
                                        <a href={exportHref('excel_csv')} data-testid="issue-export-excel">
                                            <FileSpreadsheet className="size-3.5 text-[var(--text-muted)]" />
                                            {t('issues.exportExcel')}
                                        </a>
                                    </DropdownMenuItem>
                                    <DropdownMenuItem asChild>
                                        <a href={exportHref('csv')} data-testid="issue-export-csv">
                                            <Download className="size-3.5 text-[var(--text-muted)]" />
                                            {t('search.navigator.exportCsv')}
                                        </a>
                                    </DropdownMenuItem>
                                    <DropdownMenuItem asChild>
                                        <a href={exportHref('json')} data-testid="issue-export-json">
                                            <Download className="size-3.5 text-[var(--text-muted)]" />
                                            {t('search.navigator.exportJson')}
                                        </a>
                                    </DropdownMenuItem>
                                </DropdownMenuSubContent>
                            </DropdownMenuSub>
                            <DropdownMenuItem
                                onSelect={() => window.setTimeout(() => window.print(), 0)}
                                data-testid="issue-print-btn"
                            >
                                <Printer className="size-3.5 text-[var(--text-muted)]" />
                                {t('issues.printIssue')}
                            </DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenu>
                </div>
            </div>
            {transitionErr && <p className="text-xs text-[var(--danger-fg)]">{transitionErr}</p>}
        </div>
    );

    return (
        <div className={containerClass} data-testid="issue-detail-view" data-layout={layout} data-issue-print-root="">
            {/* Top breadcrumb + presence + actions */}
            <div className={headerClass}>
                <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--text-muted)]">
                    <Link href="/projects" onClick={isOverlay ? onClose : undefined} className="hover:underline">
                        {t('nav.projects')}
                    </Link>
                    <span>/</span>
                    <Link
                        href={`/projects/${issue.project_id}/issues`}
                        onClick={isOverlay ? onClose : undefined}
                        className="hover:underline font-medium"
                    >
                        {issue.project.name}
                    </Link>
                    {issue.epic && (
                        <>
                            <span>/</span>
                            <Link
                                href={`/browse/${issue.epic.key}`}
                                onClick={(event) => handleRelatedIssueClick(event, issue.epic!)}
                                className="rounded bg-[#EAE6FF] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[#403294] dark:bg-[#2E254D] dark:text-[#C0B6F2]"
                            >
                                {issue.epic.key}
                            </Link>
                        </>
                    )}
                    {issue.parent && issue.parent.id !== issue.epic_id && (
                        <>
                            <span>/</span>
                            <Link
                                href={`/browse/${issue.parent.key}`}
                                onClick={(event) => handleRelatedIssueClick(event, issue.parent!)}
                                className="font-mono hover:underline"
                            >
                                {issue.parent.key}
                            </Link>
                        </>
                    )}
                    <span>/</span>
                    <span className="inline-flex items-center gap-1.5">
                        {permissions.canEdit && switchableIssueTypes.length > 1 ? (
                            <DropdownMenu>
                                <DropdownMenuTrigger asChild>
                                    <button
                                        type="button"
                                        data-testid="issue-type-switch-btn"
                                        aria-label={t('issues.changeIssueType')}
                                        title={`${issue.issue_type.name} — ${t('issues.changeIssueType')}`}
                                        className="inline-flex cursor-pointer items-center justify-center rounded p-0.5 transition-colors hover:bg-[var(--bg-hover)]"
                                    >
                                        <IssueTypeIcon
                                            slug={issue.issue_type.slug}
                                            icon={issue.issue_type.icon}
                                            color={issue.issue_type.color}
                                            size={15}
                                        />
                                    </button>
                                </DropdownMenuTrigger>
                                <DropdownMenuContent align="start" className="w-44 text-xs">
                                    {switchableIssueTypes.map((it) => (
                                        <DropdownMenuItem
                                            key={it.id}
                                            onSelect={() => {
                                                if (it.id !== issue.issue_type_id) patchIssue({ issue_type_id: it.id });
                                            }}
                                        >
                                            <IssueTypeIcon
                                                slug={it.slug}
                                                icon={it.icon}
                                                color={it.color}
                                                size={14}
                                                className="shrink-0"
                                            />
                                            <span className="truncate">{it.name}</span>
                                            {it.id === issue.issue_type_id && (
                                                <Check className="ml-auto size-3.5 text-[var(--accent-fg)]" />
                                            )}
                                        </DropdownMenuItem>
                                    ))}
                                </DropdownMenuContent>
                            </DropdownMenu>
                        ) : (
                            <IssueTypeIcon
                                slug={issue.issue_type.slug}
                                icon={issue.issue_type.icon}
                                color={issue.issue_type.color}
                                size={15}
                                title={issue.issue_type.name}
                            />
                        )}
                        {isOverlay ? (
                            <Link
                                href={`/browse/${issue.key}`}
                                onClick={onClose}
                                title={t('search.navigator.openFullIssue')}
                                className="inline-flex items-center gap-1 font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                            >
                                <span data-testid="issue-key-badge">{issue.key}</span>
                                <ExternalLink className="h-3 w-3 print:hidden" />
                            </Link>
                        ) : (
                            <span
                                data-testid="issue-key-badge"
                                className="font-mono font-semibold text-[var(--text-primary)]"
                            >
                                {issue.key}
                            </span>
                        )}
                    </span>
                    <button
                        type="button"
                        onClick={copyKey}
                        title={t('issues.copyKey')}
                        className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--text-primary)] print:hidden"
                    >
                        {copied ? <Check className="h-3.5 w-3.5 text-[#1F845A]" /> : <Copy className="h-3.5 w-3.5" />}
                    </button>
                </div>

                <div className="flex flex-wrap items-center gap-1.5 print:hidden">
                    <PresenceBar issueId={issue.id} />
                    <PluginIssueActionItems slots={resolvedPluginSlots} />
                    {permissions.canEdit && (
                        <>
                            <TooltipProvider>
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <Button
                                            type="button"
                                            variant={issue.is_on_hold ? 'secondary' : 'ghost'}
                                            size="icon"
                                            onClick={() => patchIssue({ is_on_hold: !issue.is_on_hold })}
                                            data-testid="toggle-on-hold-btn"
                                            aria-label={issue.is_on_hold ? t('powerUx.resume') : t('powerUx.onHold')}
                                            aria-pressed={Boolean(issue.is_on_hold)}
                                            className={
                                                issue.is_on_hold
                                                    ? 'h-8 w-8 text-amber-600 dark:text-amber-400'
                                                    : 'h-8 w-8'
                                            }
                                        >
                                            <PauseCircle className="h-4 w-4" />
                                        </Button>
                                    </TooltipTrigger>
                                    <TooltipContent className="max-w-xs space-y-0.5 leading-snug">
                                        <p className="font-semibold">
                                            {issue.is_on_hold ? t('powerUx.resume') : t('powerUx.onHold')}
                                        </p>
                                        <p className="font-normal opacity-90">
                                            {issue.is_on_hold ? t('powerUx.resumeTooltip') : t('powerUx.onHoldTooltip')}
                                        </p>
                                        {issue.is_on_hold && issue.on_hold_reason && (
                                            <p className="font-normal opacity-75">{issue.on_hold_reason}</p>
                                        )}
                                    </TooltipContent>
                                </Tooltip>
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon"
                                            onClick={() => setCommandWindowOpen(true)}
                                            data-testid="open-command-window-btn"
                                            aria-label={t('powerUx.commandWindowTitle')}
                                            className="h-8 w-8"
                                        >
                                            <Terminal className="h-4 w-4" />
                                        </Button>
                                    </TooltipTrigger>
                                    <TooltipContent className="max-w-xs space-y-0.5 leading-snug">
                                        <p className="font-semibold">{t('powerUx.commandWindowTitle')}</p>
                                        <p className="font-normal opacity-90">{t('powerUx.commandWindowDesc')}</p>
                                    </TooltipContent>
                                </Tooltip>
                            </TooltipProvider>
                        </>
                    )}
                    {headerControls}
                </div>
            </div>

            {refreshFailed && (
                <div
                    role="alert"
                    className={`shrink-0 border-b border-[var(--danger-border,var(--border-default))] bg-[var(--danger-bg)] px-6 py-2 text-xs text-[var(--danger-fg)] ${isOverlay ? '' : 'rounded-lg border'}`}
                >
                    {t('agile.board.requestFailed')}
                </div>
            )}

            {issue.archived_at && (
                <div
                    data-testid="issue-archived-banner"
                    className={`flex shrink-0 flex-wrap items-center justify-between gap-3 border-amber-500/40 bg-amber-500/10 px-4 py-2.5 text-xs ${isOverlay ? 'border-b px-6' : 'rounded-lg border'}`}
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
                            onClick={isOverlay ? onClose : undefined}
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

            <div className={bodyGridClass}>
                {/* Main Left Column */}
                <div className={mainColumnClass}>
                    {layout === 'sidebar' && statusActionBar}
                    {/* Summary */}
                    <div className={summaryBarClass} data-testid="issue-summary-bar">
                        {editingSummary && permissions.canEdit ? (
                            <div
                                className="flex items-center gap-2"
                                data-inline-editing="true"
                                onKeyDown={(e) => {
                                    if (e.key === 'Escape') {
                                        e.preventDefault();
                                        e.stopPropagation();
                                        setSummaryDraft(issue.summary);
                                        setEditingSummary(false);
                                    }
                                }}
                            >
                                <Input
                                    value={summaryDraft}
                                    onChange={(e) => setSummaryDraft(e.target.value)}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Enter') saveSummary();
                                        if (e.key === 'Escape') {
                                            e.preventDefault();
                                            e.stopPropagation();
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
                            <div className="flex items-start justify-between gap-2">
                                <h1
                                    onClick={() => permissions.canEdit && setEditingSummary(true)}
                                    data-testid="issue-summary-heading"
                                    className={`min-w-0 flex-1 text-2xl font-bold tracking-tight text-[var(--text-primary)] ${
                                        permissions.canEdit
                                            ? 'cursor-pointer rounded px-1 -mx-1 hover:bg-[var(--bg-surface)]'
                                            : ''
                                    }`}
                                >
                                    {issue.summary}
                                </h1>
                                {canQuickAdd && (
                                    <DropdownMenu>
                                        <DropdownMenuTrigger asChild>
                                            <Button
                                                type="button"
                                                variant="outline"
                                                size="icon"
                                                aria-label={t('issues.addToWorkItem')}
                                                title={t('issues.addToWorkItem')}
                                                data-testid="issue-quick-add-btn"
                                                className="size-8 shrink-0 print:hidden"
                                            >
                                                <Plus className="size-4" />
                                            </Button>
                                        </DropdownMenuTrigger>
                                        <DropdownMenuContent
                                            align="end"
                                            className="w-52 text-xs"
                                            data-testid="issue-quick-add-menu"
                                            onCloseAutoFocus={(event) => {
                                                if (skipQuickAddFocusRef.current) {
                                                    event.preventDefault();
                                                    skipQuickAddFocusRef.current = false;
                                                }
                                            }}
                                        >
                                            {permissions.canEdit && (
                                                <DropdownMenuItem
                                                    onSelect={() => {
                                                        skipQuickAddFocusRef.current = true;
                                                        revealSection('attachments');
                                                        setAttachmentAddRequest((prev) => ({
                                                            mode: 'file',
                                                            nonce: prev.nonce + 1,
                                                        }));
                                                        scrollToSection('issue-attachments-section');
                                                    }}
                                                >
                                                    <Paperclip className="size-3.5 text-[var(--text-muted)]" />
                                                    {t('issues.uploadFile')}
                                                </DropdownMenuItem>
                                            )}
                                            {permissions.canLink && (
                                                <DropdownMenuItem
                                                    onSelect={() => {
                                                        skipQuickAddFocusRef.current = true;
                                                        revealSection('attachments');
                                                        setAttachmentAddRequest((prev) => ({
                                                            mode: 'link',
                                                            nonce: prev.nonce + 1,
                                                        }));
                                                        scrollToSection(
                                                            'issue-attachments-section',
                                                            '[data-testid="attachment-web-link-url-input"]',
                                                        );
                                                    }}
                                                >
                                                    <Globe className="size-3.5 text-[var(--text-muted)]" />
                                                    {t('issues.addWebLink')}
                                                </DropdownMenuItem>
                                            )}
                                            {permissions.canLink && (
                                                <DropdownMenuItem
                                                    data-testid="quick-add-design"
                                                    onSelect={() => {
                                                        skipQuickAddFocusRef.current = true;
                                                        setDesignAddRequest((n) => n + 1);
                                                    }}
                                                >
                                                    <Brush className="size-3.5 text-[var(--text-muted)]" />
                                                    {t('design.library.add')}
                                                </DropdownMenuItem>
                                            )}
                                            {(permissions.canEdit || permissions.canLink) &&
                                                (canAddSubtask || permissions.canLink) && <DropdownMenuSeparator />}
                                            {canAddSubtask && (
                                                <DropdownMenuItem
                                                    onSelect={() => {
                                                        skipQuickAddFocusRef.current = true;
                                                        setChildrenExpanded(true);
                                                        setAddingSubtask(true);
                                                        scrollToSection(
                                                            'issue-subtasks-section',
                                                            '[data-testid="subtask-summary-input"]',
                                                        );
                                                    }}
                                                >
                                                    <GitBranch className="size-3.5 text-[var(--text-muted)]" />
                                                    {t(isEpic ? 'issues.addChildIssue' : 'issues.addSubtask')}
                                                </DropdownMenuItem>
                                            )}
                                            {permissions.canLink && (
                                                <DropdownMenuItem
                                                    onSelect={() => {
                                                        skipQuickAddFocusRef.current = true;
                                                        revealSection('links');
                                                        setLinkAddRequest((prev) => ({
                                                            mode: 'issue',
                                                            nonce: prev.nonce + 1,
                                                        }));
                                                        scrollToSection('issue-links-section', 'input');
                                                    }}
                                                >
                                                    <Link2 className="size-3.5 text-[var(--text-muted)]" />
                                                    {t('issues.addLink')}
                                                </DropdownMenuItem>
                                            )}
                                            {(canAddSubtask || permissions.canLink) &&
                                                (permissions.canEdit || permissions.canWork) && (
                                                    <DropdownMenuSeparator />
                                                )}
                                            {permissions.canEdit && (
                                                <DropdownMenuItem
                                                    onSelect={() => {
                                                        skipQuickAddFocusRef.current = true;
                                                        revealSection('checklist');
                                                        setChecklistAddNonce((n) => n + 1);
                                                        scrollToSection(
                                                            'issue-checklist-section',
                                                            '[data-testid="checklist-add-input"]',
                                                        );
                                                    }}
                                                >
                                                    <ListChecks className="size-3.5 text-[var(--text-muted)]" />
                                                    {t('issues.addChecklistItem')}
                                                </DropdownMenuItem>
                                            )}
                                            {permissions.canWork && (
                                                <DropdownMenuItem
                                                    onSelect={() => {
                                                        skipQuickAddFocusRef.current = true;
                                                        setWorklogOpen(true);
                                                    }}
                                                >
                                                    <Clock className="size-3.5 text-[var(--text-muted)]" />
                                                    {t('issues.logWorkTitle')}
                                                </DropdownMenuItem>
                                            )}
                                        </DropdownMenuContent>
                                    </DropdownMenu>
                                )}
                            </div>
                        )}
                    </div>

                    <div className={mainBodyClass}>
                        {/* Description with TipTap & 409 Conflict Banner */}
                        {(editingDescription || hasDescription || permissions.canEdit) && (
                            <div className="space-y-2.5">
                                {(editingDescription || hasDescription) && (
                                    <div className="flex items-center justify-between" data-testid="description-header">
                                        {editingDescription ? (
                                            <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                {t('issues.description')}
                                            </h2>
                                        ) : (
                                            <button
                                                type="button"
                                                data-testid="description-toggle-btn"
                                                aria-expanded={descriptionExpanded}
                                                onClick={() => setDescriptionExpanded((prev) => !prev)}
                                                className="inline-flex cursor-pointer items-center gap-1 rounded py-0.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)]"
                                            >
                                                <span>{t('issues.description')}</span>
                                                {descriptionExpanded ? (
                                                    <ChevronDown className="size-3.5" />
                                                ) : (
                                                    <ChevronRight className="size-3.5" />
                                                )}
                                            </button>
                                        )}
                                    </div>
                                )}

                                {conflict && (
                                    <ConcurrencyBanner
                                        conflict={conflict}
                                        onReloadLatest={reloadLatestDescription}
                                        onOverwrite={() => void saveDescription(conflict.current_description_version)}
                                        saving={savingDesc}
                                    />
                                )}

                                {editingDescription ? (
                                    <div
                                        className="space-y-2.5"
                                        data-inline-editing="true"
                                        onKeyDown={(e) => {
                                            if (
                                                e.key === 'Escape' &&
                                                !document.querySelector(
                                                    '.tippy-box, [data-tippy-root], [data-radix-popper-content-wrapper]',
                                                )
                                            ) {
                                                e.preventDefault();
                                                e.stopPropagation();
                                                setEditingDescription(false);
                                                setConflict(null);
                                                setDescriptionDraft(issue.description_json);
                                            }
                                        }}
                                    >
                                        <TipTapEditor
                                            value={descriptionDraft}
                                            onChange={setDescriptionDraft}
                                            placeholder={t('issues.descriptionPlaceholder')}
                                            minHeight="160px"
                                            testId="description-tiptap-editor"
                                            enableAi
                                            aiEnabled={aiEnabled}
                                            aiProjectId={issue.project_id}
                                            aiContextTitle={issue.summary}
                                            aiLabel={t('ui.editorAiImproveDescription')}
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
                                ) : !hasDescription ? (
                                    <div
                                        onClick={() => {
                                            if (!permissions.canEdit) return;
                                            setDescriptionDraft(issue.description_json);
                                            setExpectedVersion(issue.description_version);
                                            setDescriptionExpanded(true);
                                            setEditingDescription(true);
                                        }}
                                        data-testid="issue-description-view"
                                        className="-mx-2 cursor-pointer rounded-md border border-transparent p-2 hover:border-[var(--border-default)] hover:bg-[var(--bg-surface)]"
                                    >
                                        <p className="text-sm text-[var(--text-muted)]">{t('issues.addDescription')}</p>
                                    </div>
                                ) : (
                                    descriptionExpanded && (
                                        <div
                                            onClick={() => {
                                                if (!permissions.canEdit) return;
                                                setDescriptionDraft(issue.description_json);
                                                setExpectedVersion(issue.description_version);
                                                setEditingDescription(true);
                                            }}
                                            data-testid="issue-description-view"
                                            className={`-mx-2 rounded-md border border-transparent p-2 ${
                                                permissions.canEdit
                                                    ? 'cursor-pointer hover:border-[var(--border-default)] hover:bg-[var(--bg-surface)]'
                                                    : ''
                                            }`}
                                        >
                                            <TipTapRenderer
                                                doc={issue.description_json}
                                                fallbackText={issue.description_text}
                                            />
                                        </div>
                                    )
                                )}
                            </div>
                        )}

                        {/* Checklist */}
                        <div
                            id="issue-checklist-section"
                            data-testid="issue-checklist-section"
                            data-empty-hidden={!showChecklistSection ? 'true' : undefined}
                            className={showChecklistSection ? undefined : 'hidden'}
                        >
                            <IssueChecklistPanel
                                issueId={issue.id}
                                initialItems={checklistItems}
                                users={metadata.users}
                                canEdit={permissions.canEdit}
                                isSubtask={isSubtask}
                                defaultAddingNonce={checklistAddNonce}
                                onSubtaskCreated={() =>
                                    onMutated
                                        ? onMutated(false)
                                        : router.reload({ only: ['subtasks', 'checklistItems'] })
                                }
                            />
                        </div>

                        {/* Hierarchy: Sub-tasks or Epic Child Issues */}
                        {showSubtasksSection && (
                            <div
                                id="issue-subtasks-section"
                                data-testid="issue-subtasks-section"
                                className="space-y-2.5"
                            >
                                <div className="flex items-center justify-between gap-2">
                                    <button
                                        type="button"
                                        data-testid="child-issues-toggle-btn"
                                        aria-expanded={childrenExpanded}
                                        onClick={() => setChildrenExpanded((prev) => !prev)}
                                        className="inline-flex cursor-pointer items-center gap-1.5 rounded py-0.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)]"
                                    >
                                        {isEpic ? (
                                            <Layers className="h-3.5 w-3.5" />
                                        ) : (
                                            <GitBranch className="h-3.5 w-3.5" />
                                        )}
                                        <span>
                                            {isEpic ? t('issues.childIssues') : t('issues.subtasks')} (
                                            {childItems.length})
                                        </span>
                                        {childrenExpanded ? (
                                            <ChevronDown className="size-3.5 print:hidden" />
                                        ) : (
                                            <ChevronRight className="size-3.5 print:hidden" />
                                        )}
                                    </button>
                                    <div className="flex items-center gap-1 print:hidden">
                                        {childItems.length > 0 && (
                                            <ChildIssuesColumnPicker
                                                visibleColumns={childTableColumns.visibleColumns}
                                                onToggle={childTableColumns.toggle}
                                                onReset={childTableColumns.reset}
                                                isDefault={childTableColumns.isDefault}
                                            />
                                        )}
                                        {canAddSubtask && (
                                            <TooltipProvider>
                                                <Tooltip>
                                                    <TooltipTrigger asChild>
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon"
                                                            onClick={() => {
                                                                setChildrenExpanded(true);
                                                                setAddingSubtask((s) => !s);
                                                            }}
                                                            data-testid="add-subtask-toggle"
                                                            aria-label={t(
                                                                isEpic ? 'issues.addChildIssue' : 'issues.addSubtask',
                                                            )}
                                                            aria-expanded={addingSubtask}
                                                            className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                                        >
                                                            {addingSubtask ? (
                                                                <X className="h-3.5 w-3.5" />
                                                            ) : (
                                                                <Plus className="h-3.5 w-3.5" />
                                                            )}
                                                        </Button>
                                                    </TooltipTrigger>
                                                    <TooltipContent>
                                                        {t(isEpic ? 'issues.addChildIssue' : 'issues.addSubtask')}
                                                    </TooltipContent>
                                                </Tooltip>
                                            </TooltipProvider>
                                        )}
                                        {childItems.length > 0 && (
                                            <TooltipProvider>
                                                <DropdownMenu>
                                                    <Tooltip>
                                                        <TooltipTrigger asChild>
                                                            <DropdownMenuTrigger asChild>
                                                                <Button
                                                                    type="button"
                                                                    variant={hideDoneChildren ? 'secondary' : 'ghost'}
                                                                    size="icon"
                                                                    data-testid="child-issues-more-btn"
                                                                    aria-label={t('issues.childMoreActions')}
                                                                    className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                                                >
                                                                    <Ellipsis className="h-3.5 w-3.5" />
                                                                </Button>
                                                            </DropdownMenuTrigger>
                                                        </TooltipTrigger>
                                                        <TooltipContent>{t('issues.childMoreActions')}</TooltipContent>
                                                    </Tooltip>
                                                    <DropdownMenuContent
                                                        align="end"
                                                        className="w-56 text-xs"
                                                        data-testid="child-issues-more-menu"
                                                    >
                                                        <DropdownMenuItem
                                                            data-testid="child-issues-hide-done-item"
                                                            onSelect={(event) => {
                                                                event.preventDefault();
                                                                setHideDoneChildren((prev) => !prev);
                                                            }}
                                                            className="flex items-center justify-between gap-2"
                                                        >
                                                            <span>{t('issues.hideDoneWorkItems')}</span>
                                                            <Switch
                                                                checked={hideDoneChildren}
                                                                onCheckedChange={setHideDoneChildren}
                                                                onClick={(event) => event.stopPropagation()}
                                                                aria-label={t('issues.hideDoneWorkItems')}
                                                                className="scale-90"
                                                            />
                                                        </DropdownMenuItem>
                                                        <DropdownMenuSeparator />
                                                        <DropdownMenuItem
                                                            data-testid="child-issues-bulk-change-item"
                                                            onSelect={() => {
                                                                const childJql = isEpic
                                                                    ? `epic = ${issue.key}`
                                                                    : `parent = ${issue.key}`;
                                                                if (isOverlay) onClose?.();
                                                                router.visit(
                                                                    `/issues?jql=${encodeURIComponent(childJql)}&bulk=1`,
                                                                );
                                                            }}
                                                        >
                                                            {t('issues.bulkChangeWorkItems')}
                                                        </DropdownMenuItem>
                                                        <DropdownMenuItem
                                                            data-testid="child-issues-view-search-item"
                                                            onSelect={() => {
                                                                const childJql = isEpic
                                                                    ? `epic = ${issue.key}`
                                                                    : `parent = ${issue.key}`;
                                                                if (isOverlay) onClose?.();
                                                                router.visit(
                                                                    `/issues?jql=${encodeURIComponent(childJql)}`,
                                                                );
                                                            }}
                                                        >
                                                            {t('issues.viewInSearch')}
                                                        </DropdownMenuItem>
                                                    </DropdownMenuContent>
                                                </DropdownMenu>
                                            </TooltipProvider>
                                        )}
                                    </div>
                                </div>

                                {childrenExpanded && childItems.length > 0 && (
                                    <div className="flex items-center gap-2.5" data-testid="child-issues-progress">
                                        <div className="flex h-1.5 flex-1 overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                            {doneChildrenPct > 0 && (
                                                <div
                                                    className="h-full bg-[#1F845A] transition-all"
                                                    style={{ width: `${doneChildrenPct}%` }}
                                                />
                                            )}
                                            {inProgressChildrenPct > 0 && (
                                                <div
                                                    className="h-full bg-[#0C66E4] transition-all"
                                                    style={{ width: `${inProgressChildrenPct}%` }}
                                                />
                                            )}
                                        </div>
                                        <span className="shrink-0 text-[11px] text-[var(--text-muted)]">
                                            {t('issues.doneProgress', {
                                                pct: doneChildrenPct,
                                                done: doneChildrenCount,
                                                total: childItems.length,
                                            })}
                                        </span>
                                    </div>
                                )}

                                {childrenExpanded && addingSubtask && (
                                    <form
                                        onSubmit={createSubtask}
                                        data-inline-editing="true"
                                        onKeyDown={(e) => {
                                            if (
                                                e.key === 'Escape' &&
                                                !document.querySelector('[data-radix-popper-content-wrapper]')
                                            ) {
                                                e.preventDefault();
                                                e.stopPropagation();
                                                setAddingSubtask(false);
                                                setSubtaskSummary('');
                                            }
                                        }}
                                        className="flex items-center gap-2 print:hidden"
                                    >
                                        {isEpic && epicChildTypes.length > 1 && (
                                            <Select
                                                value={
                                                    epicChildTypes.some((it) => String(it.id) === childTypeId)
                                                        ? childTypeId
                                                        : String(epicChildTypes[0].id)
                                                }
                                                onValueChange={setChildTypeId}
                                            >
                                                <SelectTrigger
                                                    className="h-8 w-28 shrink-0 text-xs"
                                                    data-testid="child-issue-type-select"
                                                >
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {epicChildTypes.map((it) => (
                                                        <SelectItem key={it.id} value={String(it.id)}>
                                                            <span className="inline-flex items-center gap-1.5">
                                                                <IssueTypeIcon
                                                                    slug={it.slug}
                                                                    icon={it.icon}
                                                                    color={it.color}
                                                                    size={13}
                                                                />
                                                                <span>{it.name}</span>
                                                            </span>
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        )}
                                        <Input
                                            value={subtaskSummary}
                                            onChange={(e) => setSubtaskSummary(e.target.value)}
                                            onKeyDown={(e) => {
                                                if (e.key === 'Escape') {
                                                    e.preventDefault();
                                                    e.stopPropagation();
                                                    setAddingSubtask(false);
                                                    setSubtaskSummary('');
                                                }
                                            }}
                                            placeholder={t('globalCreate.summaryPlaceholder')}
                                            className="h-8 text-xs"
                                            data-testid="subtask-summary-input"
                                            autoFocus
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

                                {childrenExpanded &&
                                    childItems.length > 0 &&
                                    (() => {
                                        const visibleChildItems = hideDoneChildren
                                            ? childItems.filter((item) => item.status.category !== 'done')
                                            : childItems;
                                        if (visibleChildItems.length === 0) {
                                            return (
                                                <div
                                                    data-testid="child-issues-all-done-hidden"
                                                    className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs text-[var(--text-muted)]"
                                                >
                                                    <span>{t('issues.allChildItemsDoneHidden')}</span>
                                                    <button
                                                        type="button"
                                                        onClick={() => setHideDoneChildren(false)}
                                                        className="cursor-pointer font-medium text-[var(--accent-fg)] hover:underline"
                                                    >
                                                        {t('issues.showDoneWorkItems')}
                                                    </button>
                                                </div>
                                            );
                                        }
                                        return (
                                            <ChildIssuesTable
                                                items={visibleChildItems}
                                                visibleColumns={childTableColumns.visibleColumns}
                                                initialVisibleCount={INITIAL_VISIBLE_CHILDREN}
                                                showAll={showAllChildren}
                                                onToggleShowAll={() => setShowAllChildren((prev) => !prev)}
                                                isEpic={isEpic}
                                                metadata={metadata}
                                                permissions={permissions}
                                                updatingChildId={updatingChildId}
                                                onSelectChild={handleRelatedIssueClick}
                                                onPatchChild={(child, payload) => void handleChildPatch(child, payload)}
                                            />
                                        );
                                    })()}
                            </div>
                        )}

                        {/* Attachments with Lightbox */}
                        <div
                            id="issue-attachments-section"
                            data-testid="issue-attachments-section"
                            data-empty-hidden={!showAttachmentsSection ? 'true' : undefined}
                            className={showAttachmentsSection ? undefined : 'hidden'}
                        >
                            <AttachmentLightbox
                                issueId={issue.id}
                                attachments={attachments}
                                canEdit={permissions.canEdit}
                                canLink={permissions.canLink}
                                maxUploadBytes={maxUploadBytes}
                                defaultAdding={attachmentAddRequest.mode}
                                defaultAddingNonce={attachmentAddRequest.nonce}
                                onWebLinkAdded={() => revealSection('links')}
                                onUpdated={notifyInertiaMutated}
                            />
                        </div>

                        {(designs.length > 0 || designAddRequest > 0) && (
                            <div id="issue-designs-section" data-testid="issue-designs-section">
                                <IssueDesigns
                                    key={issue.id}
                                    issue={issue}
                                    designs={designs}
                                    canLink={permissions.canLink}
                                    addRequest={designAddRequest}
                                    onChanged={setDesigns}
                                    onOpen={isOverlay ? onClose : undefined}
                                />
                            </div>
                        )}

                        {/* Linked Issues & Web Links */}
                        <div
                            id="issue-links-section"
                            data-testid="issue-links-section"
                            data-empty-hidden={!showLinksSection ? 'true' : undefined}
                            className={showLinksSection ? undefined : 'hidden'}
                        >
                            <IssueLinksPanel
                                issueId={issue.id}
                                projectId={issue.project_id}
                                issueTypes={metadata.issueTypes}
                                canCreateIssue={permissions.canEdit}
                                links={links}
                                webLinks={webLinks}
                                canLink={permissions.canLink}
                                defaultAdding={linkAddRequest.mode}
                                defaultAddingNonce={linkAddRequest.nonce}
                                onUpdated={notifyInertiaMutated}
                                onSelectIssue={onSelectIssue}
                            />
                        </div>

                        {/* Activity Stream (All / Comments / History / Worklog) */}
                        <div id="issue-activity-section">
                            <ActivityStream
                                issueId={issue.id}
                                comments={comments}
                                activities={activities}
                                worklogs={worklogs}
                                statuses={metadata.statuses}
                                canComment={permissions.canComment}
                                focusCommentNonce={commentFocusNonce}
                                aiEnabled={aiEnabled}
                                aiProjectId={issue.project_id}
                                aiContextTitle={issue.summary}
                                onSelectIssue={onSelectIssue}
                                onOpenWorklog={permissions.canWork ? () => setWorklogOpen(true) : undefined}
                                onUpdated={notifyInertiaMutated}
                            />
                        </div>
                    </div>
                </div>

                {/* Right Sidebar Details */}
                <div className={detailsColumnClass}>
                    {layout !== 'sidebar' && statusActionBar}

                    <div className={detailsBodyClass}>
                        <TooltipProvider>
                            <DndContext
                                sensors={sidebarCardSensors}
                                collisionDetection={closestCenter}
                                onDragEnd={handleSidebarCardDragEnd}
                            >
                                <SortableContext items={sidebarCardOrder} strategy={verticalListSortingStrategy}>
                                    <div className="space-y-3" data-testid="issue-sidebar-cards">
                                        {sidebarCardOrder.map((cardId) => {
                                            if (cardId === 'details') {
                                                return (
                                                    <SortableSidebarCard
                                                        key="details"
                                                        id="details"
                                                        dragLabel={t('issues.detailsSidebar.dragToReorder')}
                                                    >
                                                        {(dragHandle) => (
                                                            <Card data-testid="details-card">
                                                                <CardHeader className="p-0">
                                                                    <div className="flex items-center justify-between pr-2.5">
                                                                        <button
                                                                            type="button"
                                                                            data-testid="details-toggle-btn"
                                                                            aria-expanded={detailsExpanded}
                                                                            onClick={() =>
                                                                                setDetailsExpanded((prev) => !prev)
                                                                            }
                                                                            className="flex min-w-0 flex-1 cursor-pointer items-center gap-1.5 px-4 py-3 text-left transition-colors hover:bg-[var(--bg-hover)]/50"
                                                                        >
                                                                            <CardTitle className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                                                {t('issues.details')}
                                                                            </CardTitle>
                                                                            {detailsExpanded ? (
                                                                                <ChevronDown className="size-3.5 text-[var(--text-muted)] print:hidden" />
                                                                            ) : (
                                                                                <ChevronRight className="size-3.5 text-[var(--text-muted)] print:hidden" />
                                                                            )}
                                                                        </button>
                                                                        {dragHandle}
                                                                    </div>
                                                                </CardHeader>
                                                                <CardContent
                                                                    className={
                                                                        detailsExpanded
                                                                            ? 'space-y-3 px-2.5 pb-3.5 text-xs'
                                                                            : 'hidden space-y-3 px-2.5 pb-3.5 text-xs print:block'
                                                                    }
                                                                >
                                                                    <IssueDetailsSidebarFields
                                                                        issue={issue}
                                                                        permissions={permissions}
                                                                        metadata={metadata}
                                                                        currentUserId={currentUserId}
                                                                        canAssignToMe={canAssignToMe}
                                                                        isEpic={isEpic}
                                                                        isSubtask={isSubtask}
                                                                        isOverlay={isOverlay}
                                                                        onClose={onClose}
                                                                        onSelectIssue={onSelectIssue}
                                                                        patchIssue={patchIssue}
                                                                        toggleRelation={toggleRelation}
                                                                        onCustomFieldsSaved={() =>
                                                                            onMutated
                                                                                ? onMutated(false)
                                                                                : router.reload({
                                                                                      only: ['issue', 'activities'],
                                                                                  })
                                                                        }
                                                                        focusFieldRequest={focusFieldRequest}
                                                                    />

                                                                    <div className="mx-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 px-2.5 py-2">
                                                                        <div className="flex items-center justify-between gap-1.5">
                                                                            <button
                                                                                type="button"
                                                                                data-testid="advanced-scheduling-toggle-btn"
                                                                                aria-expanded={
                                                                                    advancedSchedulingExpanded
                                                                                }
                                                                                onClick={() =>
                                                                                    setAdvancedSchedulingExpanded(
                                                                                        (prev) => !prev,
                                                                                    )
                                                                                }
                                                                                className="inline-flex cursor-pointer items-center gap-1.5 text-[11px] font-semibold text-[var(--text-secondary)] transition-colors hover:text-[var(--text-primary)]"
                                                                            >
                                                                                <span>
                                                                                    {t('planning.advancedScheduling')}
                                                                                </span>
                                                                                {advancedSchedulingExpanded ? (
                                                                                    <ChevronDown className="size-3.5 text-[var(--text-muted)] print:hidden" />
                                                                                ) : (
                                                                                    <ChevronRight className="size-3.5 text-[var(--text-muted)] print:hidden" />
                                                                                )}
                                                                            </button>
                                                                            <FieldHint
                                                                                text={t(
                                                                                    'planning.advancedSchedulingTooltip',
                                                                                )}
                                                                            />
                                                                        </div>
                                                                        {advancedSchedulingExpanded && (
                                                                            <div className="mt-2.5 space-y-2.5 text-xs">
                                                                                <div className="grid grid-cols-3 items-center gap-2">
                                                                                    <span className="inline-flex items-center gap-1 text-[var(--text-muted)]">
                                                                                        <span>
                                                                                            {t(
                                                                                                'planning.schedulingMode',
                                                                                            )}
                                                                                        </span>
                                                                                        <FieldHint
                                                                                            text={t(
                                                                                                'planning.schedulingModeTooltip',
                                                                                            )}
                                                                                        />
                                                                                    </span>
                                                                                    <div className="col-span-2">
                                                                                        <Select
                                                                                            disabled={
                                                                                                !permissions.canEdit
                                                                                            }
                                                                                            value={
                                                                                                issue.scheduling_mode ??
                                                                                                'auto'
                                                                                            }
                                                                                            onValueChange={(val) =>
                                                                                                patchIssue({
                                                                                                    scheduling_mode:
                                                                                                        val,
                                                                                                })
                                                                                            }
                                                                                        >
                                                                                            <SelectTrigger className="h-7 text-xs">
                                                                                                <SelectValue />
                                                                                            </SelectTrigger>
                                                                                            <SelectContent>
                                                                                                <SelectItem value="auto">
                                                                                                    {t(
                                                                                                        'planning.modeAuto',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                                <SelectItem value="manual">
                                                                                                    {t(
                                                                                                        'planning.modeManual',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                            </SelectContent>
                                                                                        </Select>
                                                                                    </div>
                                                                                </div>
                                                                                <div className="grid grid-cols-3 items-center gap-2">
                                                                                    <span className="inline-flex items-center gap-1 text-[var(--text-muted)]">
                                                                                        <span>
                                                                                            {t(
                                                                                                'planning.constraintType',
                                                                                            )}
                                                                                        </span>
                                                                                        <FieldHint
                                                                                            text={t(
                                                                                                'planning.constraintTypeTooltip',
                                                                                            )}
                                                                                        />
                                                                                    </span>
                                                                                    <div className="col-span-2">
                                                                                        <Select
                                                                                            disabled={
                                                                                                !permissions.canEdit
                                                                                            }
                                                                                            value={
                                                                                                issue.constraint_type ??
                                                                                                'asap'
                                                                                            }
                                                                                            onValueChange={(val) =>
                                                                                                patchIssue({
                                                                                                    constraint_type:
                                                                                                        val,
                                                                                                })
                                                                                            }
                                                                                        >
                                                                                            <SelectTrigger className="h-7 text-xs">
                                                                                                <SelectValue />
                                                                                            </SelectTrigger>
                                                                                            <SelectContent>
                                                                                                <SelectItem value="asap">
                                                                                                    {t(
                                                                                                        'planning.constraints.asap',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                                <SelectItem value="alap">
                                                                                                    {t(
                                                                                                        'planning.constraints.alap',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                                <SelectItem value="snet">
                                                                                                    {t(
                                                                                                        'planning.constraints.snet',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                                <SelectItem value="snlt">
                                                                                                    {t(
                                                                                                        'planning.constraints.snlt',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                                <SelectItem value="fnet">
                                                                                                    {t(
                                                                                                        'planning.constraints.fnet',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                                <SelectItem value="fnlt">
                                                                                                    {t(
                                                                                                        'planning.constraints.fnlt',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                                <SelectItem value="mso">
                                                                                                    {t(
                                                                                                        'planning.constraints.mso',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                                <SelectItem value="mfo">
                                                                                                    {t(
                                                                                                        'planning.constraints.mfo',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                            </SelectContent>
                                                                                        </Select>
                                                                                    </div>
                                                                                </div>
                                                                                {issue.constraint_type &&
                                                                                    issue.constraint_type !== 'asap' &&
                                                                                    issue.constraint_type !==
                                                                                        'alap' && (
                                                                                        <div className="grid grid-cols-3 items-center gap-2">
                                                                                            <span className="inline-flex items-center gap-1 text-[var(--text-muted)]">
                                                                                                <span>
                                                                                                    {t(
                                                                                                        'planning.constraintDate',
                                                                                                    )}
                                                                                                </span>
                                                                                                <FieldHint
                                                                                                    text={t(
                                                                                                        'planning.constraintDateTooltip',
                                                                                                    )}
                                                                                                />
                                                                                            </span>
                                                                                            <div className="col-span-2">
                                                                                                <Input
                                                                                                    type="date"
                                                                                                    disabled={
                                                                                                        !permissions.canEdit
                                                                                                    }
                                                                                                    value={
                                                                                                        issue.constraint_date ??
                                                                                                        ''
                                                                                                    }
                                                                                                    onChange={(e) =>
                                                                                                        patchIssue({
                                                                                                            constraint_date:
                                                                                                                e.target
                                                                                                                    .value ||
                                                                                                                null,
                                                                                                        })
                                                                                                    }
                                                                                                    className="h-7 text-xs"
                                                                                                />
                                                                                            </div>
                                                                                        </div>
                                                                                    )}
                                                                                <div className="grid grid-cols-3 items-center gap-2">
                                                                                    <span className="inline-flex items-center gap-1 text-[var(--text-muted)]">
                                                                                        <span>
                                                                                            {t('planning.deadlineDate')}
                                                                                        </span>
                                                                                        <FieldHint
                                                                                            text={t(
                                                                                                'planning.deadlineDateTooltip',
                                                                                            )}
                                                                                        />
                                                                                    </span>
                                                                                    <div className="col-span-2">
                                                                                        <Input
                                                                                            type="date"
                                                                                            disabled={
                                                                                                !permissions.canEdit
                                                                                            }
                                                                                            value={
                                                                                                issue.deadline_date ??
                                                                                                ''
                                                                                            }
                                                                                            onChange={(e) =>
                                                                                                patchIssue({
                                                                                                    deadline_date:
                                                                                                        e.target
                                                                                                            .value ||
                                                                                                        null,
                                                                                                })
                                                                                            }
                                                                                            className="h-7 text-xs"
                                                                                        />
                                                                                    </div>
                                                                                </div>
                                                                                <div className="grid grid-cols-3 items-center gap-2">
                                                                                    <span className="inline-flex items-center gap-1 text-[var(--text-muted)]">
                                                                                        <span>
                                                                                            {t('planning.taskType')}
                                                                                        </span>
                                                                                        <FieldHint
                                                                                            text={t(
                                                                                                'planning.taskTypeTooltip',
                                                                                            )}
                                                                                        />
                                                                                    </span>
                                                                                    <div className="col-span-2">
                                                                                        <Select
                                                                                            disabled={
                                                                                                !permissions.canEdit
                                                                                            }
                                                                                            value={
                                                                                                issue.task_type ??
                                                                                                'fixed_units'
                                                                                            }
                                                                                            onValueChange={(val) =>
                                                                                                patchIssue({
                                                                                                    task_type: val,
                                                                                                })
                                                                                            }
                                                                                        >
                                                                                            <SelectTrigger className="h-7 text-xs">
                                                                                                <SelectValue />
                                                                                            </SelectTrigger>
                                                                                            <SelectContent>
                                                                                                <SelectItem value="fixed_units">
                                                                                                    {t(
                                                                                                        'planning.taskTypes.fixed_units',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                                <SelectItem value="fixed_duration">
                                                                                                    {t(
                                                                                                        'planning.taskTypes.fixed_duration',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                                <SelectItem value="fixed_work">
                                                                                                    {t(
                                                                                                        'planning.taskTypes.fixed_work',
                                                                                                    )}
                                                                                                </SelectItem>
                                                                                            </SelectContent>
                                                                                        </Select>
                                                                                    </div>
                                                                                </div>
                                                                                <div className="flex flex-wrap gap-3 pt-1">
                                                                                    <label className="flex items-center gap-1.5 text-[11px]">
                                                                                        <input
                                                                                            type="checkbox"
                                                                                            disabled={
                                                                                                !permissions.canEdit
                                                                                            }
                                                                                            checked={Boolean(
                                                                                                issue.is_milestone,
                                                                                            )}
                                                                                            onChange={(e) =>
                                                                                                patchIssue({
                                                                                                    is_milestone:
                                                                                                        e.target
                                                                                                            .checked,
                                                                                                })
                                                                                            }
                                                                                        />
                                                                                        <span>
                                                                                            {t(
                                                                                                'planning.milestoneTask',
                                                                                            )}
                                                                                        </span>
                                                                                        <FieldHint
                                                                                            text={t(
                                                                                                'planning.milestoneTaskTooltip',
                                                                                            )}
                                                                                        />
                                                                                    </label>
                                                                                    <label className="flex items-center gap-1.5 text-[11px]">
                                                                                        <input
                                                                                            type="checkbox"
                                                                                            disabled={
                                                                                                !permissions.canEdit
                                                                                            }
                                                                                            checked={Boolean(
                                                                                                issue.effort_driven,
                                                                                            )}
                                                                                            onChange={(e) =>
                                                                                                patchIssue({
                                                                                                    effort_driven:
                                                                                                        e.target
                                                                                                            .checked,
                                                                                                })
                                                                                            }
                                                                                        />
                                                                                        <span>
                                                                                            {t('planning.effortDriven')}
                                                                                        </span>
                                                                                        <FieldHint
                                                                                            text={t(
                                                                                                'planning.effortDrivenTooltip',
                                                                                            )}
                                                                                        />
                                                                                    </label>
                                                                                    <label className="flex items-center gap-1.5 text-[11px]">
                                                                                        <input
                                                                                            type="checkbox"
                                                                                            disabled={
                                                                                                !permissions.canEdit
                                                                                            }
                                                                                            checked={Boolean(
                                                                                                issue.is_inactive,
                                                                                            )}
                                                                                            onChange={(e) =>
                                                                                                patchIssue({
                                                                                                    is_inactive:
                                                                                                        e.target
                                                                                                            .checked,
                                                                                                })
                                                                                            }
                                                                                        />
                                                                                        <span>
                                                                                            {t('planning.inactiveTask')}
                                                                                        </span>
                                                                                        <FieldHint
                                                                                            text={t(
                                                                                                'planning.inactiveTaskTooltip',
                                                                                            )}
                                                                                        />
                                                                                    </label>
                                                                                </div>
                                                                            </div>
                                                                        )}
                                                                    </div>
                                                                </CardContent>
                                                            </Card>
                                                        )}
                                                    </SortableSidebarCard>
                                                );
                                            }

                                            if (cardId === 'development') {
                                                return (
                                                    <SortableSidebarCard
                                                        key="development"
                                                        id="development"
                                                        dragLabel={t('issues.detailsSidebar.dragToReorder')}
                                                    >
                                                        {(dragHandle) => (
                                                            <Card data-testid="dev-panel-card">
                                                                <CardContent className="p-3.5 text-xs">
                                                                    <DevPanel
                                                                        links={devLinks}
                                                                        canEdit={permissions.canEdit}
                                                                        defaultExpanded={
                                                                            devLinks.length +
                                                                                devPipelines.length +
                                                                                devDeployments.length >
                                                                            0
                                                                        }
                                                                        dragHandle={dragHandle}
                                                                        issueId={issue.id}
                                                                        issueKey={issue.key}
                                                                        issueSummary={issue.summary}
                                                                        isBug={issue.issue_type.slug === 'bug'}
                                                                        projectId={issue.project_id}
                                                                        gitlabMappings={gitlabMappings}
                                                                        pipelines={devPipelines}
                                                                        deployments={devDeployments}
                                                                        onUpdated={notifyInertiaMutated}
                                                                    />
                                                                </CardContent>
                                                            </Card>
                                                        )}
                                                    </SortableSidebarCard>
                                                );
                                            }

                                            if (cardId === 'automation') {
                                                return (
                                                    <SortableSidebarCard
                                                        key="automation"
                                                        id="automation"
                                                        dragLabel={t('issues.detailsSidebar.dragToReorder')}
                                                    >
                                                        {(dragHandle) => (
                                                            <Card data-testid="automation-panel-card">
                                                                <CardContent className="p-3.5 text-xs">
                                                                    <IssueAutomationPanel
                                                                        issue={issue}
                                                                        canAdminister={Boolean(
                                                                            permissions.canAdminister || canAccessAdmin,
                                                                        )}
                                                                        canCreateIssues={Boolean(
                                                                            permissions.canCreate ??
                                                                            permissions.canEdit,
                                                                        )}
                                                                        isOverlay={isOverlay}
                                                                        onClose={onClose}
                                                                        onUpdated={notifyInertiaMutated}
                                                                        dragHandle={dragHandle}
                                                                    />
                                                                </CardContent>
                                                            </Card>
                                                        )}
                                                    </SortableSidebarCard>
                                                );
                                            }

                                            if (cardId === 'time_tracking') {
                                                return (
                                                    <SortableSidebarCard
                                                        key="time_tracking"
                                                        id="time_tracking"
                                                        dragLabel={t('issues.detailsSidebar.dragToReorder')}
                                                    >
                                                        {(dragHandle) => (
                                                            <Card data-testid="time-tracking-card">
                                                                <CardContent className="space-y-2 p-3.5 text-xs">
                                                                    <div className="flex items-center justify-between gap-2">
                                                                        <button
                                                                            type="button"
                                                                            data-testid="time-tracking-toggle-btn"
                                                                            aria-expanded={timeTrackingExpanded}
                                                                            onClick={() =>
                                                                                setTimeTrackingExpanded((prev) => !prev)
                                                                            }
                                                                            className="inline-flex min-w-0 flex-1 cursor-pointer items-center gap-1.5 font-semibold text-[var(--text-secondary)] transition-colors hover:text-[var(--text-primary)]"
                                                                        >
                                                                            <Clock className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                                                            <span className="truncate">
                                                                                {t('issues.timeTracking')}
                                                                            </span>
                                                                            {timeTrackingExpanded ? (
                                                                                <ChevronDown className="size-3.5 shrink-0 text-[var(--text-muted)] print:hidden" />
                                                                            ) : (
                                                                                <ChevronRight className="size-3.5 shrink-0 text-[var(--text-muted)] print:hidden" />
                                                                            )}
                                                                        </button>
                                                                        <div className="flex shrink-0 items-center gap-1">
                                                                            {permissions.canWork && (
                                                                                <Button
                                                                                    type="button"
                                                                                    size="icon"
                                                                                    variant="ghost"
                                                                                    onClick={() => setWorklogOpen(true)}
                                                                                    data-testid="open-worklog-btn"
                                                                                    title={t('issues.logWork')}
                                                                                    aria-label={t('issues.logWork')}
                                                                                    className="size-6 text-[var(--accent-fg)] pointer-coarse:size-8"
                                                                                >
                                                                                    <Plus className="size-3.5" />
                                                                                </Button>
                                                                            )}
                                                                            {dragHandle}
                                                                        </div>
                                                                    </div>
                                                                    {timeTrackingExpanded && (
                                                                        <>
                                                                            <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                                                                <div
                                                                                    className="h-full bg-[var(--accent-primary)] transition-all"
                                                                                    style={{ width: `${spentPct}%` }}
                                                                                />
                                                                            </div>
                                                                            <div className="flex justify-between text-[11px] text-[var(--text-muted)]">
                                                                                <span>
                                                                                    {t('issues.timeSpent')}:{' '}
                                                                                    {formatMinutes(
                                                                                        issue.time_spent_minutes,
                                                                                    )}
                                                                                </span>
                                                                                <span>
                                                                                    {t('issues.remainingEstimate')}:{' '}
                                                                                    {formatMinutes(
                                                                                        issue.remaining_estimate_minutes,
                                                                                    )}
                                                                                </span>
                                                                            </div>
                                                                        </>
                                                                    )}
                                                                </CardContent>
                                                            </Card>
                                                        )}
                                                    </SortableSidebarCard>
                                                );
                                            }

                                            if (cardId === 'confluence') {
                                                if (confluenceLinks.length === 0 && confluenceInstances.length === 0) {
                                                    return null;
                                                }
                                                return (
                                                    <SortableSidebarCard
                                                        key="confluence"
                                                        id="confluence"
                                                        dragLabel={t('issues.detailsSidebar.dragToReorder')}
                                                    >
                                                        {(dragHandle) => (
                                                            <Card data-testid="confluence-panel-card">
                                                                <CardContent className="p-3.5 text-xs">
                                                                    <ConfluencePagesPanel
                                                                        issueId={issue.id}
                                                                        issueKey={issue.key}
                                                                        issueSummary={issue.summary}
                                                                        projectId={issue.project_id}
                                                                        links={confluenceLinks}
                                                                        instances={confluenceInstances}
                                                                        canEdit={permissions.canEdit}
                                                                        borderless
                                                                        dragHandle={dragHandle}
                                                                        onUpdated={notifyInertiaMutated}
                                                                    />
                                                                </CardContent>
                                                            </Card>
                                                        )}
                                                    </SortableSidebarCard>
                                                );
                                            }

                                            if (cardId === 'linked_docs') {
                                                return (
                                                    <SortableSidebarCard
                                                        key="linked_docs"
                                                        id="linked_docs"
                                                        dragLabel={t('issues.detailsSidebar.dragToReorder')}
                                                    >
                                                        {(dragHandle) => (
                                                            <Card data-testid="issue-linked-docs">
                                                                <CardContent className="space-y-2 p-3.5 text-xs">
                                                                    <div className="flex items-center justify-between gap-2">
                                                                        <button
                                                                            type="button"
                                                                            data-testid="linked-docs-toggle-btn"
                                                                            aria-expanded={linkedDocsExpanded}
                                                                            onClick={() =>
                                                                                setLinkedDocsExpanded((prev) => !prev)
                                                                            }
                                                                            className="flex min-w-0 flex-1 cursor-pointer items-center gap-1.5 font-semibold text-[var(--text-secondary)] transition-colors hover:text-[var(--text-primary)]"
                                                                        >
                                                                            <DocsIcon className="size-4 shrink-0" />
                                                                            <span className="truncate">
                                                                                {t('docs.issuePanel.title')} (
                                                                                {linkedDocs.length})
                                                                            </span>
                                                                            {linkedDocsExpanded ? (
                                                                                <ChevronDown className="size-3.5 shrink-0 text-[var(--text-muted)] print:hidden" />
                                                                            ) : (
                                                                                <ChevronRight className="size-3.5 shrink-0 text-[var(--text-muted)] print:hidden" />
                                                                            )}
                                                                        </button>
                                                                        {dragHandle}
                                                                    </div>
                                                                    {linkedDocsExpanded &&
                                                                        (linkedDocs.length === 0 ? (
                                                                            <p className="text-xs text-[var(--text-muted)]">
                                                                                {t('docs.issuePanel.empty')}
                                                                            </p>
                                                                        ) : (
                                                                            <ul className="space-y-1">
                                                                                {linkedDocs.map((doc) => (
                                                                                    <li key={doc.id}>
                                                                                        <Link
                                                                                            href={doc.url}
                                                                                            onClick={
                                                                                                isOverlay
                                                                                                    ? onClose
                                                                                                    : undefined
                                                                                            }
                                                                                            data-testid={`issue-linked-doc-${doc.id}`}
                                                                                            className="flex items-center gap-2 rounded-md px-1.5 py-1 text-xs text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                                                                                        >
                                                                                            <span className="flex w-4 shrink-0 justify-center">
                                                                                                {doc.icon_emoji ?? (
                                                                                                    <DocPageIcon className="size-4" />
                                                                                                )}
                                                                                            </span>
                                                                                            <span className="min-w-0 flex-1 truncate font-medium">
                                                                                                {doc.title ||
                                                                                                    t('docs.untitled')}
                                                                                            </span>
                                                                                            <span className="shrink-0 font-mono text-[10px] text-[var(--text-muted)]">
                                                                                                {doc.project_key ??
                                                                                                    t(
                                                                                                        'docs.scopeWorkspace',
                                                                                                    )}
                                                                                            </span>
                                                                                        </Link>
                                                                                    </li>
                                                                                ))}
                                                                            </ul>
                                                                        ))}
                                                                    {linkedDocsExpanded &&
                                                                        aiEnabled &&
                                                                        permissions.canEdit && (
                                                                            <IssueDocDraft issue={issue} />
                                                                        )}
                                                                </CardContent>
                                                            </Card>
                                                        )}
                                                    </SortableSidebarCard>
                                                );
                                            }

                                            return null;
                                        })}
                                    </div>
                                </SortableContext>
                            </DndContext>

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

                            {/* Relative Timestamps Footer */}
                            <div
                                data-testid="issue-timestamps-footer"
                                className="space-y-1 px-1 pt-0.5 text-[11px] text-[var(--text-muted)]"
                            >
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <p className="w-fit cursor-default">
                                            {t('issues.created')} {formatRelativeTime(issue.created_at, locale)}
                                        </p>
                                    </TooltipTrigger>
                                    <TooltipContent>
                                        {new Date(issue.created_at).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US')}
                                    </TooltipContent>
                                </Tooltip>
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <p className="w-fit cursor-default">
                                            {t('issues.updated')} {formatRelativeTime(issue.updated_at, locale)}
                                        </p>
                                    </TooltipTrigger>
                                    <TooltipContent>
                                        {new Date(issue.updated_at).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US')}
                                    </TooltipContent>
                                </Tooltip>
                                {issue.resolved_at && (
                                    <Tooltip>
                                        <TooltipTrigger asChild>
                                            <p className="w-fit cursor-default">
                                                {t('issues.resolved')} {formatRelativeTime(issue.resolved_at, locale)}
                                            </p>
                                        </TooltipTrigger>
                                        <TooltipContent>
                                            {new Date(issue.resolved_at).toLocaleString(
                                                locale === 'vi' ? 'vi-VN' : 'en-US',
                                            )}
                                        </TooltipContent>
                                    </Tooltip>
                                )}
                            </div>
                        </TooltipProvider>
                    </div>
                </div>
            </div>

            <WorklogModal
                issueId={issue.id}
                open={worklogOpen}
                onOpenChange={setWorklogOpen}
                onUpdated={notifyInertiaMutated}
            />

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

            <AddStatusModal
                issueId={issue.id}
                open={addStatusOpen}
                onOpenChange={setAddStatusOpen}
                statuses={metadata.statuses}
                onSaved={notifyInertiaMutated}
            />

            <EditStatusModal
                open={editStatusOpen}
                onOpenChange={setEditStatusOpen}
                statuses={metadata.statuses}
                initialStatusId={issue.status_id}
                onSaved={notifyInertiaMutated}
            />

            <ViewWorkflowModal
                issueId={issue.id}
                projectId={issue.project_id}
                issueType={issue.issue_type}
                currentStatus={issue.status}
                open={viewWorkflowOpen}
                onOpenChange={setViewWorkflowOpen}
            />

            <Dialog open={cloneOpen} onOpenChange={(open) => !cloneSubmitting && setCloneOpen(open)}>
                <DialogContent className="max-w-md" data-testid="clone-issue-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('issues.cloneDialogTitle', { key: issue.key })}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void submitClone(e)} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label htmlFor="detail-clone-summary">{t('issues.cloneSummaryLabel')}</Label>
                            <Input
                                id="detail-clone-summary"
                                value={cloneSummary}
                                onChange={(e) => setCloneSummary(e.target.value)}
                                maxLength={500}
                                required
                                autoFocus
                            />
                        </div>
                        <div className="space-y-2 text-xs">
                            {permissions.canLink && (
                                <label className="flex cursor-pointer items-center gap-2">
                                    <Checkbox
                                        checked={cloneLinkToSource}
                                        onCheckedChange={(checked) => setCloneLinkToSource(Boolean(checked))}
                                    />
                                    <span>{t('issues.cloneLinkToSource')}</span>
                                </label>
                            )}
                            {!isSubtask && subtasks.length > 0 && (
                                <label className="flex cursor-pointer items-center gap-2">
                                    <Checkbox
                                        checked={cloneIncludeSubtasks}
                                        onCheckedChange={(checked) => setCloneIncludeSubtasks(Boolean(checked))}
                                    />
                                    <span>{t('issues.cloneIncludeSubtasks')}</span>
                                </label>
                            )}
                            {permissions.canLink && (
                                <label className="flex cursor-pointer items-center gap-2">
                                    <Checkbox
                                        checked={cloneIncludeLinks}
                                        onCheckedChange={(checked) => setCloneIncludeLinks(Boolean(checked))}
                                    />
                                    <span>{t('issues.cloneIncludeLinks')}</span>
                                </label>
                            )}
                        </div>
                        {cloneError && (
                            <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                {cloneError}
                            </p>
                        )}
                        <div className="flex justify-end gap-2">
                            <Button
                                type="button"
                                variant="ghost"
                                disabled={cloneSubmitting}
                                onClick={() => setCloneOpen(false)}
                            >
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={cloneSubmitting} data-testid="clone-issue-submit">
                                {cloneSubmitting ? t('issues.cloning') : t('issues.cloneButton')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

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
