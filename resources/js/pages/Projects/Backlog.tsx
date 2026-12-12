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
import { Head, router } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import { BookOpen, Calendar, ChevronDown, ChevronRight, GripVertical, Layers, Play, Plus, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { IssueSlideOver } from '@/components/boards/IssueSlideOver';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import type {
    BoardIssueDto,
    BoardMetadata,
    BoardPermissions,
    EpicBacklogProgressDto,
    SprintCompletionCountsDto,
    SprintDto,
} from '@/types/board';
import type { ConfluenceInstanceDto, ConfluenceSpaceMappingDto } from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';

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
    const { setNodeRef, isOver } = useDroppable({ id, disabled: id === 'all-epics' });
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

function BacklogIssueRow({
    issue,
    canDrag,
    canEdit,
    canAssign,
    metadata,
    onSelect,
    onPatch,
}: {
    issue: BoardIssueDto;
    canDrag: boolean;
    canEdit: boolean;
    canAssign: boolean;
    metadata: BoardMetadata;
    onSelect: () => void;
    onPatch: (payload: Record<string, unknown>) => void;
}) {
    const { t } = useTranslation();
    const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
        id: `issue-${issue.id}`,
        data: { issue },
        disabled: !canDrag,
    });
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
            data-testid={`backlog-row-${issue.key}`}
            className="flex items-center gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 text-xs hover:bg-[var(--bg-surface)] last:border-b-0"
        >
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

            <StatusBadge name={issue.status.name} category={issue.status.category} className="text-[10px] shrink-0" />

            <Select
                disabled={!canEdit}
                value={String(issue.priority_id)}
                onValueChange={(v) => onPatch({ priority_id: Number(v) })}
            >
                <SelectTrigger className="h-7 w-28 text-[11px] shrink-0">
                    <SelectValue />
                </SelectTrigger>
                <SelectContent>
                    {metadata.priorities.map((p) => (
                        <SelectItem key={p.id} value={String(p.id)}>
                            <span className="inline-flex items-center gap-1.5">
                                <PriorityIcon slug={p.slug} color={p.color} size={12} />
                                <span>{p.name}</span>
                            </span>
                        </SelectItem>
                    ))}
                </SelectContent>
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

            <Select
                disabled={!canAssign}
                value={issue.assignee_id ? String(issue.assignee_id) : 'unassigned'}
                onValueChange={(v) => onPatch({ assignee_id: v === 'unassigned' ? null : Number(v) })}
            >
                <SelectTrigger className="h-7 w-28 text-[11px] shrink-0">
                    <div className="flex items-center gap-1 truncate">
                        {issue.assignee && (
                            <Avatar className="h-4 w-4">
                                {issue.assignee.avatar_url && <AvatarImage src={issue.assignee.avatar_url} />}
                                <AvatarFallback className="text-[8px]">
                                    {issue.assignee.name.slice(0, 2).toUpperCase()}
                                </AvatarFallback>
                            </Avatar>
                        )}
                        <span className="truncate">{issue.assignee?.name ?? t('globalCreate.unassigned')}</span>
                    </div>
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
    );
}

function SprintContainer({
    droppableId,
    title,
    sprint,
    issues,
    canDrag,
    canEdit,
    canAssign,
    canManageSprints,
    canCreate,
    metadata,
    onSelectIssue,
    onPatchIssue,
    onQuickCreate,
    onStartSprint,
    onCompleteSprint,
    onCreateRetroPage,
    onEditSprint,
    onDeleteSprint,
}: {
    droppableId: string;
    title: string;
    sprint: SprintDto | null;
    issues: BoardIssueDto[];
    canDrag: boolean;
    canEdit: boolean;
    canAssign: boolean;
    canManageSprints: boolean;
    canCreate: boolean;
    metadata: BoardMetadata;
    onSelectIssue: (issue: BoardIssueDto) => void;
    onPatchIssue: (issueId: number, payload: Record<string, unknown>) => void;
    onQuickCreate: (sprintId: number | null, summary: string) => void;
    onStartSprint?: (s: SprintDto) => void;
    onCompleteSprint?: (s: SprintDto) => void;
    onCreateRetroPage?: (s: SprintDto) => void;
    onEditSprint?: (s: SprintDto) => void;
    onDeleteSprint?: (s: SprintDto) => void;
}) {
    const { t } = useTranslation();
    const { setNodeRef, isOver } = useDroppable({ id: droppableId });
    const [collapsed, setCollapsed] = useState(false);
    const [creating, setCreating] = useState(false);
    const [newSummary, setNewSummary] = useState('');

    const totalPoints = issues.reduce((acc, i) => acc + (i.story_points ?? 0), 0);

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
                    <button
                        type="button"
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
                                        canDrag={canDrag}
                                        canEdit={canEdit}
                                        canAssign={canAssign}
                                        metadata={metadata}
                                        onSelect={() => onSelectIssue(iss)}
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
                                        if (!newSummary.trim()) return;
                                        onQuickCreate(sprint ? sprint.id : null, newSummary.trim());
                                        setNewSummary('');
                                        setCreating(false);
                                    }}
                                    className="flex items-center gap-2"
                                >
                                    <Input
                                        value={newSummary}
                                        onChange={(e) => setNewSummary(e.target.value)}
                                        placeholder={t('agile.backlog.quickCreatePlaceholder')}
                                        className="h-8 text-xs"
                                        autoFocus
                                    />
                                    <Button type="submit" size="sm" className="h-8 text-xs">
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

export default function ProjectBacklog({
    project,
    sprints,
    sprintCounts = {},
    epics,
    issues: initialIssues,
    permissions,
    metadata,
    confluenceInstances = [],
    confluenceSpaceMappings = [],
}: {
    project: Project;
    sprints: SprintDto[];
    sprintCounts?: Record<number, SprintCompletionCountsDto>;
    epics: EpicBacklogProgressDto[];
    issues: BoardIssueDto[];
    permissions: BoardPermissions;
    metadata: BoardMetadata;
    confluenceInstances?: ConfluenceInstanceDto[];
    confluenceSpaceMappings?: ConfluenceSpaceMappingDto[];
}) {
    const { t } = useTranslation();
    const [issues, setIssues] = useState<BoardIssueDto[]>(initialIssues);
    const [activeIssue, setActiveIssue] = useState<BoardIssueDto | null>(null);
    const [epicPanelOpen, setEpicPanelOpen] = useState(true);
    const [selectedEpicFilter, setSelectedEpicFilter] = useState<'all' | 'none' | number>('all');
    const [selectedIssueId, setSelectedIssueId] = useState<number | null>(null);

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

    useEcho(`projects.${project.id}.board`, ['BoardCardMoved', 'SprintUpdated'], () => {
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
        return pointerHits.length > 0 ? pointerHits : closestCorners(args);
    };

    const filteredIssues = useMemo(() => {
        if (selectedEpicFilter === 'all') return issues;
        if (selectedEpicFilter === 'none') return issues.filter((i) => i.epic_id === null);
        return issues.filter((i) => i.epic_id === selectedEpicFilter);
    }, [issues, selectedEpicFilter]);

    const futureSprints = useMemo(() => sprints.filter((s) => s.state === 'future'), [sprints]);
    const selectedIssue = useMemo(
        () => issues.find((i) => i.id === selectedIssueId) ?? null,
        [issues, selectedIssueId],
    );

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

    const handleQuickCreate = (sprintId: number | null, summary: string) => {
        const storyType =
            metadata.issueTypes.find((it) => it.slug === 'story') ??
            metadata.issueTypes.find((it) => !it.is_subtask && it.hierarchy_level === 1) ??
            metadata.issueTypes[0];
        if (!storyType) return;
        router.post(
            `/projects/${project.id}/issues`,
            {
                issue_type_id: storyType.id,
                summary,
                sprint_id: sprintId,
                redirect_back: true,
            },
            { preserveScroll: true },
        );
    };

    const handleCreateEpic = (e: React.FormEvent) => {
        e.preventDefault();
        const epicType = metadata.issueTypes.find((it) => it.hierarchy_level >= 2);
        if (!epicType || !newEpicSummary.trim()) return;
        router.post(
            `/projects/${project.id}/issues`,
            {
                issue_type_id: epicType.id,
                summary: newEpicSummary.trim(),
                redirect_back: true,
            },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setNewEpicSummary('');
                    setAddingEpic(false);
                },
            },
        );
    };

    const patchIssue = (issueId: number, payload: Record<string, unknown>) => {
        router.patch(`/issues/${issueId}`, payload as never, { preserveScroll: true });
    };

    const handleDragStart = (event: DragStartEvent) => {
        const iss = event.active.data.current?.issue as BoardIssueDto | undefined;
        if (iss) setActiveIssue(iss);
    };

    const handleDragEnd = async (event: DragEndEvent) => {
        setActiveIssue(null);
        const { active, over } = event;
        if (!over) return;
        const dragged = active.data.current?.issue as BoardIssueDto | undefined;
        if (!dragged) return;

        const overId = String(over.id);

        // Drop onto an Epic in left Epic panel
        if (overId === 'epic-none' || overId.startsWith('epic-')) {
            const nextEpicId = overId === 'epic-none' ? null : Number(overId.replace('epic-', ''));
            if (dragged.epic_id !== nextEpicId) {
                patchIssue(dragged.id, { epic_id: nextEpicId });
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
        }

        const bucketIssues = issues.filter((i) => i.id !== dragged.id && i.sprint_id === targetSprintId);
        let insertIdx = bucketIssues.length;
        if (overIssue && overIssue.id !== dragged.id) {
            const idx = bucketIssues.findIndex((i) => i.id === overIssue.id);
            if (idx >= 0) insertIdx = idx;
        }

        const prevIssueId = insertIdx > 0 ? bucketIssues[insertIdx - 1].id : null;
        const nextIssueId = insertIdx < bucketIssues.length ? bucketIssues[insertIdx].id : null;

        if (targetSprintId === dragged.sprint_id && overIssue?.id === dragged.id) return;

        // Optimistic update
        const snapshot = issues;
        setIssues((prev) => {
            const without = prev.filter((i) => i.id !== dragged.id);
            const updated: BoardIssueDto = { ...dragged, sprint_id: targetSprintId };
            if (nextIssueId !== null) {
                const idx = without.findIndex((i) => i.id === nextIssueId);
                if (idx >= 0) {
                    without.splice(idx, 0, updated);
                    return without;
                }
            }
            return [...without, updated];
        });

        try {
            const res = await fetch(`/issues/${dragged.id}/rank`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    target_sprint_id: targetSprintId,
                    prev_issue_id: prevIssueId,
                    next_issue_id: nextIssueId,
                }),
            });
            if (res.ok) {
                router.reload({ only: ['issues', 'epics', 'sprintCounts'] });
            } else {
                setIssues(snapshot);
            }
        } catch {
            setIssues(snapshot);
        }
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

    const canDrag = permissions.canEdit || permissions.canManageSprints;

    return (
        <ProjectLayout project={project} wide tabs>
            <Head title={`${project.key} · ${t('agile.backlog.title')}`} />
            <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="backlog-title">
                            {t('agile.backlog.title')}
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {project.name} ({project.key})
                        </p>
                    </div>
                    <div className="flex items-center gap-2">
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={() => setEpicPanelOpen((o) => !o)}
                            className="gap-1.5"
                        >
                            <Layers className="h-4 w-4" />
                            <span>{t('agile.backlog.epicsPanel')}</span>
                        </Button>
                        {permissions.canManageSprints && (
                            <Button type="button" size="sm" onClick={createSprint} data-testid="create-sprint-btn">
                                <Plus className="h-4 w-4" />
                                <span>{t('agile.backlog.createSprint')}</span>
                            </Button>
                        )}
                    </div>
                </div>

                <DndContext
                    sensors={sensors}
                    collisionDetection={backlogCollisionDetection}
                    onDragStart={handleDragStart}
                    onDragEnd={(e) => void handleDragEnd(e)}
                >
                    <div className="flex flex-col lg:flex-row gap-5 items-start">
                        {epicPanelOpen && (
                            <aside
                                data-testid="epics-panel"
                                className="w-full lg:w-64 shrink-0 rounded-xl border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 space-y-2"
                            >
                                <div className="flex items-center justify-between px-1">
                                    <h2 className="text-xs font-bold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('agile.backlog.epicsPanel')}
                                    </h2>
                                    {permissions.canCreate && (
                                        <button
                                            type="button"
                                            onClick={() => setAddingEpic((a) => !a)}
                                            className="text-xs text-[var(--accent-fg)] hover:underline cursor-pointer"
                                        >
                                            + {t('common.add')}
                                        </button>
                                    )}
                                </div>

                                {addingEpic && (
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
                            {sprints.map((sp) => (
                                <SprintContainer
                                    key={sp.id}
                                    droppableId={`sprint-${sp.id}`}
                                    title={sp.name}
                                    sprint={sp}
                                    issues={filteredIssues.filter((i) => i.sprint_id === sp.id)}
                                    canDrag={canDrag}
                                    canEdit={permissions.canEdit}
                                    canAssign={permissions.canAssign}
                                    canManageSprints={permissions.canManageSprints}
                                    canCreate={permissions.canCreate}
                                    metadata={metadata}
                                    onSelectIssue={(iss) => setSelectedIssueId(iss.id)}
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
                                    onDeleteSprint={(s) => router.delete(`/sprints/${s.id}`, { preserveScroll: true })}
                                />
                            ))}

                            <SprintContainer
                                droppableId="sprint-backlog"
                                title={t('agile.backlog.backlogSection')}
                                sprint={null}
                                issues={filteredIssues.filter((i) => i.sprint_id === null)}
                                canDrag={canDrag}
                                canEdit={permissions.canEdit}
                                canAssign={permissions.canAssign}
                                canManageSprints={permissions.canManageSprints}
                                canCreate={permissions.canCreate}
                                metadata={metadata}
                                onSelectIssue={(iss) => setSelectedIssueId(iss.id)}
                                onPatchIssue={patchIssue}
                                onQuickCreate={handleQuickCreate}
                            />
                        </div>
                    </div>

                    <DragOverlay>
                        {activeIssue ? (
                            <div className="rounded-md border border-[var(--accent-primary)] bg-[var(--bg-canvas)] px-3 py-2 text-xs shadow-lg">
                                <span className="font-mono font-semibold text-[var(--accent-fg)] mr-2">
                                    {activeIssue.key}
                                </span>
                                <span className="font-medium">{activeIssue.summary}</span>
                            </div>
                        ) : null}
                    </DragOverlay>
                </DndContext>
            </div>

            <IssueSlideOver
                key={selectedIssue?.id ?? 'none'}
                issue={selectedIssue}
                open={Boolean(selectedIssue)}
                onClose={() => setSelectedIssueId(null)}
                metadata={metadata}
                sprints={sprints}
                permissions={permissions}
                onUpdated={() => router.reload({ only: ['issues', 'epics', 'sprintCounts'] })}
            />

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
                        {selectedEpicFilter !== 'all' && (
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
