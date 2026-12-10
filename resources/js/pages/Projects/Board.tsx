import { Head, Link, router } from '@inertiajs/react';
import { Plus, Search, Settings, SlidersHorizontal } from 'lucide-react';
import { useMemo, useState } from 'react';
import { IssueSlideOver } from '@/components/boards/IssueSlideOver';
import { KanbanBoard } from '@/components/boards/KanbanBoard';
import { EmptyState } from '@/components/empty/EmptyState';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type {
    BoardColumnDto,
    BoardDto,
    BoardIssueDto,
    BoardMetadata,
    BoardPermissions,
    BoardQuickFilterDto,
    SprintDto,
} from '@/types/board';
import type { Project } from '@/types/org';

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
    permissions: BoardPermissions;
    metadata: BoardMetadata;
}) {
    const { t } = useTranslation();
    const [selectedIssueId, setSelectedIssueId] = useState<number | null>(null);
    const [searchText, setSearchText] = useState(searchQuery);
    const [errorBanner, setErrorBanner] = useState<string | null>(null);
    const [completeOpen, setCompleteOpen] = useState(false);
    const [targetSprintId, setTargetSprintId] = useState<string>(
        futureSprints[0]?.id ? String(futureSprints[0].id) : 'backlog',
    );
    const [completing, setCompleting] = useState(false);

    const [quickCreateOpen, setQuickCreateOpen] = useState(false);
    const [quickSummary, setQuickSummary] = useState('');
    const [quickTypeId, setQuickTypeId] = useState(
        String((metadata.issueTypes.find((it) => it.slug === 'story') ?? metadata.issueTypes[0])?.id ?? ''),
    );

    const selectedIssue = useMemo(
        () => issues.find((i) => i.id === selectedIssueId) ?? null,
        [issues, selectedIssueId],
    );

    const applyFilters = (nextQfIds: number[], nextQ: string) => {
        const params: Record<string, string> = {};
        if (nextQfIds.length > 0) params.qf = nextQfIds.join(',');
        if (nextQ.trim()) params.q = nextQ.trim();
        router.get(`/projects/${project.id}/board`, params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    const toggleQuickFilter = (qfId: number) => {
        const exists = activeQuickFilterIds.includes(qfId);
        const next = exists ? activeQuickFilterIds.filter((id) => id !== qfId) : [...activeQuickFilterIds, qfId];
        applyFilters(next, searchText);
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

    const submitQuickCreate = (e: React.FormEvent) => {
        e.preventDefault();
        if (!quickSummary.trim() || !quickTypeId) return;
        router.post(
            `/projects/${project.id}/issues`,
            {
                issue_type_id: Number(quickTypeId),
                summary: quickSummary.trim(),
                sprint_id: activeSprint?.id ?? null,
                redirect_back: true,
            },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setQuickSummary('');
                    setQuickCreateOpen(false);
                },
            },
        );
    };

    const doneStatusIds = useMemo(
        () => new Set(metadata.statuses.filter((s) => s.category === 'done').map((s) => s.id)),
        [metadata.statuses],
    );
    const doneCount = issues.filter((i) => doneStatusIds.has(i.status_id)).length;
    const incompleteCount = issues.length - doneCount;

    return (
        <ProjectLayout project={project} wide>
            <Head title={`${project.key} · ${t('m2.board.title')}`} />
            <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <div className="flex items-center gap-2.5">
                            <h1 className="text-2xl font-bold tracking-tight" data-testid="board-title">
                                {activeSprint ? activeSprint.name : board.name}
                            </h1>
                            <Badge variant="primary">{board.board_type.toUpperCase()}</Badge>
                            {activeSprint && <Badge variant="success">{t('m2.backlog.activeBadge')}</Badge>}
                        </div>
                        {activeSprint?.goal && (
                            <p className="mt-0.5 text-sm text-[var(--text-muted)]">{activeSprint.goal}</p>
                        )}
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                        {permissions.canCreate && (board.board_type === 'kanban' || activeSprint) && (
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => setQuickCreateOpen(true)}
                                data-testid="board-quick-create-btn"
                            >
                                <Plus className="h-4 w-4" />
                                <span>{t('projects.createIssue')}</span>
                            </Button>
                        )}
                        {activeSprint && permissions.canManageSprints && (
                            <Button
                                type="button"
                                size="sm"
                                onClick={() => setCompleteOpen(true)}
                                data-testid="board-complete-sprint-btn"
                            >
                                {t('m2.board.completeSprint')}
                            </Button>
                        )}
                        <Link href={`/projects/${project.id}/board/settings`}>
                            <Button type="button" size="sm" variant="ghost" className="gap-1.5">
                                <SlidersHorizontal className="h-4 w-4" />
                                <span>{t('m2.board.boardSettings')}</span>
                            </Button>
                        </Link>
                    </div>
                </div>

                {/* Filter & Search Bar */}
                <div className="flex flex-wrap items-center gap-3">
                    <form
                        onSubmit={(e) => {
                            e.preventDefault();
                            applyFilters(activeQuickFilterIds, searchText);
                        }}
                        className="relative w-64"
                    >
                        <Search className="absolute left-2.5 top-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
                        <Input
                            value={searchText}
                            onChange={(e) => setSearchText(e.target.value)}
                            placeholder={t('m2.board.searchPlaceholder')}
                            className="h-8 pl-8 text-xs"
                            data-testid="board-search-input"
                        />
                    </form>

                    {quickFilters.length > 0 && (
                        <div className="flex flex-wrap items-center gap-1.5" data-testid="board-quick-filters">
                            {quickFilters.map((qf) => {
                                const active = activeQuickFilterIds.includes(qf.id);
                                return (
                                    <button
                                        key={qf.id}
                                        type="button"
                                        onClick={() => toggleQuickFilter(qf.id)}
                                        data-testid={`quick-filter-${qf.id}`}
                                        className={`rounded-full border px-3 py-1 text-xs font-medium transition-colors cursor-pointer ${
                                            active
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                        }`}
                                    >
                                        {qf.name}
                                    </button>
                                );
                            })}
                        </div>
                    )}

                    <div className="ml-auto flex items-center gap-2 text-xs text-[var(--text-muted)]">
                        <Settings className="h-3.5 w-3.5" />
                        <span>
                            {t('m2.board.swimlanes')}:{' '}
                            <strong className="text-[var(--text-primary)]">{board.swimlane_by}</strong>
                        </span>
                    </div>
                </div>

                {errorBanner && (
                    <div
                        data-testid="board-error-banner"
                        className="flex items-center justify-between rounded-md border border-[var(--danger-fg)]/40 bg-[var(--danger-fg)]/10 px-3 py-2 text-xs text-[var(--danger-fg)]"
                    >
                        <span>{errorBanner}</span>
                        <button type="button" onClick={() => setErrorBanner(null)} className="underline cursor-pointer">
                            {t('common.close')}
                        </button>
                    </div>
                )}

                {board.board_type === 'scrum' && !activeSprint ? (
                    <EmptyState
                        variant="board"
                        title={t('m2.board.noActiveSprintTitle')}
                        description={t('m2.board.noActiveSprintDesc')}
                        actionLabel={t('m2.board.goToBacklog')}
                        actionHref={`/projects/${project.id}/backlog`}
                    />
                ) : issues.length === 0 && activeQuickFilterIds.length === 0 && !searchQuery ? (
                    <div className="space-y-4">
                        <KanbanBoard
                            projectId={project.id}
                            board={board}
                            columns={columns}
                            initialIssues={issues}
                            querySwimlanes={querySwimlanes}
                            metadata={metadata}
                            permissions={permissions}
                            onSelectIssue={(iss) => setSelectedIssueId(iss.id)}
                            onError={(msg) => setErrorBanner(msg)}
                        />
                        <EmptyState
                            variant="board"
                            actionLabel={permissions.canCreate ? t('empty.board.cta') : undefined}
                            onAction={permissions.canCreate ? () => setQuickCreateOpen(true) : undefined}
                        />
                    </div>
                ) : (
                    <KanbanBoard
                        projectId={project.id}
                        board={board}
                        columns={columns}
                        initialIssues={issues}
                        querySwimlanes={querySwimlanes}
                        metadata={metadata}
                        permissions={permissions}
                        onSelectIssue={(iss) => setSelectedIssueId(iss.id)}
                        onError={(msg) => setErrorBanner(msg)}
                    />
                )}
            </div>

            <IssueSlideOver
                key={selectedIssue?.id ?? 'none'}
                issue={selectedIssue}
                open={Boolean(selectedIssue)}
                onClose={() => setSelectedIssueId(null)}
                metadata={metadata}
                sprints={activeSprint ? [activeSprint, ...futureSprints] : futureSprints}
                permissions={permissions}
                onUpdated={() => router.reload({ only: ['issues', 'querySwimlanes'] })}
            />

            <Dialog open={completeOpen} onOpenChange={setCompleteOpen}>
                <DialogContent className="max-w-md" data-testid="complete-sprint-modal">
                    <DialogHeader>
                        <DialogTitle>
                            {t('m2.backlog.completeSprint')}: {activeSprint?.name}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitCompleteSprint} className="space-y-4">
                        <div className="space-y-1 text-xs text-[var(--text-secondary)]">
                            <p>{t('m2.backlog.completedCount', { count: doneCount })}</p>
                            <p>{t('m2.backlog.incompleteCount', { count: incompleteCount })}</p>
                        </div>

                        {incompleteCount > 0 && (
                            <div className="space-y-1">
                                <Label>{t('m2.backlog.moveIncompleteTo')}</Label>
                                <Select value={targetSprintId} onValueChange={setTargetSprintId}>
                                    <SelectTrigger data-testid="complete-target-sprint-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="backlog">{t('m2.backlog.newBacklogTarget')}</SelectItem>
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
                                {completing ? t('common.saving') : t('m2.backlog.completeSprint')}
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
                                    {metadata.issueTypes
                                        .filter((it) => !it.is_subtask && it.hierarchy_level < 2)
                                        .map((it) => (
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
                                placeholder={t('m2.backlog.quickCreatePlaceholder')}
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
