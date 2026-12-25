import { Head, Link, router, usePage } from '@inertiajs/react';
import { useEchoPresence } from '@laravel/echo-react';
import {
    CalendarClock,
    ChartLine,
    Ellipsis,
    Filter,
    Plus,
    Settings2,
    SlidersHorizontal,
    Star,
    Users,
    Workflow,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { ManualTriggerBar } from '@/components/automation/ManualTriggerBar';
import { ActionBoardView } from '@/components/boards/ActionBoardView';
import { BoardSidePanel, type BoardPanel } from '@/components/boards/BoardSidePanel';
import { BoardToolbar } from '@/components/boards/BoardToolbar';
import {
    applySliceFilter,
    EMPTY_SLICE_FILTER,
    hasActiveSlice,
    SliceByPanel,
    type SliceFilterState,
} from '@/components/boards/SliceByPanel';
import { useInitialSharedFilters } from '@/hooks/useSharedFilters';
import { boardQueryNeedsRefresh, sharedFilters, updateBoardFilterEdits } from '@/lib/views/sharedFilters';
import {
    type BoardFilters,
    type BoardGroupBy,
    EMPTY_FILTERS,
    boardCreateVersions,
    boardVersionSelection,
    canQuickCreateInBucket,
    daysUntil,
    formatShortDate,
    hasAnyFilter,
    initials,
    matchesFilters,
    useBoardViewPrefs,
} from '@/components/boards/boardView';
import { KanbanBoard } from '@/components/boards/KanbanBoard';
import { StandupBar, type StandupSpeakerId } from '@/components/boards/StandupBar';
import { matchesVersion, VersionFilter, type VersionSelection } from '@/components/boards/VersionFilter';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssuePreview, useIssueSelection } from '@/components/issues/ProjectIssuePreview';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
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
import { Sheet, SheetContent, SheetTitle } from '@/components/ui/sheet';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { useProjectViewPreferences } from '@/hooks/useProjectPreferences';
import { openIssueCreate } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { childIssueTypeId, issueTypesForProject } from '@/lib/project-issue-types';
import type { SharedPageProps } from '@/types/auth';
import type {
    BoardColumnDto,
    BoardDto,
    BoardIssueDto,
    BoardMetadata,
    BoardPermissions,
    BoardQuickFilterDto,
    SprintCompletionCountsDto,
    SprintDto,
    StatusTimeStatDto,
} from '@/types/board';
import type { PresenceMember } from '@/types/issue';
import type { Project } from '@/types/org';

const GROUP_OPTIONS: BoardGroupBy[] = [
    'none',
    'assignee',
    'epic',
    'priority',
    'stories',
    'issue_type',
    'labels',
    'subtask',
    'team',
    'project',
];

function useIsLargeScreen(): boolean {
    const [matches, setMatches] = useState(true);
    useEffect(() => {
        const query = window.matchMedia('(min-width: 64rem)');
        const update = () => setMatches(query.matches);
        update();
        query.addEventListener('change', update);
        return () => query.removeEventListener('change', update);
    }, []);
    return matches;
}

const iconToggle =
    'flex h-7 w-7 items-center justify-center rounded-md border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer';

export default function ProjectBoard(props: Parameters<typeof BoardView>[0]) {
    const { url } = usePage();
    const requestedPin = new URLSearchParams(url.split('?')[1]?.split('#')[0]).get('pinned');
    return <BoardView key={`${props.project.id}:${requestedPin ?? 'board'}`} {...props} />;
}

function BoardView({
    project,
    board,
    projectBoards = [],
    columns,
    columnsFingerprint,
    quickFilters,
    activeSprint,
    futureSprints,
    issues,
    matchingIssueCount = issues.length,
    querySwimlanes,
    activeQuickFilterIds,
    searchQuery,
    jqlQuery = '',
    jqlError = null,
    activeSprintCounts = null,
    statusTimeStats = [],
    statusTotals,
    canManageSchemes = false,
    creationTypes = [],
    permissions,
    metadata,
}: {
    project: Project;
    board: BoardDto;
    projectBoards?: BoardDto[];
    columns: BoardColumnDto[];
    columnsFingerprint: string;
    quickFilters: BoardQuickFilterDto[];
    activeSprint: SprintDto | null;
    futureSprints: SprintDto[];
    issues: BoardIssueDto[];
    matchingIssueCount?: number;
    querySwimlanes: { name: string; issue_ids: number[] }[];
    activeQuickFilterIds: number[];
    searchQuery: string;
    jqlQuery?: string;
    jqlError?: string | null;
    activeSprintCounts?: SprintCompletionCountsDto | null;
    statusTimeStats?: StatusTimeStatDto[];
    statusTotals?: Record<number, number>;
    canManageSchemes?: boolean;
    creationTypes?: BoardMetadata['issueTypes'];
    permissions: BoardPermissions;
    metadata: BoardMetadata;
}) {
    const { t, locale } = useTranslation();
    const currentUserId = usePage<SharedPageProps>().props.auth?.user?.id ?? null;
    const { url } = usePage();
    const view = useBoardViewPrefs(project.id, board.swimlane_by, board.card_layout);
    const shared = useInitialSharedFilters(project.id);
    const { pin, settings, preferences, save } = useProjectViewPreferences(project.id, 'board');
    const [filterEdits, setFilterEdits] = useState<Partial<BoardFilters>>({});
    const filters: BoardFilters = {
        ...EMPTY_FILTERS,
        ...settings.boardFilters?.filters,
        ...shared,
        text: settings.boardFilters?.filters.text ?? searchQuery,
        ...filterEdits,
    };
    const pinnedQuery = settings.boardFilters;
    const refreshAttempt = useRef('');
    useEffect(() => {
        if (!pin || !pinnedQuery) return;
        const saved = {
            ...pinnedQuery,
            quickFilterIds: pinnedQuery.quickFilterIds.filter((id) => quickFilters.some((filter) => filter.id === id)),
        };
        if (
            !boardQueryNeedsRefresh(new URLSearchParams(url.split('?')[1]?.split('#')[0]), saved, {
                quickFilterIds: activeQuickFilterIds,
                jql: jqlQuery,
                search: searchQuery,
            })
        ) {
            refreshAttempt.current = '';
            return;
        }
        const attempt = JSON.stringify([url, saved.quickFilterIds, saved.jql, saved.search]);
        if (attempt === refreshAttempt.current) return;
        refreshAttempt.current = attempt;
        router.reload();
    }, [pin, pinnedQuery, quickFilters, activeQuickFilterIds, jqlQuery, searchQuery, url]);
    const [columnAxis, setColumnAxis] = useState<'status' | 'assignee' | 'fix_version' | 'priority' | 'parent'>(
        board.column_axis ?? 'status',
    );
    const [sliceOpen, setSliceOpen] = useState(false);
    const [sliceFilter, setSliceFilter] = useState<SliceFilterState>(EMPTY_SLICE_FILTER);
    const slicedIssues = useMemo(() => applySliceFilter(issues, sliceFilter), [issues, sliceFilter]);
    const [newBoardOpen, setNewBoardOpen] = useState(false);
    const [newBoardName, setNewBoardName] = useState('');
    const [newBoardType, setNewBoardType] = useState<'kanban' | 'scrum'>('kanban');
    const [newBoardJql, setNewBoardJql] = useState('');
    const [newBoardDefault, setNewBoardDefault] = useState(false);
    const [versionChange, setVersionChange] = useState<{ version: VersionSelection; write: Promise<boolean> }>();
    const version = boardVersionSelection(
        versionChange?.version ?? settings.boardVersion,
        preferences.boardVersion,
        Boolean(pin),
        metadata.versions,
    );
    const changeVersion = (version: VersionSelection) => {
        const write = save({ boardVersion: version });
        setVersionChange({ version, write });
        void write.then(() => setVersionChange((current) => (current?.write === write ? undefined : current)));
    };
    const [panel, setPanel] = useState<BoardPanel | null>(null);
    const [standupActive, setStandupActive] = useState(false);
    const [standupSpeaker, setStandupSpeaker] = useState<StandupSpeakerId>('all');
    const isLargeScreen = useIsLargeScreen();
    const {
        mode: issueMode,
        selectedIssue,
        initialAction,
        setSelectedIssue,
        selectIssue,
        setModeOverride,
    } = useIssueSelection(project.id);
    const [completeOpen, setCompleteOpen] = useState(false);
    const [targetSprintId, setTargetSprintId] = useState<string>(
        futureSprints[0]?.id ? String(futureSprints[0].id) : 'backlog',
    );
    const [completing, setCompleting] = useState(false);

    const [quickCreateOpen, setQuickCreateOpen] = useState(false);
    const [quickSummary, setQuickSummary] = useState('');
    const [quickSubmitting, setQuickSubmitting] = useState(false);
    const childTypeFor = (issue: BoardIssueDto) =>
        childIssueTypeId(issueTypesForProject([project], metadata.issueTypes, project.id), issue.issue_type);
    const menuSprints = activeSprint ? [activeSprint, ...futureSprints] : futureSprints;
    const creatableTypes = creationTypes;
    const [selectedQuickTypeId, setQuickTypeId] = useState('');
    const quickType =
        creatableTypes.find((type) => String(type.id) === selectedQuickTypeId) ??
        creatableTypes.find((type) => type.slug === 'task') ??
        creatableTypes.find((type) => type.slug === 'story') ??
        creatableTypes[0];
    const quickTypeId = quickType ? String(quickType.id) : '';

    const { channel } = useEchoPresence(`projects.${project.id}.board`);
    const [viewers, setViewers] = useState<PresenceMember[]>([]);
    useEffect(() => {
        const ch = channel();
        if (!ch) return;
        ch.here((initial: PresenceMember[]) => setViewers(initial))
            .joining((member: PresenceMember) =>
                setViewers((prev) => (prev.some((m) => String(m.id) === String(member.id)) ? prev : [...prev, member])),
            )
            .leaving((member: PresenceMember) =>
                setViewers((prev) => prev.filter((m) => String(m.id) !== String(member.id))),
            );
    }, [channel]);

    const applyServerFilters = (nextQfIds: number[], nextJql: string = jqlQuery) => {
        const params: Record<string, string> = Object.fromEntries(
            new URLSearchParams(url.split('?')[1]?.split('#')[0]),
        );
        delete params.q;
        delete params.qf;
        delete params.jql;
        if (pin) params.board_query = '1';
        if (nextQfIds.length > 0) params.qf = nextQfIds.join(',');
        if (nextJql.trim() !== '') params.jql = nextJql.trim();
        router.get(`/projects/${project.id}/board`, params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    const changeFilters = (next: BoardFilters) => {
        setFilterEdits((current) => updateBoardFilterEdits(current, filters, next));
        // Older links carry a server-side ?q=; drop it once the user edits the live search.
        if (searchQuery && next.text !== filters.text) applyServerFilters(activeQuickFilterIds);
    };

    const toggleQuickFilter = (qfId: number) => {
        const exists = activeQuickFilterIds.includes(qfId);
        applyServerFilters(exists ? activeQuickFilterIds.filter((id) => id !== qfId) : [...activeQuickFilterIds, qfId]);
    };

    const clearAll = () => {
        setFilterEdits(EMPTY_FILTERS);
        changeVersion('all');
        if (activeQuickFilterIds.length > 0 || searchQuery || jqlQuery.trim() !== '') {
            applyServerFilters([], '');
        }
    };

    const submitCompleteSprint = (e: React.FormEvent) => {
        e.preventDefault();
        if (!activeSprint) return;
        setCompleting(true);
        router.post(
            `/sprints/${activeSprint.id}/complete`,
            {
                target_sprint_id: targetSprintId === 'backlog' ? null : Number(targetSprintId),
            },
            {
                onSuccess: () => setCompleteOpen(false),
                onFinish: () => setCompleting(false),
            },
        );
    };

    const sprintId = activeSprint?.id ?? null;
    const canCreateHere =
        creatableTypes.length > 0 &&
        (board.board_type === 'kanban' || sprintId !== null) &&
        canQuickCreateInBucket(permissions, sprintId);
    const canCreateOnlyInBacklog = permissions.canCreate && sprintId !== null && !permissions.canManageSprints;
    const createIssue = (
        payload: Record<string, unknown> & { fix_version_ids?: number[] },
        onCreated: () => void,
        showProgress = true,
    ) =>
        new Promise<void>((resolve) => {
            if (!canCreateHere || !creatableTypes.some((type) => type.id === payload.issue_type_id)) {
                resolve();
                return;
            }
            const draft = {
                ...payload,
                fix_version_ids: boardCreateVersions(version, payload.fix_version_ids),
                sprint_id: sprintId,
                redirect_back: true,
            };
            router.post(`/projects/${project.id}/issues`, draft, {
                preserveScroll: true,
                preserveState: true,
                showProgress,
                onSuccess: onCreated,
                onError: (errors) => {
                    if (errors.custom_fields) {
                        setQuickCreateOpen(false);
                        openIssueCreate({
                            ...draft,
                            projectId: project.id,
                            onCreated,
                        });
                        return;
                    }
                    toast.error(Object.values(errors)[0] ?? t('agile.board.updateFailed'));
                },
                onNetworkError: () => {
                    toast.error(t('agile.board.requestFailed'));
                    return false;
                },
                // Also fires for cancelled, network and non-validation server failures.
                onFinish: () => resolve(),
            });
        });

    const submitQuickCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!quickSummary.trim() || !quickTypeId || quickSubmitting) return;
        setQuickSubmitting(true);
        const summary = quickSummary.trim();
        await createIssue({ issue_type_id: Number(quickTypeId), summary }, () => {
            setQuickSummary((current) => (current.trim() === summary ? '' : current));
            setQuickCreateOpen(false);
        }).finally(() => setQuickSubmitting(false));
    };

    const doneStatusIds = useMemo(
        () => new Set(metadata.statuses.filter((s) => s.category === 'done').map((s) => s.id)),
        [metadata.statuses],
    );
    const doneCount = issues.filter((i) => doneStatusIds.has(i.status_id)).length;
    const incompleteCount = issues.length - doneCount;
    const sprintDoneCount = activeSprintCounts?.done_count ?? doneCount;
    const sprintIncompleteCount = activeSprintCounts?.incomplete_count ?? incompleteCount;
    // Quick filters, ?q=, and ?jql= are applied on the server, so `issues` is then only part of the sprint.
    const serverFiltered = activeQuickFilterIds.length > 0 || searchQuery.trim() !== '' || jqlQuery.trim() !== '';
    const effectiveFilters = useMemo<BoardFilters>(() => {
        if (!standupActive || standupSpeaker === 'all') return filters;
        return { ...filters, assigneeIds: [standupSpeaker] };
    }, [filters, standupActive, standupSpeaker]);
    const visibleCount = useMemo(
        () => issues.filter((i) => matchesFilters(i, effectiveFilters) && matchesVersion(i, version)).length,
        [issues, effectiveFilters, version],
    );
    const boardPreviewItems = useMemo(() => {
        const columnOrderByStatus = new Map<number, number>();
        columns.forEach((col, idx) => {
            for (const sid of col.status_ids) {
                if (!columnOrderByStatus.has(sid)) columnOrderByStatus.set(sid, idx);
            }
        });
        return issues
            .filter((i) => matchesFilters(i, effectiveFilters) && matchesVersion(i, version))
            .sort(
                (a, b) =>
                    (columnOrderByStatus.get(a.status_id) ?? Number.MAX_SAFE_INTEGER) -
                    (columnOrderByStatus.get(b.status_id) ?? Number.MAX_SAFE_INTEGER),
            )
            .map((i) => ({ id: i.id, fullUrl: `/browse/${i.key}` }));
    }, [columns, issues, effectiveFilters, version]);
    const filtering =
        hasAnyFilter(effectiveFilters) ||
        version !== 'all' ||
        activeQuickFilterIds.length > 0 ||
        jqlQuery.trim() !== '';

    const groupOptions: BoardGroupBy[] = board.swimlane_by === 'query' ? [...GROUP_OPTIONS, 'query'] : GROUP_OPTIONS;
    const sprintDaysLeft = activeSprint?.end_date ? daysUntil(activeSprint.end_date) : null;

    const togglePanel = (next: BoardPanel) => setPanel((cur) => (cur === next ? null : next));

    const boardElement = (
        <KanbanBoard
            projectId={project.id}
            projectKey={project.key}
            projectName={project.name}
            columns={columns}
            columnsFingerprint={columnsFingerprint}
            initialIssues={slicedIssues}
            statusTotals={statusTotals}
            querySwimlanes={querySwimlanes}
            metadata={metadata}
            creationTypes={creatableTypes}
            permissions={permissions}
            canManageSchemes={canManageSchemes}
            groupBy={view.groupBy}
            cardLayout={view.cardLayout}
            hideDoneDays={view.hideDoneDays}
            columnMode={view.columnMode}
            scrollMode={view.scrollMode}
            filters={effectiveFilters}
            version={version}
            collapsedColumns={view.collapsedColumns}
            currentUserId={currentUserId}
            sprints={menuSprints}
            childTypeFor={childTypeFor}
            onToggleColumn={view.toggleColumn}
            onSelectIssue={selectIssue}
            onCreateIssue={canCreateHere ? (payload, onCreated) => createIssue(payload, onCreated, false) : undefined}
            onError={(msg) => toast.error(msg)}
        />
    );

    return (
        <ProjectLayout project={project} wide tabs fitViewport>
            <Head title={`${project.key} · ${t('agile.board.title')}`} />
            <div className="flex min-h-0 flex-1">
                <div className="-mx-1 flex min-w-0 flex-1 flex-col gap-3 overflow-y-auto px-1">
                    <BoardToolbar
                        projectId={project.id}
                        issues={issues}
                        metadata={metadata}
                        filters={filters}
                        onFiltersChange={changeFilters}
                        jqlQuery={jqlQuery}
                        jqlError={jqlError}
                        onApplyJql={(nextJql) => applyServerFilters(activeQuickFilterIds, nextJql)}
                        groupBy={view.groupBy}
                        groupOptions={groupOptions}
                        onGroupByChange={view.setGroupBy}
                        quickFilters={quickFilters}
                        activeQuickFilterIds={activeQuickFilterIds}
                        serverSearch={searchQuery}
                        hasVersionFilter={version !== 'all'}
                        hasStandupFilter={standupActive && standupSpeaker !== 'all'}
                        onSavePinnedFilters={
                            pin
                                ? (snapshot) =>
                                      save({ boardFilters: snapshot, filters: sharedFilters(snapshot.filters) })
                                : undefined
                        }
                        onToggleQuickFilter={toggleQuickFilter}
                        onClearAll={clearAll}
                        currentUserId={currentUserId}
                        trailing={
                            <>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant={sliceOpen || hasActiveSlice(sliceFilter) ? 'secondary' : 'outline'}
                                    className="h-7 gap-1 text-xs"
                                    onClick={() => setSliceOpen((v) => !v)}
                                    data-testid="board-slice-by-btn"
                                >
                                    <Filter className="h-3.5 w-3.5" />
                                    <span>{t('powerUx.sliceBy')}</span>
                                </Button>
                                <VersionFilter versions={metadata.versions} value={version} onChange={changeVersion} />
                                {activeSprint && (
                                    <span
                                        className={`mr-1 inline-flex max-w-64 items-center gap-1 truncate text-xs ${
                                            sprintDaysLeft !== null && sprintDaysLeft < 0
                                                ? 'text-[var(--danger-fg)]'
                                                : 'text-[var(--text-muted)]'
                                        }`}
                                        title={[
                                            activeSprint.name,
                                            activeSprint.start_date && activeSprint.end_date
                                                ? `${formatShortDate(activeSprint.start_date, locale)} – ${formatShortDate(activeSprint.end_date, locale)}`
                                                : null,
                                            activeSprint.goal,
                                        ]
                                            .filter(Boolean)
                                            .join('\n')}
                                        data-testid="board-sprint-summary"
                                    >
                                        <CalendarClock className="h-3.5 w-3.5 shrink-0" />
                                        <span className="truncate">
                                            {activeSprint.name}
                                            {sprintDaysLeft !== null &&
                                                sprintDaysLeft >= 0 &&
                                                ` · ${t('agile.board.daysLeft', { count: sprintDaysLeft })}`}
                                        </span>
                                    </span>
                                )}
                                {activeSprint && permissions.canManageSprints && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        className="h-7"
                                        onClick={() => setCompleteOpen(true)}
                                        data-testid="board-complete-sprint-btn"
                                    >
                                        {t('agile.board.completeSprint')}
                                    </Button>
                                )}
                                {viewers.length > 1 && (
                                    <div
                                        className="mr-1 flex items-center -space-x-1.5"
                                        title={t('agile.board.liveViewers')}
                                    >
                                        {viewers.slice(0, 4).map((m) => (
                                            <Avatar
                                                key={String(m.id)}
                                                className="h-6 w-6 ring-2 ring-[var(--bg-canvas)]"
                                                title={m.name}
                                            >
                                                {m.avatar_url && <AvatarImage src={m.avatar_url} alt={m.name} />}
                                                <AvatarFallback className="bg-[var(--success-fg)] text-[9px] text-white">
                                                    {initials(m.name)}
                                                </AvatarFallback>
                                            </Avatar>
                                        ))}
                                    </div>
                                )}
                                <Select
                                    value={columnAxis}
                                    onValueChange={(v) =>
                                        setColumnAxis(
                                            v as 'status' | 'assignee' | 'fix_version' | 'priority' | 'parent',
                                        )
                                    }
                                >
                                    <SelectTrigger className="h-7 w-32 text-xs" aria-label={t('planning.columnAxis')}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="status">{t('planning.axisStatus')}</SelectItem>
                                        <SelectItem value="assignee">{t('planning.axisAssignee')}</SelectItem>
                                        <SelectItem value="priority">{t('planning.axisPriority')}</SelectItem>
                                        <SelectItem value="fix_version">{t('planning.axisFixVersion')}</SelectItem>
                                        <SelectItem value="parent">{t('planning.axisParent')}</SelectItem>
                                    </SelectContent>
                                </Select>
                                {projectBoards.length > 1 && (
                                    <Select
                                        value={String(board.id)}
                                        onValueChange={(id) => router.visit(`/projects/${project.id}/boards/${id}`)}
                                    >
                                        <SelectTrigger
                                            className="h-7 w-36 text-xs"
                                            aria-label={t('planning.boardSwitcher')}
                                        >
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {projectBoards.map((pb) => (
                                                <SelectItem key={pb.id} value={String(pb.id)}>
                                                    <span className="inline-flex items-center gap-1.5">
                                                        <span>{pb.name}</span>
                                                        {pb.is_default && (
                                                            <Badge variant="outline" className="h-4 px-1 text-[10px]">
                                                                {t('planning.defaultBadge')}
                                                            </Badge>
                                                        )}
                                                    </span>
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                )}
                                <ManualTriggerBar
                                    projectId={project.id}
                                    placement="board"
                                    onTriggered={() => router.reload()}
                                />
                                <button
                                    type="button"
                                    title={t('agile.board.insights')}
                                    aria-label={t('agile.board.insights')}
                                    aria-pressed={panel === 'insights'}
                                    onClick={() => togglePanel('insights')}
                                    data-testid="board-insights-btn"
                                    className={`${iconToggle} ${
                                        panel === 'insights'
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'border-[var(--border-default)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <ChartLine className="h-3.5 w-3.5" />
                                </button>
                                <button
                                    type="button"
                                    title={t('agile.board.viewSettings')}
                                    aria-label={t('agile.board.viewSettings')}
                                    aria-pressed={panel === 'view'}
                                    onClick={() => togglePanel('view')}
                                    data-testid="board-view-settings-btn"
                                    className={`${iconToggle} ${
                                        panel === 'view'
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'border-[var(--border-default)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <SlidersHorizontal className="h-3.5 w-3.5" />
                                </button>
                                <DropdownMenu>
                                    <DropdownMenuTrigger asChild>
                                        <button
                                            type="button"
                                            aria-label={t('agile.board.moreActions')}
                                            title={t('agile.board.moreActions')}
                                            data-testid="board-more-btn"
                                            className={`${iconToggle} border-[var(--border-default)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] data-[state=open]:bg-[var(--accent-subtle)] data-[state=open]:text-[var(--accent-fg)]`}
                                        >
                                            <Ellipsis className="h-3.5 w-3.5" />
                                        </button>
                                    </DropdownMenuTrigger>
                                    <DropdownMenuContent align="end" className="w-56">
                                        <DropdownMenuItem
                                            data-testid="board-more-standup"
                                            onSelect={() => {
                                                setStandupActive((prev) => {
                                                    const next = !prev;
                                                    if (!next) setStandupSpeaker('all');
                                                    return next;
                                                });
                                            }}
                                        >
                                            <Users className="h-4 w-4 text-[var(--text-muted)]" />
                                            {t('agile.board.standupMode')}
                                        </DropdownMenuItem>
                                        {permissions.canAdminister && (
                                            <DropdownMenuItem onSelect={() => setNewBoardOpen(true)}>
                                                <Plus className="h-4 w-4 text-[var(--text-muted)]" />
                                                {t('planning.createBoard')}
                                            </DropdownMenuItem>
                                        )}
                                        {permissions.canAdminister && !board.is_default && (
                                            <DropdownMenuItem
                                                data-testid="board-set-default-btn"
                                                onSelect={() => {
                                                    router.patch(
                                                        `/projects/${project.id}/boards/${board.id}`,
                                                        { is_default: true },
                                                        {
                                                            preserveScroll: true,
                                                            onSuccess: () =>
                                                                toast.success(t('planning.defaultBoardUpdated')),
                                                            onError: () => toast.error(t('agile.board.updateFailed')),
                                                        },
                                                    );
                                                }}
                                            >
                                                <Star className="h-4 w-4 text-[var(--text-muted)]" />
                                                {t('planning.setAsDefaultBoard')}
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
                                        {permissions.canAdminister && (
                                            <DropdownMenuItem asChild>
                                                <Link
                                                    href={`/projects/${project.id}/board/settings#board-quick-filters`}
                                                >
                                                    <SlidersHorizontal className="h-4 w-4 text-[var(--text-muted)]" />
                                                    {t('agile.board.manageQuickFilters')}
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
                            </>
                        }
                    />

                    {standupActive && (
                        <StandupBar
                            issues={issues}
                            activeSpeaker={standupSpeaker}
                            onSelectSpeaker={setStandupSpeaker}
                            onExit={() => {
                                setStandupActive(false);
                                setStandupSpeaker('all');
                            }}
                        />
                    )}

                    {matchingIssueCount > issues.length && (
                        <p
                            role="status"
                            className="rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-xs text-[var(--text-secondary)]"
                            data-testid="board-truncated-notice"
                        >
                            {t('agile.board.showingSome', { shown: issues.length, total: matchingIssueCount })}
                        </p>
                    )}

                    {filtering && visibleCount === 0 && (
                        <p className="text-xs text-[var(--text-muted)]" data-testid="board-filter-summary">
                            {t('agile.board.noMatches')}
                        </p>
                    )}
                    {canCreateOnlyInBacklog && (
                        <p className="text-xs text-[var(--text-muted)]">
                            {t('agile.backlog.sprintQuickCreateDenied')}{' '}
                            <Link
                                href={`/projects/${project.id}/backlog`}
                                className="font-medium text-[var(--accent-fg)] underline"
                            >
                                {t('agile.board.goToBacklog')}
                            </Link>
                        </p>
                    )}

                    {board.board_type === 'scrum' && !activeSprint ? (
                        <EmptyState
                            variant="board"
                            title={t('agile.board.noActiveSprintTitle')}
                            description={t('agile.board.noActiveSprintDesc')}
                            actionLabel={t('agile.board.goToBacklog')}
                            actionHref={`/projects/${project.id}/backlog`}
                        />
                    ) : issues.length === 0 && activeQuickFilterIds.length === 0 && !searchQuery && !jqlQuery.trim() ? (
                        <div className="space-y-4">
                            {boardElement}
                            <EmptyState
                                variant="board"
                                actionLabel={canCreateHere ? t('empty.board.cta') : undefined}
                                onAction={canCreateHere ? () => setQuickCreateOpen(true) : undefined}
                            />
                        </div>
                    ) : columnAxis !== 'status' ? (
                        <div className="flex min-h-0 shrink-0 grow basis-80 gap-4">
                            {sliceOpen && (
                                <SliceByPanel
                                    issues={issues}
                                    value={sliceFilter}
                                    onChange={setSliceFilter}
                                    onClose={() => setSliceOpen(false)}
                                />
                            )}
                            <div className="flex min-h-0 min-w-0 flex-1 flex-col">
                                <ActionBoardView
                                    scrollMode={view.scrollMode}
                                    boardId={board.id}
                                    axis={columnAxis}
                                    issues={slicedIssues}
                                    metadata={metadata}
                                    projectId={project.id}
                                    permissions={permissions}
                                    sprints={menuSprints}
                                    currentUserId={currentUserId}
                                    childTypeFor={childTypeFor}
                                    onSelectIssue={selectIssue}
                                />
                            </div>
                        </div>
                    ) : (
                        <div className="flex min-h-0 shrink-0 grow basis-80 gap-4">
                            {sliceOpen && (
                                <SliceByPanel
                                    issues={issues}
                                    value={sliceFilter}
                                    onChange={setSliceFilter}
                                    onClose={() => setSliceOpen(false)}
                                />
                            )}
                            <div
                                className="flex min-h-0 min-w-0 flex-1 flex-col"
                                data-density={view.compactCards ? 'compact' : undefined}
                            >
                                {boardElement}
                            </div>
                        </div>
                    )}
                </div>

                {panel && isLargeScreen && (
                    <div className="ml-5 flex">
                        <BoardSidePanel
                            panel={panel}
                            onClose={() => setPanel(null)}
                            issues={issues}
                            columns={columns}
                            statusTimeStats={statusTimeStats}
                            cardLayout={view.cardLayout}
                            onCardFieldChange={view.setCardField}
                            hideDoneDays={view.hideDoneDays}
                            onHideDoneDaysChange={view.setHideDoneDays}
                            columnMode={view.columnMode}
                            onColumnModeChange={view.setColumnMode}
                            scrollMode={view.scrollMode}
                            onScrollModeChange={view.setScrollMode}
                            compactCards={view.compactCards}
                            onCompactCardsChange={view.setCompactCards}
                            onResetView={view.reset}
                            onSelectIssue={selectIssue}
                        />
                    </div>
                )}
            </div>

            <Sheet open={panel !== null && !isLargeScreen} onOpenChange={(open) => !open && setPanel(null)}>
                <SheetContent side="right" className="flex flex-col gap-0 p-4" aria-describedby={undefined}>
                    <SheetTitle className="sr-only">
                        {panel === 'insights' ? t('agile.board.insights') : t('agile.board.viewSettings')}
                    </SheetTitle>
                    {panel && (
                        <BoardSidePanel
                            variant="sheet"
                            panel={panel}
                            onClose={() => setPanel(null)}
                            issues={issues}
                            columns={columns}
                            statusTimeStats={statusTimeStats}
                            cardLayout={view.cardLayout}
                            onCardFieldChange={view.setCardField}
                            hideDoneDays={view.hideDoneDays}
                            onHideDoneDaysChange={view.setHideDoneDays}
                            columnMode={view.columnMode}
                            onColumnModeChange={view.setColumnMode}
                            scrollMode={view.scrollMode}
                            onScrollModeChange={view.setScrollMode}
                            compactCards={view.compactCards}
                            onCompactCardsChange={view.setCompactCards}
                            onResetView={view.reset}
                            onSelectIssue={(iss) => {
                                setPanel(null);
                                selectIssue(iss);
                            }}
                        />
                    )}
                </SheetContent>
            </Sheet>

            {issueMode !== 'page' && selectedIssue && (
                <IssuePreview
                    key={`${selectedIssue.fullUrl}:${initialAction ?? ''}`}
                    projectId={project.id}
                    issueId={selectedIssue.id}
                    fullUrl={selectedIssue.fullUrl}
                    initialAction={initialAction}
                    mode={issueMode}
                    items={boardPreviewItems}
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
                            only: [
                                'issues',
                                'matchingIssueCount',
                                'querySwimlanes',
                                'activeSprintCounts',
                                'statusTimeStats',
                                'statusTotals',
                            ],
                        })
                    }
                />
            )}

            <Dialog open={newBoardOpen} onOpenChange={setNewBoardOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('planning.createBoard')}</DialogTitle>
                    </DialogHeader>
                    <form
                        onSubmit={(e) => {
                            e.preventDefault();
                            if (!newBoardName.trim()) return;
                            router.post(
                                `/projects/${project.id}/boards`,
                                {
                                    name: newBoardName.trim(),
                                    board_type: newBoardType,
                                    filter_jql: newBoardJql.trim() || undefined,
                                    is_default: newBoardDefault,
                                },
                                {
                                    onSuccess: () => {
                                        setNewBoardName('');
                                        setNewBoardJql('');
                                        setNewBoardDefault(false);
                                        setNewBoardOpen(false);
                                    },
                                },
                            );
                        }}
                        className="space-y-3"
                    >
                        <div className="space-y-1">
                            <Label>{t('planning.boardName')}</Label>
                            <Input
                                value={newBoardName}
                                onChange={(e) => setNewBoardName(e.target.value)}
                                required
                                className="h-8 text-xs"
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('agile.board.boardType')}</Label>
                            <Select
                                value={newBoardType}
                                onValueChange={(v) => setNewBoardType(v as 'kanban' | 'scrum')}
                            >
                                <SelectTrigger className="h-8 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="kanban">{t('projects.kanban')}</SelectItem>
                                    <SelectItem value="scrum">{t('projects.scrum')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('agile.board.boardFilterJql')}</Label>
                            <Input
                                value={newBoardJql}
                                onChange={(e) => setNewBoardJql(e.target.value)}
                                placeholder="priority = High"
                                className="h-8 font-mono text-xs"
                            />
                        </div>
                        <div className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] px-3 py-2">
                            <Label htmlFor="new-board-default" className="text-xs font-medium cursor-pointer">
                                {t('planning.setAsDefaultBoard')}
                            </Label>
                            <Switch
                                id="new-board-default"
                                checked={newBoardDefault}
                                onCheckedChange={setNewBoardDefault}
                                data-testid="new-board-default-switch"
                            />
                        </div>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="outline" size="sm" onClick={() => setNewBoardOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" size="sm">
                                {t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={completeOpen} onOpenChange={setCompleteOpen}>
                <DialogContent className="max-w-md" data-testid="complete-sprint-modal">
                    <DialogHeader>
                        <DialogTitle>
                            {t('agile.backlog.completeSprint')}: {activeSprint?.name}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitCompleteSprint} className="space-y-4">
                        {(serverFiltered || filtering) && (
                            <p
                                className="text-xs text-[var(--text-secondary)]"
                                data-testid="complete-sprint-filtered-note"
                            >
                                {t('agile.board.completeSprintWholeNote')}
                            </p>
                        )}
                        <div className="space-y-1 text-xs text-[var(--text-secondary)]">
                            <p data-testid="complete-sprint-done-count">
                                {t('agile.backlog.completedCount', { count: sprintDoneCount })}
                            </p>
                            <p data-testid="complete-sprint-incomplete-count">
                                {t('agile.backlog.incompleteCount', { count: sprintIncompleteCount })}
                            </p>
                        </div>

                        {sprintIncompleteCount > 0 && (
                            <div className="space-y-1">
                                <Label>{t('agile.backlog.moveIncompleteTo')}</Label>
                                <Select value={targetSprintId} onValueChange={setTargetSprintId}>
                                    <SelectTrigger data-testid="complete-target-sprint-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="backlog">{t('agile.backlog.newBacklogTarget')}</SelectItem>
                                        {futureSprints.map((sp) => (
                                            <SelectItem key={sp.id} value={String(sp.id)}>
                                                {sp.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCompleteOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={completing} data-testid="complete-sprint-submit">
                                {completing ? t('common.saving') : t('agile.backlog.completeSprint')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={quickCreateOpen && canCreateHere} onOpenChange={setQuickCreateOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('projects.createIssue')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitQuickCreate} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('globalCreate.issueTypeLabel')}</Label>
                            <Select value={quickTypeId} onValueChange={setQuickTypeId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {creatableTypes.map((it) => (
                                        <SelectItem key={it.id} value={String(it.id)}>
                                            {it.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('globalCreate.summaryLabel')}</Label>
                            <Input
                                value={quickSummary}
                                onChange={(e) => setQuickSummary(e.target.value)}
                                placeholder={t('agile.backlog.quickCreatePlaceholder')}
                                required
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setQuickCreateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={quickSubmitting}>
                                {t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
