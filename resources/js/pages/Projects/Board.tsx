import { Head, Link, router, usePage } from '@inertiajs/react';
import { useEchoPresence } from '@laravel/echo-react';
import { CalendarClock, ChartLine, Ellipsis, Settings2, SlidersHorizontal, Users, Workflow } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { BoardSidePanel, type BoardPanel } from '@/components/boards/BoardSidePanel';
import { BoardToolbar } from '@/components/boards/BoardToolbar';
import {
    type BoardFilters,
    type BoardGroupBy,
    EMPTY_FILTERS,
    daysUntil,
    formatShortDate,
    hasAnyFilter,
    initials,
    matchesFilters,
    useBoardViewPrefs,
} from '@/components/boards/boardView';
import { IssueSlideOver } from '@/components/boards/IssueSlideOver';
import { KanbanBoard } from '@/components/boards/KanbanBoard';
import { StandupBar, type StandupSpeakerId } from '@/components/boards/StandupBar';
import { EmptyState } from '@/components/empty/EmptyState';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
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
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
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

export default function ProjectBoard({
    project,
    board,
    columns,
    quickFilters,
    activeSprint,
    futureSprints,
    issues,
    querySwimlanes,
    activeQuickFilterIds,
    searchQuery,
    jqlQuery = '',
    jqlError = null,
    activeSprintCounts = null,
    statusTimeStats = [],
    permissions,
    metadata,
}: {
    project: Project;
    board: BoardDto;
    columns: BoardColumnDto[];
    quickFilters: BoardQuickFilterDto[];
    activeSprint: SprintDto | null;
    futureSprints: SprintDto[];
    issues: BoardIssueDto[];
    querySwimlanes: { name: string; issue_ids: number[] }[];
    activeQuickFilterIds: number[];
    searchQuery: string;
    jqlQuery?: string;
    jqlError?: string | null;
    activeSprintCounts?: SprintCompletionCountsDto | null;
    statusTimeStats?: StatusTimeStatDto[];
    permissions: BoardPermissions;
    metadata: BoardMetadata;
}) {
    const { t, locale } = useTranslation();
    const currentUserId = usePage<SharedPageProps>().props.auth?.user?.id ?? null;
    const view = useBoardViewPrefs(board.id, board.swimlane_by, board.card_layout);
    const [filters, setFilters] = useState<BoardFilters>({ ...EMPTY_FILTERS, text: searchQuery });
    const [panel, setPanel] = useState<BoardPanel | null>(null);
    const [standupActive, setStandupActive] = useState(false);
    const [standupSpeaker, setStandupSpeaker] = useState<StandupSpeakerId>('all');
    const isLargeScreen = useIsLargeScreen();
    const [selectedIssueId, setSelectedIssueId] = useState<number | null>(null);
    const [completeOpen, setCompleteOpen] = useState(false);
    const [targetSprintId, setTargetSprintId] = useState<string>(
        futureSprints[0]?.id ? String(futureSprints[0].id) : 'backlog',
    );
    const [completing, setCompleting] = useState(false);

    const [quickCreateOpen, setQuickCreateOpen] = useState(false);
    const [quickSummary, setQuickSummary] = useState('');
    const creatableTypes = useMemo(
        () => metadata.issueTypes.filter((it) => !it.is_subtask && it.hierarchy_level < 2),
        [metadata.issueTypes],
    );
    const [quickTypeId, setQuickTypeId] = useState(() =>
        String(
            (
                creatableTypes.find((it) => it.slug === 'task') ??
                creatableTypes.find((it) => it.slug === 'story') ??
                creatableTypes[0]
            )?.id ?? '',
        ),
    );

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

    const selectedIssue = useMemo(
        () => issues.find((i) => i.id === selectedIssueId) ?? null,
        [issues, selectedIssueId],
    );

    const applyServerFilters = (nextQfIds: number[], nextJql: string = jqlQuery) => {
        const params: Record<string, string> = {};
        if (nextQfIds.length > 0) params.qf = nextQfIds.join(',');
        if (nextJql.trim() !== '') params.jql = nextJql.trim();
        router.get(`/projects/${project.id}/board`, params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    const changeFilters = (next: BoardFilters) => {
        setFilters(next);
        // Older links carry a server-side ?q=; drop it once the user edits the live search.
        if (searchQuery && next.text !== searchQuery) applyServerFilters(activeQuickFilterIds);
    };

    const toggleQuickFilter = (qfId: number) => {
        const exists = activeQuickFilterIds.includes(qfId);
        applyServerFilters(exists ? activeQuickFilterIds.filter((id) => id !== qfId) : [...activeQuickFilterIds, qfId]);
    };

    const clearAll = () => {
        setFilters(EMPTY_FILTERS);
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

    const createIssue = (payload: Record<string, unknown>) =>
        new Promise<boolean>((resolve) => {
            let succeeded = false;
            router.post(
                `/projects/${project.id}/issues`,
                { ...payload, sprint_id: activeSprint?.id ?? null, redirect_back: true },
                {
                    preserveScroll: true,
                    preserveState: true,
                    onSuccess: () => {
                        succeeded = true;
                    },
                    onError: (errors) => {
                        toast.error(Object.values(errors)[0] ?? t('agile.board.updateFailed'));
                    },
                    onNetworkError: () => {
                        toast.error(t('agile.board.requestFailed'));
                        return false;
                    },
                    // Also fires for cancelled, network and non-validation server failures.
                    onFinish: () => resolve(succeeded),
                },
            );
        });

    const submitQuickCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!quickSummary.trim() || !quickTypeId) return;
        const ok = await createIssue({ issue_type_id: Number(quickTypeId), summary: quickSummary.trim() });
        if (ok) {
            setQuickSummary('');
            setQuickCreateOpen(false);
        }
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
        () => issues.filter((i) => matchesFilters(i, effectiveFilters)).length,
        [issues, effectiveFilters],
    );
    const filtering = hasAnyFilter(effectiveFilters) || jqlQuery.trim() !== '';

    const groupOptions: BoardGroupBy[] = board.swimlane_by === 'query' ? [...GROUP_OPTIONS, 'query'] : GROUP_OPTIONS;
    const sprintDaysLeft = activeSprint?.end_date ? daysUntil(activeSprint.end_date) : null;
    const canCreateHere = permissions.canCreate && (board.board_type === 'kanban' || Boolean(activeSprint));

    const togglePanel = (next: BoardPanel) => setPanel((cur) => (cur === next ? null : next));

    const boardElement = (
        <KanbanBoard
            projectId={project.id}
            projectKey={project.key}
            projectName={project.name}
            columns={columns}
            initialIssues={issues}
            querySwimlanes={querySwimlanes}
            metadata={metadata}
            permissions={permissions}
            groupBy={view.groupBy}
            cardLayout={view.cardLayout}
            hideDoneDays={view.hideDoneDays}
            columnMode={view.columnMode}
            scrollMode={view.scrollMode}
            filters={effectiveFilters}
            collapsedColumns={view.collapsedColumns}
            currentUserId={currentUserId}
            onToggleColumn={view.toggleColumn}
            onSelectIssue={(iss) => setSelectedIssueId(iss.id)}
            onCreateIssue={canCreateHere ? createIssue : undefined}
            onError={(msg) => toast.error(msg)}
        />
    );

    return (
        <ProjectLayout project={project} wide tabs>
            <Head title={`${project.key} · ${t('agile.board.title')}`} />
            <div className="flex min-h-[calc(100vh-10rem)]">
                <div className="min-w-0 flex-1 space-y-3">
                    <BoardToolbar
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
                        onToggleQuickFilter={toggleQuickFilter}
                        onClearAll={clearAll}
                        currentUserId={currentUserId}
                        trailing={
                            <>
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
                                        <DropdownMenuItem asChild>
                                            <Link href={`/projects/${project.id}/board/settings`}>
                                                <Settings2 className="h-4 w-4 text-[var(--text-muted)]" />
                                                {t('agile.board.configureColumns')}
                                            </Link>
                                        </DropdownMenuItem>
                                        <DropdownMenuItem asChild>
                                            <Link href={`/projects/${project.id}/board/settings`}>
                                                <SlidersHorizontal className="h-4 w-4 text-[var(--text-muted)]" />
                                                {t('agile.board.manageQuickFilters')}
                                            </Link>
                                        </DropdownMenuItem>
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

                    {filtering && (
                        <p className="text-xs text-[var(--text-muted)]" data-testid="board-filter-summary">
                            {visibleCount === 0
                                ? t('agile.board.noMatches')
                                : t('agile.board.showingCount', { shown: visibleCount, total: issues.length })}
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
                                actionLabel={permissions.canCreate ? t('empty.board.cta') : undefined}
                                onAction={permissions.canCreate ? () => setQuickCreateOpen(true) : undefined}
                            />
                        </div>
                    ) : (
                        boardElement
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
                            onResetView={view.reset}
                            onSelectIssue={(iss) => setSelectedIssueId(iss.id)}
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
                            onResetView={view.reset}
                            onSelectIssue={(iss) => {
                                setPanel(null);
                                setSelectedIssueId(iss.id);
                            }}
                        />
                    )}
                </SheetContent>
            </Sheet>

            <IssueSlideOver
                key={selectedIssue?.id ?? 'none'}
                issue={selectedIssue}
                open={Boolean(selectedIssue)}
                onClose={() => setSelectedIssueId(null)}
                metadata={metadata}
                sprints={activeSprint ? [activeSprint, ...futureSprints] : futureSprints}
                permissions={permissions}
                onUpdated={() =>
                    router.reload({
                        only: ['issues', 'querySwimlanes', 'activeSprintCounts', 'statusTimeStats'],
                    })
                }
            />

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

            <Dialog open={quickCreateOpen} onOpenChange={setQuickCreateOpen}>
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
                            <Button type="submit">{t('common.create')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
