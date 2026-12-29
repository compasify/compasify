import {
    type CollisionDetection,
    closestCorners,
    DndContext,
    type DragEndEvent,
    DragOverlay,
    type DragStartEvent,
    KeyboardSensor,
    PointerSensor,
    pointerWithin,
    useDroppable,
    useSensor,
    useSensors,
} from '@dnd-kit/core';
import {
    SortableContext,
    sortableKeyboardCoordinates,
    useSortable,
    verticalListSortingStrategy,
} from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { Head, Link, router, usePage } from '@inertiajs/react';
import type { SharedPageProps } from '@/types/auth';
import { BoardToolbar } from '@/components/boards/BoardToolbar';
import { useInitialSharedFilters } from '@/hooks/useSharedFilters';
import { EMPTY_FILTERS, canQuickCreateInBucket, matchesFilters, hasAnyFilter } from '@/components/boards/boardView';
import {
    ArrowDown,
    ArrowUp,
    BookOpen,
    Calendar,
    ChevronDown,
    ChevronRight,
    Ellipsis,
    GripVertical,
    Layers,
    Play,
    Plus,
    Settings2,
    SlidersHorizontal,
    Tag,
    Trash2,
    Workflow,
} from 'lucide-react';
import { type MouseEvent, useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { ToolbarToggle } from '@/components/boards/ToolbarToggle';
import { matchesVersion, useVersionSelection } from '@/components/boards/VersionFilter';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { IssueMenuButton, type IssueMove } from '@/components/issues/IssueActionMenu';
import { IssuePreview, useIssueSelection } from '@/components/issues/ProjectIssuePreview';
import { useIssueActionMenu } from '@/components/issues/useIssueActionMenu';
import { PersonMenu } from '@/components/people/PersonSelect';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { useProjectIssuesChange } from '@/hooks/useProjectIssuesChange';
import { useProjectPreferences } from '@/hooks/useProjectPreferences';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { openIssueCreate } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';
import { childIssueTypeId, issueTypesForProject } from '@/lib/project-issue-types';
import type {
    BoardIssueDto,
    BoardMetadata,
    BoardPermissions,
    BoardQuickFilterDto,
    EpicBacklogProgressDto,
    SprintCompletionCountsDto,
    SprintDto,
} from '@/types/board';
import type { ConfluenceInstanceDto, ConfluenceSpaceMappingDto } from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';
import { getInitials } from '@/lib/utils';

function EpicDropRow({
    id,
    label,
    subtitle,
    color,
    progress,
    active,
    onClick,
}: {
    id: string;
    label: string;
    subtitle?: string;
    color?: string;
    progress?: { done: number; total: number; donePoints: number; totalPoints: number };
    active: boolean;
    onClick: () => void;
}) {
    const { t } = useTranslation();
    const { setNodeRef, isOver } = useDroppable({ id, disabled: id === 'all-epics' || id === 'all-versions' });
    const pct = progress && progress.total > 0 ? Math.round((progress.done / progress.total) * 100) : 0;

    return (
        <div
            ref={setNodeRef}
            onClick={onClick}
            data-testid={`epic-filter-${id}`}
            className={`rounded-lg border p-2.5 text-left transition-colors cursor-pointer ${
                isOver
                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                    : active
                      ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                      : 'border-transparent hover:bg-[var(--bg-hover)]'
            }`}
        >
            <div className="flex items-center gap-2">
                {color && <span className="h-2.5 w-2.5 shrink-0 rounded-sm" style={{ backgroundColor: color }} />}
                <span className="truncate text-xs font-semibold text-[var(--text-primary)]">{label}</span>
            </div>
            {subtitle && <p className="mt-0.5 truncate text-[11px] font-mono text-[var(--text-muted)]">{subtitle}</p>}
            {progress && (
                <div className="mt-2 space-y-1">
                    <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                        <div className="h-full bg-[#1F845A] transition-all" style={{ width: `${pct}%` }} />
                    </div>
                    <div className="flex justify-between text-[10px] text-[var(--text-muted)]">
                        <span>
                            {progress.done}/{progress.total}
                        </span>
                        <span>
                            {progress.donePoints}/{progress.totalPoints} {t('ui.ptsSuffix')}
                        </span>
                    </div>
                </div>
            )}
        </div>
    );
}

type BulkSelection = {
    ids: Set<number>;
    busy: boolean;
    toggle: (rows: BoardIssueDto[], checked: boolean) => void;
};

function PriorityOptions({ priorities }: Pick<BoardMetadata, 'priorities'>) {
    return (
        <SelectContent>
            {priorities.map((p) => (
                <SelectItem key={p.id} value={String(p.id)}>
                    <span className="inline-flex items-center gap-1.5">
                        <PriorityIcon slug={p.slug} color={p.color} size={12} />
                        <span>{p.name}</span>
                    </span>
                </SelectItem>
            ))}
        </SelectContent>
    );
}

function BacklogIssueRow({
    issue,
    selection,
    canSelect,
    canDrag,
    canEdit,
    canAssign,
    metadata,
    onSelect,
    onOpenMenu,
    onPatch,
}: {
    issue: BoardIssueDto;
    selection: BulkSelection;
    canSelect: boolean;
    canDrag: boolean;
    canEdit: boolean;
    canAssign: boolean;
    metadata: BoardMetadata;
    onSelect: () => void;
    onOpenMenu: (event: MouseEvent<HTMLElement>) => void;
    onPatch: (payload: Record<string, unknown>) => void;
}) {
    const { t } = useTranslation();
    const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
        id: `issue-${issue.id}`,
        data: { issue },
        disabled: !canDrag,
    });
    const checked = canSelect && selection.ids.has(issue.id);
    const style = {
        transform: CSS.Transform.toString(transform),
        transition,
        opacity: isDragging ? 0.45 : 1,
        paddingBlock: 'var(--density-row-py)',
    };

    return (
        <div
            ref={setNodeRef}
            style={style}
            onContextMenu={onOpenMenu}
            data-issue-menu-row=""
            data-testid={`backlog-row-${issue.key}`}
            className={`flex items-center gap-2 border-b border-[var(--border-subtle)] px-3 text-xs last:border-b-0 data-[menu-open]:bg-[var(--accent-subtle)] ${
                checked ? 'bg-[var(--accent-subtle)]' : 'bg-[var(--bg-canvas)] hover:bg-[var(--bg-surface)]'
            }`}
        >
            {canSelect && (
                <Checkbox
                    aria-label={t('ui.selectIssue', { key: issue.key })}
                    checked={checked}
                    disabled={selection.busy}
                    onCheckedChange={(value) => selection.toggle([issue], value === true)}
                />
            )}
            {canDrag && (
                <button
                    type="button"
                    {...attributes}
                    {...listeners}
                    className="cursor-grab text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    aria-label={t('ui.dragToReorder')}
                    title={t('ui.dragToReorder')}
                >
                    <GripVertical className="h-3.5 w-3.5" />
                </button>
            )}

            <IssueTypeIcon
                slug={issue.issue_type.slug}
                icon={issue.issue_type.icon}
                color={issue.issue_type.color}
                size={14}
                title={issue.issue_type.name}
            />
            <button
                type="button"
                onClick={onSelect}
                className="font-mono font-semibold text-[var(--accent-fg)] hover:underline shrink-0 cursor-pointer"
            >
                {issue.key}
            </button>

            <button
                type="button"
                onClick={onSelect}
                className="min-w-0 flex-1 truncate text-left font-medium text-[var(--text-primary)] hover:underline cursor-pointer"
            >
                {issue.summary}
            </button>

            {issue.epic && (
                <span
                    className="hidden sm:inline-flex shrink-0 rounded px-1.5 py-0.5 text-[10px] font-semibold text-white"
                    style={{ backgroundColor: issue.epic.color || '#904EE2' }}
                >
                    {issue.epic.key}
                </span>
            )}

            {issue.fix_versions.length > 0 && (
                <span className="hidden md:inline-flex shrink-0 items-center gap-1">
                    {issue.fix_versions.slice(0, 2).map((v) => (
                        <Badge key={v.id} variant="outline" className="px-1.5 py-0 text-[10px]">
                            {v.name}
                        </Badge>
                    ))}
                </span>
            )}

            <StatusBadge name={issue.status.name} category={issue.status.category} className="text-[10px] shrink-0" />

            <Select
                disabled={!canEdit || (checked && selection.busy)}
                value={String(issue.priority_id)}
                onValueChange={(v) => onPatch({ priority_id: Number(v) })}
            >
                <SelectTrigger className="h-7 w-28 text-[11px] shrink-0">
                    <SelectValue />
                </SelectTrigger>
                <PriorityOptions priorities={metadata.priorities} />
            </Select>

            <Input
                type="number"
                step="0.5"
                min="0"
                disabled={!canEdit}
                defaultValue={issue.story_points ?? ''}
                onBlur={(e) => {
                    const val = e.target.value.trim();
                    const next = val ? Number(val) : null;
                    if (next !== issue.story_points) {
                        onPatch({ story_points: next });
                    }
                }}
                placeholder="-"
                className="h-7 w-14 text-center text-[11px] shrink-0"
                title={t('issues.storyPoints')}
            />

            <PersonMenu
                people={metadata.users}
                value={issue.assignee_id ? String(issue.assignee_id) : 'unassigned'}
                align="end"
                extraOptions={[{ value: 'unassigned', label: t('globalCreate.unassigned') }]}
                onSelect={(_, person) => onPatch({ assignee_id: person?.id ?? null })}
            >
                <button
                    type="button"
                    disabled={!canAssign}
                    aria-label={`${issue.key} ${t('issues.assignee')}`}
                    className="flex h-7 w-28 shrink-0 cursor-pointer items-center justify-between gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] px-3 text-left text-[11px] text-[var(--text-primary)] transition-colors hover:border-[var(--border-strong)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50"
                >
                    <div className="flex min-w-0 items-center gap-1">
                        {issue.assignee && (
                            <Avatar className="h-4 w-4">
                                {issue.assignee.avatar_url && <AvatarImage src={issue.assignee.avatar_url} />}
                                <AvatarFallback className="text-[8px]">
                                    {getInitials(issue.assignee.name)}
                                </AvatarFallback>
                            </Avatar>
                        )}
                        <span className="truncate">{issue.assignee?.name ?? t('globalCreate.unassigned')}</span>
                    </div>
                    <ChevronDown className="size-4 shrink-0 text-[var(--text-muted)]" />
                </button>
            </PersonMenu>

            <IssueMenuButton issueKey={issue.key} data-testid={`backlog-row-menu-${issue.key}`} onOpen={onOpenMenu} />
        </div>
    );
}

function SprintContainer({
    droppableId,
    title,
    sprint,
    issues,
    selection,
    canSelect,
    canDrag,
    canEdit,
    canAssign,
    canManageSprints,
    canCreate,
    metadata,
    onSelectIssue,
    onOpenMenu,
    onPatchIssue,
    onQuickCreate,
    onStartSprint,
    onCompleteSprint,
    onCreateRetroPage,
    onEditSprint,
    onDeleteSprint,
    onMoveSprintUp,
    onMoveSprintDown,
}: {
    droppableId: string;
    title: string;
    sprint: SprintDto | null;
    issues: BoardIssueDto[];
    selection: BulkSelection;
    canSelect: boolean;
    canDrag: boolean;
    canEdit: boolean;
    canAssign: boolean;
    canManageSprints: boolean;
    canCreate: boolean;
    metadata: BoardMetadata;
    onSelectIssue: (issue: BoardIssueDto) => void;
    onOpenMenu: (event: MouseEvent<HTMLElement>, issue: BoardIssueDto, listed: BoardIssueDto[]) => void;
    onPatchIssue: (issueId: number, payload: Record<string, unknown>) => void;
    onQuickCreate: (sprintId: number | null, summary: string, onCreated: () => void, onFinished: () => void) => void;
    onStartSprint?: (s: SprintDto) => void;
    onCompleteSprint?: (s: SprintDto) => void;
    onCreateRetroPage?: (s: SprintDto) => void;
    onEditSprint?: (s: SprintDto) => void;
    onDeleteSprint?: (s: SprintDto) => void;
    onMoveSprintUp?: (s: SprintDto) => void;
    onMoveSprintDown?: (s: SprintDto) => void;
}) {
    const { t } = useTranslation();
    const { setNodeRef, isOver } = useDroppable({ id: droppableId });
    const [collapsed, setCollapsed] = useState(false);
    const [creating, setCreating] = useState(false);
    const [newSummary, setNewSummary] = useState('');
    const [submittingIssue, setSubmittingIssue] = useState(false);

    const totalPoints = issues.reduce((acc, i) => acc + (i.story_points ?? 0), 0);
    const selectedCount = issues.filter((issue) => selection.ids.has(issue.id)).length;

    return (
        <div
            data-testid={sprint ? `sprint-container-${sprint.id}` : 'backlog-container'}
            className={`rounded-xl border transition-colors ${
                isOver
                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/20'
                    : 'border-[var(--border-default)] bg-[var(--bg-surface)]'
            }`}
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-default)] px-4 py-2.5">
                <div className="flex items-center gap-2 min-w-0">
                    {canSelect && issues.length > 0 && (
                        <Checkbox
                            className="-ml-1"
                            aria-label={`${title}: ${t('views.table.selectMatching')}`}
                            checked={selectedCount === issues.length || (selectedCount > 0 && 'indeterminate')}
                            disabled={selection.busy}
                            onCheckedChange={(value) => selection.toggle(issues, value === true)}
                        />
                    )}
                    <button
                        type="button"
                        aria-label={`${title} (${t('agile.backlog.issuesCount', { count: issues.length })})`}
                        aria-expanded={!collapsed}
                        onClick={() => setCollapsed((c) => !c)}
                        className="text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                        {collapsed ? <ChevronRight className="h-4 w-4" /> : <ChevronDown className="h-4 w-4" />}
                    </button>
                    <h3 className="text-sm font-bold text-[var(--text-primary)]">{title}</h3>
                    {sprint?.state === 'active' && <Badge variant="success">{t('agile.backlog.activeBadge')}</Badge>}
                    {sprint?.state === 'future' && <Badge variant="outline">{t('agile.backlog.futureBadge')}</Badge>}
                    <span className="text-xs text-[var(--text-muted)]">
                        ({t('agile.backlog.issuesCount', { count: issues.length })} ·{' '}
                        {t('agile.backlog.pointsTotal', { pts: totalPoints })})
                    </span>
                </div>

                <div className="flex items-center gap-1.5">
                    {sprint && sprint.start_date && sprint.end_date && (
                        <span className="hidden md:inline-flex items-center gap-1 text-[11px] text-[var(--text-muted)] mr-2">
                            <Calendar className="h-3 w-3" />
                            <span>
                                {sprint.start_date.slice(0, 10)} → {sprint.end_date.slice(0, 10)}
                            </span>
                        </span>
                    )}
                    {sprint && canManageSprints && (
                        <>
                            {sprint.state === 'future' && onStartSprint && (
                                <Button
                                    type="button"
                                    size="sm"
                                    onClick={() => onStartSprint(sprint)}
                                    data-testid={`start-sprint-btn-${sprint.id}`}
                                    className="h-7 gap-1 text-xs"
                                >
                                    <Play className="h-3 w-3" />
                                    <span>{t('agile.backlog.startSprint')}</span>
                                </Button>
                            )}
                            {sprint.state === 'active' && onCompleteSprint && (
                                <Button
                                    type="button"
                                    size="sm"
                                    onClick={() => onCompleteSprint(sprint)}
                                    data-testid={`complete-sprint-btn-${sprint.id}`}
                                    className="h-7 text-xs"
                                >
                                    {t('agile.backlog.completeSprint')}
                                </Button>
                            )}
                            {onCreateRetroPage && (
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => onCreateRetroPage(sprint)}
                                    data-testid={`sprint-retro-btn-${sprint.id}`}
                                    className="h-7 gap-1 text-xs"
                                >
                                    <BookOpen className="h-3 w-3" />
                                    <span>{t('enterpriseIntegrations.confluence.createRetroPage')}</span>
                                </Button>
                            )}
                            {sprint.state === 'future' && onMoveSprintUp && (
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="ghost"
                                    onClick={() => onMoveSprintUp(sprint)}
                                    aria-label={t('agile.backlog.moveSprintUp')}
                                    title={t('agile.backlog.moveSprintUp')}
                                    className="h-7 w-7"
                                >
                                    <ArrowUp className="h-3.5 w-3.5" />
                                </Button>
                            )}
                            {sprint.state === 'future' && onMoveSprintDown && (
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="ghost"
                                    onClick={() => onMoveSprintDown(sprint)}
                                    aria-label={t('agile.backlog.moveSprintDown')}
                                    title={t('agile.backlog.moveSprintDown')}
                                    className="h-7 w-7"
                                >
                                    <ArrowDown className="h-3.5 w-3.5" />
                                </Button>
                            )}
                            {onEditSprint && (
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => onEditSprint(sprint)}
                                    className="h-7 text-xs"
                                >
                                    {t('common.edit')}
                                </Button>
                            )}
                            {sprint.state !== 'active' && onDeleteSprint && (
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="ghost"
                                    onClick={() => onDeleteSprint(sprint)}
                                    aria-label={t('common.delete')}
                                    title={t('common.delete')}
                                    className="h-7 w-7 text-[var(--danger-fg)]"
                                >
                                    <Trash2 className="h-3.5 w-3.5" />
                                </Button>
                            )}
                        </>
                    )}
                </div>
            </div>

            {sprint?.goal && !collapsed && (
                <div className="border-b border-[var(--border-subtle)] bg-[var(--bg-subtle)]/40 px-4 py-1.5 text-xs text-[var(--text-muted)]">
                    {sprint.goal}
                </div>
            )}

            {!collapsed && (
                <div ref={setNodeRef} className="min-h-[48px]">
                    <SortableContext items={issues.map((i) => `issue-${i.id}`)} strategy={verticalListSortingStrategy}>
                        {issues.length === 0 ? (
                            <EmptyState variant="backlog" className="my-2 border-0 py-6" />
                        ) : (
                            <div>
                                {issues.map((iss) => (
                                    <BacklogIssueRow
                                        key={iss.id}
                                        issue={iss}
                                        selection={selection}
                                        canSelect={canSelect}
                                        canDrag={canDrag}
                                        canEdit={canEdit}
                                        canAssign={canAssign}
                                        metadata={metadata}
                                        onSelect={() => onSelectIssue(iss)}
                                        onOpenMenu={(event) => onOpenMenu(event, iss, issues)}
                                        onPatch={(payload) => onPatchIssue(iss.id, payload)}
                                    />
                                ))}
                            </div>
                        )}
                    </SortableContext>

                    {canCreate && (
                        <div className="border-t border-[var(--border-subtle)] px-3 py-2">
                            {creating ? (
                                <form
                                    onSubmit={(e) => {
                                        e.preventDefault();
                                        if (!newSummary.trim() || submittingIssue) return;
                                        setSubmittingIssue(true);
                                        onQuickCreate(
                                            sprint?.id ?? null,
                                            newSummary.trim(),
                                            () => {
                                                setNewSummary('');
                                                setCreating(false);
                                            },
                                            () => setSubmittingIssue(false),
                                        );
                                    }}
                                    className="flex items-center gap-2"
                                >
                                    <Input
                                        value={newSummary}
                                        disabled={submittingIssue}
                                        onChange={(e) => setNewSummary(e.target.value)}
                                        placeholder={t('agile.backlog.quickCreatePlaceholder')}
                                        className="h-8 text-xs"
                                        autoFocus
                                    />
                                    <Button type="submit" size="sm" className="h-8 text-xs" disabled={submittingIssue}>
                                        {t('common.create')}
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        onClick={() => setCreating(false)}
                                        className="h-8 text-xs"
                                    >
                                        {t('common.cancel')}
                                    </Button>
                                </form>
                            ) : (
                                <button
                                    type="button"
                                    onClick={() => setCreating(true)}
                                    className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                                >
                                    <Plus className="h-3.5 w-3.5" />
                                    <span>{t('projects.createIssue')}</span>
                                </button>
                            )}
                        </div>
                    )}
                </div>
            )}
        </div>
    );
}

interface BacklogProps {
    project: Project;
    sprints: SprintDto[];
    sprintCounts?: Record<number, SprintCompletionCountsDto>;
    epics: EpicBacklogProgressDto[];
    issues: BoardIssueDto[];
    permissions: BoardPermissions;
    metadata: BoardMetadata;
    quickFilters?: BoardQuickFilterDto[];
    activeQuickFilterIds?: number[];
    cqlQuery?: string;
    cqlError?: string | null;
    creationTypes?: BoardMetadata['issueTypes'];
    confluenceInstances?: ConfluenceInstanceDto[];
    confluenceSpaceMappings?: ConfluenceSpaceMappingDto[];
}

export default function ProjectBacklog(props: BacklogProps) {
    return <BacklogView key={props.project.id} {...props} />;
}

function BacklogView({
    project,
    sprints,
    sprintCounts = {},
    epics,
    issues: initialIssues,
    permissions,
    metadata,
    quickFilters = [],
    activeQuickFilterIds = [],
    cqlQuery = '',
    cqlError = null,
    creationTypes = [],
    confluenceInstances = [],
    confluenceSpaceMappings = [],
}: BacklogProps) {
    const { t } = useTranslation();
    const [issues, setIssues] = useState<BoardIssueDto[]>(initialIssues);
    const [activeIssue, setActiveIssue] = useState<BoardIssueDto | null>(null);
    const [dragCount, setDragCount] = useState(0);
    const [epicPanelOpen, setEpicPanelOpen] = useState(false);
    const [versionPanelOpen, setVersionPanelOpen] = useState(false);
    const [addingVersion, setAddingVersion] = useState(false);
    const [newVersionName, setNewVersionName] = useState('');
    const [bulkIds, setBulkIds] = useState(new Set<number>());
    const [bulkPriority, setBulkPriority] = useState('');
    const [bulkDestination, setBulkDestination] = useState('');
    const [bulkBusy, setBulkBusy] = useState(false);
    const { preferences, save } = useProjectPreferences(project.id);
    const [savedVersion, changeVersion] = useVersionSelection(preferences.backlogVersion ?? 'all', (backlogVersion) =>
        save({ backlogVersion }),
    );
    const version =
        typeof savedVersion === 'number' && !metadata.versions.some((v) => v.id === savedVersion)
            ? 'all'
            : savedVersion;
    const storyType =
        creationTypes.find((type) => type.slug === 'story' && type.hierarchy_level === 1) ??
        creationTypes.find((type) => type.hierarchy_level === 1);
    const epicType =
        creationTypes.find((type) => type.slug === 'epic' && type.hierarchy_level >= 2) ??
        creationTypes.find((type) => type.hierarchy_level >= 2);
    const shared = useInitialSharedFilters(project.id);
    const [filters, setFilters] = useState({ ...EMPTY_FILTERS, ...shared });
    const currentUserId = usePage<SharedPageProps>().props.auth?.user?.id;
    const selectedEpicFilter =
        filters.epicIds.length === 0 ? 'all' : filters.epicIds.length === 1 ? filters.epicIds[0] : null;
    const setSelectedEpicFilter = (id: 'all' | 'none' | number) =>
        setFilters({ ...filters, epicIds: id === 'all' ? [] : [id] });
    const {
        mode: issueMode,
        selectedIssue,
        initialAction,
        setSelectedIssue,
        selectIssue,
        setModeOverride,
    } = useIssueSelection(project.id);

    const [startTarget, setStartTarget] = useState<SprintDto | null>(null);
    const [editTarget, setEditTarget] = useState<SprintDto | null>(null);
    const [sprintName, setSprintName] = useState('');
    const [sprintGoal, setSprintGoal] = useState('');
    const [sprintStartDate, setSprintStartDate] = useState('');
    const [sprintEndDate, setSprintEndDate] = useState('');

    const [completeTarget, setCompleteTarget] = useState<SprintDto | null>(null);
    const [rolloverSprintId, setRolloverSprintId] = useState<string>('backlog');

    const [retroTarget, setRetroTarget] = useState<SprintDto | null>(null);
    const [retroInstanceId, setRetroInstanceId] = useState(
        confluenceSpaceMappings[0]?.confluence_instance_id
            ? String(confluenceSpaceMappings[0].confluence_instance_id)
            : confluenceInstances[0]?.id
              ? String(confluenceInstances[0].id)
              : '',
    );
    const [retroSpaceKey, setRetroSpaceKey] = useState(confluenceSpaceMappings[0]?.space_key ?? '');
    const [retroTitle, setRetroTitle] = useState('');
    const [retroSubmitting, setRetroSubmitting] = useState(false);
    const [retroError, setRetroError] = useState<string | null>(null);

    const [newEpicSummary, setNewEpicSummary] = useState('');
    const [addingEpic, setAddingEpic] = useState(false);

    useEffect(() => {
        setIssues(initialIssues);
    }, [initialIssues]);

    useProjectIssuesChange(project.id, () => {
        router.reload({ only: ['sprints', 'sprintCounts', 'epics', 'issues'] });
    });

    const sensors = useSensors(
        useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
        useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
    );

    const backlogCollisionDetection: CollisionDetection = (args) => {
        const pointerHits = pointerWithin(args);
        const epicHits = pointerHits.filter((c) => {
            const id = String(c.id);
            return id === 'epic-none' || id.startsWith('epic-');
        });
        if (epicHits.length > 0) {
            return epicHits;
        }
        const issueHits = pointerHits.filter((hit) => String(hit.id).startsWith('issue-'));
        if (issueHits.length > 0) return issueHits;
        return pointerHits.length > 0 ? pointerHits : closestCorners(args);
    };

    const filteredIssues = useMemo(
        () => issues.filter((issue) => matchesFilters(issue, filters) && matchesVersion(issue, version)),
        [issues, filters, version],
    );
    const backlogPreviewItems = useMemo(() => {
        const ordered: { id: number; fullUrl: string }[] = [];
        const seen = new Set<number>();
        const push = (list: typeof filteredIssues) => {
            for (const issue of list) {
                if (seen.has(issue.id)) continue;
                seen.add(issue.id);
                ordered.push({ id: issue.id, fullUrl: `/browse/${issue.key}` });
            }
        };
        for (const sp of sprints) push(filteredIssues.filter((i) => i.sprint_id === sp.id));
        push(filteredIssues.filter((i) => i.sprint_id === null));
        return ordered;
    }, [filteredIssues, sprints]);

    const selectedIds = useMemo(() => {
        const sprintIds = new Set(sprints.map((sprint) => sprint.id));
        return filteredIssues
            .filter((issue) => bulkIds.has(issue.id) && (issue.sprint_id === null || sprintIds.has(issue.sprint_id)))
            .map((issue) => issue.id);
    }, [bulkIds, filteredIssues, sprints]);

    useEffect(() => {
        if (bulkIds.size !== selectedIds.length) setBulkIds(new Set(selectedIds));
        if (!selectedIds.length) setBulkPriority('');
    }, [bulkIds, selectedIds]);

    const selection: BulkSelection = {
        ids: bulkIds,
        busy: bulkBusy,
        toggle: (rows, checked) => {
            if ((!permissions.canEdit && !permissions.canManageSprints) || bulkBusy) return;
            setBulkIds((previous) => {
                const next = new Set(previous);
                for (const row of rows) {
                    if (checked) next.add(row.id);
                    else next.delete(row.id);
                }
                return next;
            });
        },
    };

    const applyBulkPriority = async () => {
        const priority = metadata.priorities.find((p) => String(p.id) === bulkPriority);
        if (!permissions.canEdit || bulkBusy || !priority || !selectedIds.length) return;
        setBulkBusy(true);
        try {
            const response = await fetch('/issues/bulk', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    operation: 'edit',
                    issue_ids: selectedIds,
                    edit: { priority_id: priority.id },
                }),
            });
            const result = await response.json();
            if (!response.ok || !Array.isArray(result.succeeded_ids)) {
                toast.error(result.error ?? result.message ?? t('views.table.cellUpdateFailed'));
                return;
            }
            const updated = new Set<number>(result.succeeded_ids);
            const failed = selectedIds.filter((id) => !updated.has(id));
            setIssues((rows) =>
                rows.map((row) => (updated.has(row.id) ? { ...row, priority_id: priority.id, priority } : row)),
            );
            setBulkIds(new Set(failed));
            const summary = t('search.bulk.resultSummary', {
                ok: selectedIds.length - failed.length,
                total: selectedIds.length,
                failed: failed.length,
            });
            if (failed.length) {
                const first = result.failed?.[0];
                toast.error(summary, { description: first ? `${first.key}: ${first.error}` : undefined });
            } else {
                toast.success(summary);
            }
        } catch {
            toast.error(t('views.table.cellUpdateFailed'));
        } finally {
            setBulkBusy(false);
        }
    };

    const futureSprints = useMemo(() => sprints.filter((s) => s.state === 'future'), [sprints]);

    const openSprintModal = (s: SprintDto, mode: 'start' | 'edit') => {
        setSprintName(s.name);
        setSprintGoal(s.goal ?? '');
        const today = new Date().toISOString().slice(0, 10);
        const twoWeeks = new Date(Date.now() + 14 * 86400 * 1000).toISOString().slice(0, 10);
        setSprintStartDate(s.start_date ? s.start_date.slice(0, 10) : today);
        setSprintEndDate(s.end_date ? s.end_date.slice(0, 10) : twoWeeks);
        if (mode === 'start') {
            setStartTarget(s);
        } else {
            setEditTarget(s);
        }
    };

    const createSprint = () => {
        router.post(`/projects/${project.id}/sprints`, {}, { preserveScroll: true });
    };

    const submitStartSprint = (e: React.FormEvent) => {
        e.preventDefault();
        if (!startTarget) return;
        router.post(
            `/sprints/${startTarget.id}/start`,
            {
                name: sprintName,
                goal: sprintGoal,
                start_date: sprintStartDate ? `${sprintStartDate}T00:00:00Z` : null,
                end_date: sprintEndDate ? `${sprintEndDate}T23:59:59Z` : null,
            },
            {
                preserveScroll: true,
                onSuccess: () => setStartTarget(null),
            },
        );
    };

    const submitEditSprint = (e: React.FormEvent) => {
        e.preventDefault();
        if (!editTarget) return;
        router.patch(
            `/sprints/${editTarget.id}`,
            {
                name: sprintName,
                goal: sprintGoal,
                start_date: sprintStartDate ? `${sprintStartDate}T00:00:00Z` : null,
                end_date: sprintEndDate ? `${sprintEndDate}T23:59:59Z` : null,
            },
            {
                preserveScroll: true,
                onSuccess: () => setEditTarget(null),
            },
        );
    };

    const submitCompleteSprint = (e: React.FormEvent) => {
        e.preventDefault();
        if (!completeTarget) return;
        router.post(
            `/sprints/${completeTarget.id}/complete`,
            {
                target_sprint_id: rolloverSprintId === 'backlog' ? null : Number(rolloverSprintId),
            },
            {
                preserveScroll: true,
                onSuccess: () => setCompleteTarget(null),
            },
        );
    };

    const handleQuickCreate = (
        sprintId: number | null,
        summary: string,
        onCreated: () => void,
        onFinished: () => void,
    ) => {
        if (!storyType || !canQuickCreateInBucket(permissions, sprintId)) {
            onFinished();
            return;
        }
        const draft = {
            issue_type_id: storyType.id,
            summary,
            sprint_id: sprintId,
            ...(typeof version === 'number' ? { fix_version_ids: [version] } : {}),
            redirect_back: true,
        };
        router.post(`/projects/${project.id}/issues`, draft, {
            preserveScroll: true,
            onSuccess: onCreated,
            onFinish: onFinished,
            onError: (errors) => {
                if (errors.custom_fields) openIssueCreate({ ...draft, projectId: project.id, onCreated });
                else toast.error(Object.values(errors).join(' '));
            },
        });
    };

    const handleCreateEpic = (e: React.FormEvent) => {
        e.preventDefault();
        if (!permissions.canCreate || !epicType || !newEpicSummary.trim()) return;
        const draft = { issue_type_id: epicType.id, summary: newEpicSummary.trim(), redirect_back: true };
        const onCreated = () => {
            setNewEpicSummary('');
            setAddingEpic(false);
        };
        router.post(`/projects/${project.id}/issues`, draft, {
            preserveScroll: true,
            onSuccess: onCreated,
            onError: (errors) => {
                if (errors.custom_fields) openIssueCreate({ ...draft, projectId: project.id, onCreated });
                else toast.error(Object.values(errors).join(' '));
            },
        });
    };

    const applyBacklogServerQuery = (nextQfIds: number[], nextCql: string) => {
        const params: Record<string, string> = {};
        if (nextQfIds.length > 0) params.qf = nextQfIds.join(',');
        if (nextCql.trim()) params.cql = nextCql.trim();
        router.get(`/projects/${project.id}/backlog`, params, {
            preserveState: true,
            preserveScroll: true,
        });
    };

    const toggleQuickFilter = (id: number) => {
        const next = activeQuickFilterIds.includes(id)
            ? activeQuickFilterIds.filter((x) => x !== id)
            : [...activeQuickFilterIds, id];
        applyBacklogServerQuery(next, cqlQuery);
    };

    const handleCreateVersion = (e: React.FormEvent) => {
        e.preventDefault();
        if (!newVersionName.trim()) return;
        router.post(
            `/projects/${project.id}/releases`,
            { name: newVersionName.trim() },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setNewVersionName('');
                    setAddingVersion(false);
                },
            },
        );
    };

    const moveFutureSprint = async (sprint: SprintDto, direction: 'up' | 'down') => {
        const idx = futureSprints.findIndex((s) => s.id === sprint.id);
        const swapIdx = direction === 'up' ? idx - 1 : idx + 1;
        if (idx < 0 || swapIdx < 0 || swapIdx >= futureSprints.length) return;
        const other = futureSprints[swapIdx];
        const posA = sprint.position;
        const posB = other.position === posA ? (direction === 'up' ? posA - 1 : posA + 1) : other.position;
        await fetch(`/sprints/${sprint.id}`, {
            method: 'PATCH',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ position: posB }),
        });
        await fetch(`/sprints/${other.id}`, {
            method: 'PATCH',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ position: posA }),
        });
        router.reload({ only: ['sprints'] });
    };

    const versionProgress = useMemo(() => {
        const stats = new Map<number, { total: number; done: number; totalPoints: number; donePoints: number }>();
        for (const iss of issues) {
            const pts = iss.story_points ?? 0;
            const isDone = iss.status.category === 'done';
            for (const v of iss.fix_versions) {
                const entry = stats.get(v.id) ?? { total: 0, done: 0, totalPoints: 0, donePoints: 0 };
                entry.total += 1;
                entry.totalPoints += pts;
                if (isDone) {
                    entry.done += 1;
                    entry.donePoints += pts;
                }
                stats.set(v.id, entry);
            }
        }
        return stats;
    }, [issues]);

    const patchIssue = (issueId: number, payload: Record<string, unknown>) => {
        router.patch(`/issues/${issueId}`, payload as never, { preserveScroll: true });
    };

    const handleDragStart = (event: DragStartEvent) => {
        const iss = event.active.data.current?.issue as BoardIssueDto | undefined;
        if (iss) {
            setActiveIssue(iss);
            setDragCount(selectedIds.includes(iss.id) ? selectedIds.length : 1);
        }
    };

    const handleDragEnd = async (event: DragEndEvent) => {
        setActiveIssue(null);
        const { active, over } = event;
        if (!over || bulkBusy) return;
        const dragged = issues.find((issue) => issue.id === active.data.current?.issue?.id);
        if (!dragged) return;

        const overId = String(over.id);

        const movingIds = selectedIds.includes(dragged.id) ? selectedIds : [dragged.id];
        if (overId === 'epic-none' || overId.startsWith('epic-')) {
            if (!permissions.canEdit) return;
            const nextEpicId = overId === 'epic-none' ? null : Number(overId.replace('epic-', ''));
            const targets = movingIds
                .map((id) => issues.find((i) => i.id === id))
                .filter((i): i is BoardIssueDto => i !== undefined && i.epic_id !== nextEpicId);
            if (!targets.length) return;
            if (targets.length === 1) {
                patchIssue(targets[0].id, { epic_id: nextEpicId });
            } else {
                setBulkBusy(true);
                try {
                    for (const iss of targets) {
                        await fetch(`/issues/${iss.id}`, {
                            method: 'PATCH',
                            headers: buildJsonHeaders(),
                            body: JSON.stringify({ epic_id: nextEpicId }),
                        });
                    }
                    router.reload({ only: ['issues', 'epics'], onFinish: () => setBulkBusy(false) });
                } catch {
                    toast.error(t('agile.board.requestFailed'));
                    setBulkBusy(false);
                }
            }
            return;
        }

        if (overId === 'version-none' || overId.startsWith('version-')) {
            if (!permissions.canEdit) return;
            const targetVersionId = overId === 'version-none' ? null : Number(overId.replace('version-', ''));
            const targets = movingIds
                .map((id) => issues.find((i) => i.id === id))
                .filter((i): i is BoardIssueDto => Boolean(i));
            if (!targets.length) return;
            setBulkBusy(true);
            try {
                for (const iss of targets) {
                    const currentIds = iss.fix_versions.map((v) => v.id);
                    const nextIds =
                        targetVersionId === null
                            ? []
                            : currentIds.includes(targetVersionId)
                              ? currentIds
                              : [...currentIds, targetVersionId];
                    await fetch(`/issues/${iss.id}`, {
                        method: 'PATCH',
                        headers: buildJsonHeaders(),
                        body: JSON.stringify({ fix_version_ids: nextIds }),
                    });
                }
                router.reload({ only: ['issues'], onFinish: () => setBulkBusy(false) });
            } catch {
                toast.error(t('agile.board.requestFailed'));
                setBulkBusy(false);
            }
            return;
        }

        let targetSprintId: number | null = dragged.sprint_id;
        let overIssue: BoardIssueDto | undefined;

        if (overId === 'sprint-backlog') {
            targetSprintId = null;
        } else if (overId.startsWith('sprint-')) {
            targetSprintId = Number(overId.replace('sprint-', ''));
        } else if (overId.startsWith('issue-')) {
            const oid = Number(overId.replace('issue-', ''));
            overIssue = issues.find((i) => i.id === oid);
            if (overIssue) {
                targetSprintId = overIssue.sprint_id;
            }
        } else return;
        const below = Boolean(
            overIssue && targetSprintId === dragged.sprint_id && issues.indexOf(overIssue) > issues.indexOf(dragged),
        );
        void moveIssues(dragged.id, movingIds, targetSprintId, overIssue, below);
    };

    async function moveIssues(
        anchor: number,
        movingIds: number[],
        targetSprintId: number | null,
        overIssue?: BoardIssueDto,
        below = false,
    ) {
        if (bulkBusy || !movingIds.length) return;
        const moving = new Set(movingIds);
        const movingIssues = issues.filter((i) => moving.has(i.id));
        if (overIssue && moving.has(overIssue.id)) return;
        if (
            movingIssues.some((i) =>
                i.sprint_id === targetSprintId ? !permissions.canEdit : !permissions.canManageSprints,
            )
        ) {
            toast.error(t('projectScheduling.moveDenied'));
            return;
        }
        if (movingIds.length > 100) {
            toast.error(t('projectScheduling.moveLimit'));
            return;
        }
        const bucketIssues = issues.filter((i) => !moving.has(i.id) && i.sprint_id === targetSprintId);
        let insertIdx = bucketIssues.length;
        if (overIssue) {
            const idx = bucketIssues.findIndex((i) => i.id === overIssue.id);
            if (idx >= 0) insertIdx = idx + (below ? 1 : 0);
        }

        const prevIssueId = insertIdx > 0 ? bucketIssues[insertIdx - 1].id : null;
        const nextIssueId = insertIdx < bucketIssues.length ? bucketIssues[insertIdx].id : null;

        setBulkBusy(true);
        try {
            const res = await fetch(`/issues/${anchor}/rank`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    target_sprint_id: targetSprintId,
                    prev_issue_id: prevIssueId,
                    next_issue_id: nextIssueId,
                    issue_ids: movingIds.length > 1 ? movingIds : undefined,
                }),
            });
            if (!res.ok) {
                const error = await res.json().catch(() => null);
                toast.error(error?.error ?? error?.message ?? t('agile.board.updateFailed'));
                setBulkBusy(false);
                return;
            }
            router.reload({ only: ['issues', 'epics', 'sprintCounts'], onFinish: () => setBulkBusy(false) });
        } catch {
            toast.error(t('agile.board.requestFailed'));
            setBulkBusy(false);
        }
    }

    /** `listed` is what the section shows, so up and down step over the neighbours on screen. */
    const moveInList = (issue: BoardIssueDto, listed: BoardIssueDto[], where: IssueMove) => {
        const index = listed.findIndex((i) => i.id === issue.id);
        const beside = {
            top: issues.find((i) => i.sprint_id === issue.sprint_id && i.id !== issue.id),
            up: listed[index - 1],
            down: listed[index + 1],
            bottom: undefined,
        }[where];
        void moveIssues(issue.id, [issue.id], issue.sprint_id, beside, where === 'down');
    };

    const { openMenu, menu: issueMenu } = useIssueActionMenu<BoardIssueDto>({
        projectId: project.id,
        permissions,
        options: { ...metadata, sprints },
        screenFields: metadata,
        currentUserId: currentUserId ?? null,
        childTypeFor: (issue) =>
            childIssueTypeId(issueTypesForProject([project], metadata.issueTypes, project.id), issue.issue_type),
        onChanged: () => router.reload({ only: ['issues', 'epics', 'sprintCounts'] }),
        onAction: (issue, action) => {
            switch (action.type) {
                case 'open':
                    selectIssue(issue);
                    return true;
                case 'detail':
                    selectIssue(issue, action.action);
                    return true;
                case 'move': {
                    const listed = filteredIssues.filter((i) => i.sprint_id === issue.sprint_id);
                    moveInList(issue, listed, action.where);
                    return true;
                }
                case 'sprint':
                    if (action.sprintId !== issue.sprint_id) void moveIssues(issue.id, [issue.id], action.sprintId);
                    return true;
                default:
                    return false;
            }
        },
    });

    const openIssueMenu = (event: MouseEvent<HTMLElement>, issue: BoardIssueDto, listed: BoardIssueDto[]) => {
        const index = listed.findIndex((i) => i.id === issue.id);
        const hasBefore = index > 0;
        const hasAfter = index < listed.length - 1;
        openMenu(event, issue, {
            moves: { top: hasBefore, up: hasBefore, down: hasAfter, bottom: hasAfter },
            boardHref: `/projects/${project.id}/board?q=${encodeURIComponent(issue.key)}`,
        });
    };

    const doneStatusIds = useMemo(
        () => new Set(metadata.statuses.filter((s) => s.category === 'done').map((s) => s.id)),
        [metadata.statuses],
    );
    const completeSprintCounts = completeTarget ? sprintCounts?.[completeTarget.id] : undefined;
    const completeTargetIssues = completeTarget ? issues.filter((i) => i.sprint_id === completeTarget.id) : [];
    const fallbackDoneCount = completeTargetIssues.filter((i) => doneStatusIds.has(i.status_id)).length;
    const completeDoneCount = completeSprintCounts ? completeSprintCounts.done_count : fallbackDoneCount;
    const completeIncompleteCount = completeSprintCounts
        ? completeSprintCounts.incomplete_count
        : completeTargetIssues.length - fallbackDoneCount;

    const selectedVersionLabel =
        version === 'all'
            ? undefined
            : version === 'none'
              ? t('agile.backlog.withoutVersion')
              : metadata.versions.find((v) => v.id === version)?.name;
    const canSelect = permissions.canEdit || permissions.canManageSprints;
    const canDrag = canSelect && !bulkBusy;

    return (
        <ProjectLayout project={project} wide tabs>
            <Head title={`${project.key} · ${t('agile.backlog.title')}`} />
            <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <BoardToolbar
                        projectId={project.id}
                        scope="backlog"
                        currentUserId={currentUserId}
                        issues={issues}
                        metadata={metadata}
                        filters={filters}
                        quickFilters={quickFilters}
                        collapseQuickFilters
                        activeQuickFilterIds={activeQuickFilterIds}
                        cqlQuery={cqlQuery}
                        cqlError={cqlError}
                        hasVersionFilter={version !== 'all'}
                        onFiltersChange={setFilters}
                        onToggleQuickFilter={toggleQuickFilter}
                        onApplyCql={(nextCql) => applyBacklogServerQuery(activeQuickFilterIds, nextCql)}
                        onClearAll={() => {
                            setFilters(EMPTY_FILTERS);
                            changeVersion('all');
                            if (activeQuickFilterIds.length > 0 || cqlQuery.trim()) {
                                applyBacklogServerQuery([], '');
                            }
                        }}
                    />
                    <div className="ml-auto flex items-center gap-2">
                        <ToolbarToggle
                            icon={Tag}
                            label={t('agile.releases.title')}
                            value={selectedVersionLabel}
                            active={versionPanelOpen}
                            aria-pressed={versionPanelOpen}
                            onClick={() => setVersionPanelOpen((o) => !o)}
                            data-testid="backlog-versions-toggle"
                        />
                        <ToolbarToggle
                            icon={Layers}
                            label={t('agile.backlog.epicsPanel')}
                            active={epicPanelOpen}
                            aria-pressed={epicPanelOpen}
                            onClick={() => setEpicPanelOpen((o) => !o)}
                            data-testid="backlog-epics-toggle"
                        />
                        {permissions.canManageSprints && (
                            <Button type="button" size="sm" onClick={createSprint} data-testid="create-sprint-btn">
                                <Plus className="h-4 w-4" />
                                <span>{t('agile.backlog.createSprint')}</span>
                            </Button>
                        )}
                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="outline"
                                    aria-label={t('agile.board.moreActions')}
                                    title={t('agile.board.moreActions')}
                                    data-testid="backlog-more-btn"
                                    className="size-8 shrink-0"
                                >
                                    <Ellipsis className="h-4 w-4" />
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end" className="w-56">
                                {permissions.canAdminister && (
                                    <DropdownMenuItem asChild>
                                        <Link href={`/projects/${project.id}/board/settings#board-quick-filters`}>
                                            <SlidersHorizontal className="h-4 w-4 text-[var(--text-muted)]" />
                                            {t('agile.board.manageQuickFilters')}
                                        </Link>
                                    </DropdownMenuItem>
                                )}
                                {permissions.canAdminister && (
                                    <DropdownMenuItem asChild>
                                        <Link href={`/projects/${project.id}/board/settings#board-columns`}>
                                            <Settings2 className="h-4 w-4 text-[var(--text-muted)]" />
                                            {t('agile.board.configureColumns')}
                                        </Link>
                                    </DropdownMenuItem>
                                )}
                                <DropdownMenuItem asChild>
                                    <Link href={`/organizations/workflows?project_id=${project.id}`}>
                                        <Workflow className="h-4 w-4 text-[var(--text-muted)]" />
                                        {t('agile.board.manageWorkflows')}
                                    </Link>
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </div>
                </div>

                {canSelect && selectedIds.length > 0 && (
                    <div className="sticky top-0 z-10 flex flex-wrap items-center gap-2 rounded-md bg-[var(--accent-subtle)] px-3 py-1.5 text-xs">
                        <span aria-live="polite" className="font-semibold text-[var(--accent-fg)]">
                            {t('search.navigator.selectedCount', { count: selectedIds.length })}
                        </span>
                        {permissions.canEdit && (
                            <>
                                <Select value={bulkPriority} onValueChange={setBulkPriority} disabled={bulkBusy}>
                                    <SelectTrigger
                                        className="h-7 w-36 text-xs"
                                        aria-label={t('search.bulk.setPriority')}
                                    >
                                        <SelectValue placeholder={t('search.bulk.setPriority')} />
                                    </SelectTrigger>
                                    <PriorityOptions priorities={metadata.priorities} />
                                </Select>
                                <Button
                                    type="button"
                                    size="sm"
                                    className="h-7 text-xs"
                                    disabled={bulkBusy || !bulkPriority}
                                    onClick={applyBulkPriority}
                                >
                                    {bulkBusy ? t('search.bulk.running') : t('common.save')}
                                </Button>
                            </>
                        )}
                        {permissions.canManageSprints && (
                            <>
                                <Select value={bulkDestination} onValueChange={setBulkDestination} disabled={bulkBusy}>
                                    <SelectTrigger
                                        className="h-7 w-40 text-xs"
                                        aria-label={t('projectScheduling.moveSelected')}
                                    >
                                        <SelectValue placeholder={t('projectScheduling.moveSelected')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="backlog">{t('agile.backlog.backlogSection')}</SelectItem>
                                        {sprints.map((sprint) => (
                                            <SelectItem key={sprint.id} value={String(sprint.id)}>
                                                {sprint.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    className="h-7 text-xs"
                                    disabled={bulkBusy || !bulkDestination}
                                    onClick={() => {
                                        void moveIssues(
                                            selectedIds[0],
                                            selectedIds,
                                            bulkDestination === 'backlog' ? null : Number(bulkDestination),
                                        );
                                    }}
                                >
                                    {t('projectScheduling.move')}
                                </Button>
                            </>
                        )}
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            className="h-7 text-xs"
                            disabled={bulkBusy}
                            onClick={() => setBulkIds(new Set())}
                        >
                            {t('search.navigator.clearBtn')}
                        </Button>
                    </div>
                )}
                {(hasAnyFilter(filters) || version !== 'all') && filteredIssues.length === 0 && (
                    <p role="status" className="text-sm text-[var(--text-muted)]">
                        {t('agile.board.noMatches')}
                    </p>
                )}
                {permissions.canCreate && !permissions.canManageSprints && sprints.length > 0 && (
                    <p className="text-xs text-[var(--text-muted)]">{t('agile.backlog.sprintQuickCreateDenied')}</p>
                )}
                <DndContext
                    sensors={sensors}
                    collisionDetection={backlogCollisionDetection}
                    onDragStart={handleDragStart}
                    onDragEnd={(e) => void handleDragEnd(e)}
                    onDragCancel={() => setActiveIssue(null)}
                >
                    <div className="flex flex-col lg:flex-row gap-5 items-start">
                        {versionPanelOpen && (
                            <aside
                                data-testid="versions-panel"
                                className="w-full lg:w-64 shrink-0 rounded-xl border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 space-y-2"
                            >
                                <div className="flex items-center justify-between px-1">
                                    <h2 className="text-xs font-bold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('agile.releases.title')}
                                    </h2>
                                    {permissions.canAdminister && (
                                        <button
                                            type="button"
                                            onClick={() => setAddingVersion((v) => !v)}
                                            className="text-xs text-[var(--accent-fg)] hover:underline cursor-pointer"
                                        >
                                            + {t('common.add')}
                                        </button>
                                    )}
                                </div>

                                {addingVersion && permissions.canAdminister && (
                                    <form onSubmit={handleCreateVersion} className="space-y-1.5 p-1">
                                        <Input
                                            value={newVersionName}
                                            onChange={(e) => setNewVersionName(e.target.value)}
                                            placeholder={t('agile.releases.versionName')}
                                            className="h-7 text-xs"
                                            required
                                        />
                                        <div className="flex justify-end gap-1">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                onClick={() => setAddingVersion(false)}
                                                className="h-6 px-2 text-[11px]"
                                            >
                                                {t('common.cancel')}
                                            </Button>
                                            <Button type="submit" size="sm" className="h-6 px-2 text-[11px]">
                                                {t('common.create')}
                                            </Button>
                                        </div>
                                    </form>
                                )}

                                <EpicDropRow
                                    id="all-versions"
                                    label={t('agile.backlog.allIssues')}
                                    active={version === 'all'}
                                    onClick={() => changeVersion('all')}
                                />
                                <EpicDropRow
                                    id="version-none"
                                    label={t('agile.backlog.withoutVersion')}
                                    active={version === 'none'}
                                    onClick={() => changeVersion('none')}
                                />

                                <div className="space-y-1.5 pt-1">
                                    {metadata.versions.map((ver) => {
                                        const st = versionProgress.get(ver.id) ?? {
                                            total: 0,
                                            done: 0,
                                            totalPoints: 0,
                                            donePoints: 0,
                                        };
                                        return (
                                            <EpicDropRow
                                                key={ver.id}
                                                id={`version-${ver.id}`}
                                                label={ver.name}
                                                subtitle={ver.release_date ?? undefined}
                                                progress={st}
                                                active={version === ver.id}
                                                onClick={() => changeVersion(ver.id)}
                                            />
                                        );
                                    })}
                                </div>
                                <p className="px-1 pt-1 text-[10px] text-[var(--text-muted)]">
                                    {t('agile.backlog.dragToAssignVersion')}
                                </p>
                            </aside>
                        )}

                        {epicPanelOpen && (
                            <aside
                                data-testid="epics-panel"
                                className="w-full lg:w-64 shrink-0 rounded-xl border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 space-y-2"
                            >
                                <div className="flex items-center justify-between px-1">
                                    <h2 className="text-xs font-bold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('agile.backlog.epicsPanel')}
                                    </h2>
                                    {permissions.canCreate && epicType && (
                                        <button
                                            type="button"
                                            onClick={() => setAddingEpic((a) => !a)}
                                            className="text-xs text-[var(--accent-fg)] hover:underline cursor-pointer"
                                        >
                                            + {t('common.add')}
                                        </button>
                                    )}
                                </div>

                                {addingEpic && permissions.canCreate && epicType && (
                                    <form onSubmit={handleCreateEpic} className="space-y-1.5 p-1">
                                        <Input
                                            value={newEpicSummary}
                                            onChange={(e) => setNewEpicSummary(e.target.value)}
                                            placeholder={t('ui.epicSummaryPlaceholder')}
                                            className="h-7 text-xs"
                                            required
                                        />
                                        <div className="flex justify-end gap-1">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                onClick={() => setAddingEpic(false)}
                                                className="h-6 px-2 text-[11px]"
                                            >
                                                {t('common.cancel')}
                                            </Button>
                                            <Button type="submit" size="sm" className="h-6 px-2 text-[11px]">
                                                {t('common.create')}
                                            </Button>
                                        </div>
                                    </form>
                                )}

                                <EpicDropRow
                                    id="all-epics"
                                    label={t('agile.backlog.allIssues')}
                                    active={selectedEpicFilter === 'all'}
                                    onClick={() => setSelectedEpicFilter('all')}
                                />
                                <EpicDropRow
                                    id="epic-none"
                                    label={t('agile.backlog.withoutEpic')}
                                    active={selectedEpicFilter === 'none'}
                                    onClick={() => setSelectedEpicFilter('none')}
                                />

                                <div className="space-y-1.5 pt-1">
                                    {epics.map((ep) => (
                                        <EpicDropRow
                                            key={ep.id}
                                            id={`epic-${ep.id}`}
                                            label={ep.summary}
                                            subtitle={ep.key}
                                            color={ep.color}
                                            progress={{
                                                done: ep.done_count,
                                                total: ep.total_count,
                                                donePoints: ep.done_points,
                                                totalPoints: ep.total_points,
                                            }}
                                            active={selectedEpicFilter === ep.id}
                                            onClick={() => setSelectedEpicFilter(ep.id)}
                                        />
                                    ))}
                                </div>
                                <p className="px-1 pt-1 text-[10px] text-[var(--text-muted)]">
                                    {t('agile.backlog.dragToAssignEpic')}
                                </p>
                            </aside>
                        )}

                        <div className="w-full min-w-0 flex-1 space-y-4 overflow-x-auto">
                            {sprints.map((sp) => {
                                const futureIdx =
                                    sp.state === 'future' ? futureSprints.findIndex((f) => f.id === sp.id) : -1;
                                return (
                                    <SprintContainer
                                        key={sp.id}
                                        droppableId={`sprint-${sp.id}`}
                                        title={sp.name}
                                        sprint={sp}
                                        issues={filteredIssues.filter((i) => i.sprint_id === sp.id)}
                                        selection={selection}
                                        canSelect={canSelect}
                                        canDrag={canDrag}
                                        canEdit={permissions.canEdit}
                                        canAssign={permissions.canAssign}
                                        canManageSprints={permissions.canManageSprints}
                                        canCreate={Boolean(storyType) && canQuickCreateInBucket(permissions, sp.id)}
                                        metadata={metadata}
                                        onSelectIssue={selectIssue}
                                        onOpenMenu={openIssueMenu}
                                        onPatchIssue={patchIssue}
                                        onQuickCreate={handleQuickCreate}
                                        onStartSprint={(s) => openSprintModal(s, 'start')}
                                        onCompleteSprint={(s) => {
                                            setRolloverSprintId(
                                                futureSprints[0]?.id ? String(futureSprints[0].id) : 'backlog',
                                            );
                                            setCompleteTarget(s);
                                        }}
                                        onCreateRetroPage={
                                            permissions.canManageSprints
                                                ? (s) => {
                                                      setRetroTitle(`${project.key} — ${s.name} Retrospective`);
                                                      setRetroError(null);
                                                      setRetroTarget(s);
                                                  }
                                                : undefined
                                        }
                                        onEditSprint={(s) => openSprintModal(s, 'edit')}
                                        onDeleteSprint={(s) =>
                                            router.delete(`/sprints/${s.id}`, { preserveScroll: true })
                                        }
                                        onMoveSprintUp={
                                            futureIdx > 0 ? (s) => void moveFutureSprint(s, 'up') : undefined
                                        }
                                        onMoveSprintDown={
                                            futureIdx >= 0 && futureIdx < futureSprints.length - 1
                                                ? (s) => void moveFutureSprint(s, 'down')
                                                : undefined
                                        }
                                    />
                                );
                            })}

                            <SprintContainer
                                droppableId="sprint-backlog"
                                title={t('agile.backlog.backlogSection')}
                                sprint={null}
                                issues={filteredIssues.filter((i) => i.sprint_id === null)}
                                selection={selection}
                                canSelect={canSelect}
                                canDrag={canDrag}
                                canEdit={permissions.canEdit}
                                canAssign={permissions.canAssign}
                                canManageSprints={permissions.canManageSprints}
                                canCreate={Boolean(storyType) && canQuickCreateInBucket(permissions, null)}
                                metadata={metadata}
                                onSelectIssue={selectIssue}
                                onOpenMenu={openIssueMenu}
                                onPatchIssue={patchIssue}
                                onQuickCreate={handleQuickCreate}
                            />
                        </div>
                    </div>

                    <DragOverlay>
                        {activeIssue ? (
                            <div className="rounded-md border border-[var(--accent-primary)] bg-[var(--bg-canvas)] px-3 py-2 text-xs shadow-lg">
                                {dragCount > 1 && (
                                    <Badge className="mr-2">
                                        {t('agile.backlog.issuesCount', { count: dragCount })}
                                    </Badge>
                                )}
                                <span className="font-mono font-semibold text-[var(--accent-fg)] mr-2">
                                    {activeIssue.key}
                                </span>
                                <span className="font-medium">{activeIssue.summary}</span>
                            </div>
                        ) : null}
                    </DragOverlay>
                </DndContext>
            </div>

            {issueMenu}

            {issueMode !== 'page' && selectedIssue && (
                <IssuePreview
                    key={`${selectedIssue.fullUrl}:${initialAction ?? ''}`}
                    projectId={project.id}
                    issueId={selectedIssue.id}
                    fullUrl={selectedIssue.fullUrl}
                    initialAction={initialAction}
                    mode={issueMode}
                    items={backlogPreviewItems}
                    onModeChange={(next) => {
                        if (next === 'page') {
                            setModeOverride(null);
                            setSelectedIssue(null);
                        } else {
                            setModeOverride(next);
                        }
                    }}
                    onClose={() => {
                        setModeOverride(null);
                        setSelectedIssue(null);
                    }}
                    onSelectIssue={(next) => setSelectedIssue(next)}
                    onRefresh={() =>
                        router.reload({
                            only: ['issues', 'epics', 'sprintCounts'],
                        })
                    }
                />
            )}

            {/* Start / Edit Sprint Modal */}
            <Dialog
                open={Boolean(startTarget || editTarget)}
                onOpenChange={(open) => {
                    if (!open) {
                        setStartTarget(null);
                        setEditTarget(null);
                    }
                }}
            >
                <DialogContent className="max-w-md" data-testid="sprint-modal">
                    <DialogHeader>
                        <DialogTitle>
                            {startTarget ? t('agile.backlog.startSprint') : t('agile.backlog.editSprint')}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={startTarget ? submitStartSprint : submitEditSprint} className="space-y-4">
                        <div className="space-y-1">
                            <Label>{t('agile.backlog.sprintName')}</Label>
                            <Input value={sprintName} onChange={(e) => setSprintName(e.target.value)} required />
                        </div>
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('agile.backlog.startDate')}</Label>
                                <Input
                                    type="date"
                                    value={sprintStartDate}
                                    onChange={(e) => setSprintStartDate(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('agile.backlog.endDate')}</Label>
                                <Input
                                    type="date"
                                    value={sprintEndDate}
                                    onChange={(e) => setSprintEndDate(e.target.value)}
                                />
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('agile.backlog.sprintGoal')}</Label>
                            <Textarea value={sprintGoal} onChange={(e) => setSprintGoal(e.target.value)} rows={3} />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button
                                type="button"
                                variant="ghost"
                                onClick={() => {
                                    setStartTarget(null);
                                    setEditTarget(null);
                                }}
                            >
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" data-testid="sprint-modal-submit">
                                {startTarget ? t('agile.backlog.startSprint') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Complete Sprint Rollover Modal */}
            <Dialog open={Boolean(completeTarget)} onOpenChange={(o) => !o && setCompleteTarget(null)}>
                <DialogContent className="max-w-md" data-testid="complete-sprint-modal">
                    <DialogHeader>
                        <DialogTitle>
                            {t('agile.backlog.completeSprint')}: {completeTarget?.name}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitCompleteSprint} className="space-y-4">
                        {hasAnyFilter(filters) && (
                            <p className="rounded-md bg-[var(--bg-subtle)] px-2.5 py-1.5 text-xs text-[var(--text-muted)]">
                                {t('agile.board.completeSprintWholeNote')}
                            </p>
                        )}
                        <div className="space-y-1 text-xs text-[var(--text-secondary)]">
                            <p>{t('agile.backlog.completedCount', { count: completeDoneCount })}</p>
                            <p>{t('agile.backlog.incompleteCount', { count: completeIncompleteCount })}</p>
                        </div>
                        {completeIncompleteCount > 0 && (
                            <div className="space-y-1">
                                <Label>{t('agile.backlog.moveIncompleteTo')}</Label>
                                <Select value={rolloverSprintId} onValueChange={setRolloverSprintId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="backlog">{t('agile.backlog.newBacklogTarget')}</SelectItem>
                                        {futureSprints
                                            .filter((s) => s.id !== completeTarget?.id)
                                            .map((sp) => (
                                                <SelectItem key={sp.id} value={String(sp.id)}>
                                                    {sp.name}
                                                </SelectItem>
                                            ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCompleteTarget(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" data-testid="complete-sprint-submit">
                                {t('agile.backlog.completeSprint')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Create Confluence Retro Page Modal */}
            <Dialog open={Boolean(retroTarget)} onOpenChange={(o) => !o && setRetroTarget(null)}>
                <DialogContent className="max-w-md" data-testid="sprint-retro-modal">
                    <DialogHeader>
                        <DialogTitle>{t('enterpriseIntegrations.confluence.createRetroTitle')}</DialogTitle>
                    </DialogHeader>
                    <form
                        onSubmit={(e) => {
                            e.preventDefault();
                            if (!retroTarget) return;
                            setRetroSubmitting(true);
                            setRetroError(null);
                            router.post(
                                `/sprints/${retroTarget.id}/confluence/retro-page`,
                                {
                                    ...(retroInstanceId ? { confluence_instance_id: Number(retroInstanceId) } : {}),
                                    ...(retroSpaceKey.trim() ? { space_key: retroSpaceKey.trim() } : {}),
                                    title: retroTitle.trim() || undefined,
                                },
                                {
                                    preserveScroll: true,
                                    onFinish: () => setRetroSubmitting(false),
                                    onSuccess: () => setRetroTarget(null),
                                    onError: (errors) => {
                                        const first = Object.values(errors)[0];
                                        const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
                                        setRetroError(msg);
                                        toast.error(msg);
                                    },
                                },
                            );
                        }}
                        className="space-y-4"
                    >
                        {retroError && (
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {retroError}
                            </div>
                        )}
                        {confluenceInstances.length > 0 && (
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.confluence.instanceLabel')}</Label>
                                <Select value={retroInstanceId} onValueChange={setRetroInstanceId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {confluenceInstances.map((inst) => (
                                            <SelectItem key={inst.id} value={String(inst.id)}>
                                                {inst.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}
                        <div className="space-y-1">
                            <Label>
                                {t('enterpriseIntegrations.confluence.spaceKey')} ({t('common.optional')})
                            </Label>
                            <Input
                                value={retroSpaceKey}
                                onChange={(e) => setRetroSpaceKey(e.target.value)}
                                placeholder="ENG"
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.confluence.pageTitle')}</Label>
                            <Input value={retroTitle} onChange={(e) => setRetroTitle(e.target.value)} />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setRetroTarget(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={retroSubmitting} data-testid="sprint-retro-submit">
                                {retroSubmitting
                                    ? t('common.creating')
                                    : t('enterpriseIntegrations.confluence.createPage')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
