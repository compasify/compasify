import { Link } from '@inertiajs/react';
import {
    ChevronDown,
    ChevronRight,
    ExternalLink,
    FolderKanban,
    Layers,
    Link2,
    ListChecks,
    Target,
    Trash2,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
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
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import type { TranslationKey } from '@/i18n';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { GoalDto, GoalLevel, GoalStatus } from '@/types/views';

export function goalStatusLabelKey(status: GoalStatus): TranslationKey {
    switch (status) {
        case 'on_track':
            return 'views.goals.statusOnTrack';
        case 'at_risk':
            return 'views.goals.statusAtRisk';
        case 'behind':
            return 'views.goals.statusBehind';
        case 'completed':
            return 'views.goals.statusCompleted';
        case 'paused':
            return 'views.goals.statusPaused';
    }
}

export function goalStatusBadgeClass(status: GoalStatus): string {
    switch (status) {
        case 'on_track':
            return 'border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300';
        case 'at_risk':
            return 'border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300';
        case 'behind':
            return 'border-rose-500/30 bg-rose-500/10 text-rose-700 dark:text-rose-300';
        case 'completed':
            return 'border-sky-500/30 bg-sky-500/10 text-sky-700 dark:text-sky-300';
        case 'paused':
            return 'border-[var(--border-default)] bg-[var(--bg-subtle)] text-[var(--text-muted)]';
    }
}

export function goalLevelLabelKey(level: GoalLevel): TranslationKey {
    switch (level) {
        case 'organization':
            return 'views.goals.levelOrganization';
        case 'portfolio':
            return 'views.goals.levelPortfolio';
        case 'quarterly':
            return 'views.goals.levelQuarterly';
        case 'project':
            return 'views.goals.levelProject';
    }
}

export function goalProgressBarClass(status: GoalStatus, progress: number): string {
    if (status === 'completed' || progress >= 100) return 'bg-emerald-500';
    if (status === 'at_risk') return 'bg-amber-500';
    if (status === 'behind') return 'bg-rose-500';
    if (status === 'paused') return 'bg-slate-400';
    return 'bg-[var(--accent-primary)]';
}

function userInitials(name: string): string {
    return name
        .split(/\s+/)
        .filter(Boolean)
        .slice(0, 2)
        .map((part) => part[0]?.toUpperCase() ?? '')
        .join('');
}

interface GoalTreeNode {
    goal: GoalDto;
    children: GoalTreeNode[];
}

function buildGoalTree(goals: GoalDto[]): GoalTreeNode[] {
    const byId = new Map<number, GoalDto>(goals.map((g) => [g.id, g]));
    const childrenByParent = new Map<number, GoalDto[]>();
    const roots: GoalDto[] = [];

    for (const g of goals) {
        if (g.parent_goal_id !== null && g.parent_goal_id !== g.id && byId.has(g.parent_goal_id)) {
            const list = childrenByParent.get(g.parent_goal_id) ?? [];
            list.push(g);
            childrenByParent.set(g.parent_goal_id, list);
        } else {
            roots.push(g);
        }
    }

    const buildNode = (goal: GoalDto, visited: Set<number>): GoalTreeNode => {
        const nextVisited = new Set(visited);
        nextVisited.add(goal.id);
        const kids = (childrenByParent.get(goal.id) ?? [])
            .filter((child) => !nextVisited.has(child.id))
            .map((child) => buildNode(child, nextVisited));
        return { goal, children: kids };
    };

    return roots.map((r) => buildNode(r, new Set<number>()));
}

export function GoalTree({
    goals,
    selectedGoalId,
    onSelectGoal,
    onDeleteGoal,
    onCreateClick,
    emptyActionLabel,
}: {
    goals: GoalDto[];
    selectedGoalId?: number | null;
    onSelectGoal: (goal: GoalDto) => void;
    onDeleteGoal?: (goal: GoalDto) => void | Promise<void>;
    onCreateClick?: () => void;
    emptyActionLabel?: string;
}) {
    const { t } = useTranslation();
    const [collapsedIds, setCollapsedIds] = useState<Set<number>>(() => new Set());
    const [deleteTarget, setDeleteTarget] = useState<GoalDto | null>(null);
    const [deleting, setDeleting] = useState(false);

    const tree = useMemo(() => buildGoalTree(goals), [goals]);

    const toggleExpand = (id: number) => {
        setCollapsedIds((prev) => {
            const next = new Set(prev);
            if (next.has(id)) {
                next.delete(id);
            } else {
                next.add(id);
            }
            return next;
        });
    };

    const confirmDelete = async () => {
        if (!deleteTarget || !onDeleteGoal || deleting) return;
        setDeleting(true);
        try {
            await onDeleteGoal(deleteTarget);
            setDeleteTarget(null);
        } finally {
            setDeleting(false);
        }
    };

    if (goals.length === 0) {
        return (
            <EmptyState
                variant="generic"
                title={t('views.goals.empty')}
                description={t('views.goals.subtitle')}
                actionLabel={onCreateClick ? (emptyActionLabel ?? t('views.goals.newGoal')) : undefined}
                onAction={onCreateClick}
                data-testid="goals-empty-state"
            />
        );
    }

    const renderNode = (node: GoalTreeNode, depth: number) => {
        const { goal, children } = node;
        const hasChildren = children.length > 0;
        const isCollapsed = collapsedIds.has(goal.id);
        const isSelected = selectedGoalId === goal.id;
        const pct = Math.max(0, Math.min(100, Math.round(goal.progress_percent * 10) / 10));
        const totalLinksCount = goal.links.length + goal.key_results.reduce((acc, kr) => acc + kr.links.length, 0);

        return (
            <div key={goal.id} className="space-y-1.5" data-testid={`goal-node-${goal.id}`}>
                <div
                    className={cn(
                        'group flex flex-col gap-2 rounded-xl border p-3.5 transition-colors sm:flex-row sm:items-center sm:justify-between',
                        isSelected
                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/35'
                            : 'border-[var(--border-default)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]/40',
                    )}
                    style={depth > 0 ? { marginLeft: `${Math.min(depth, 5) * 20}px` } : undefined}
                >
                    <div className="flex min-w-0 flex-1 items-start gap-2.5">
                        {hasChildren ? (
                            <button
                                type="button"
                                onClick={() => toggleExpand(goal.id)}
                                aria-label={isCollapsed ? 'Expand' : 'Collapse'}
                                data-testid={`goal-toggle-${goal.id}`}
                                className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                            >
                                {isCollapsed ? (
                                    <ChevronRight className="h-4 w-4" />
                                ) : (
                                    <ChevronDown className="h-4 w-4" />
                                )}
                            </button>
                        ) : (
                            <div className="mt-1 flex h-6 w-6 shrink-0 items-center justify-center text-[var(--accent-fg)]">
                                <Target className="h-4 w-4" />
                            </div>
                        )}

                        <div className="min-w-0 flex-1 space-y-1">
                            <div className="flex flex-wrap items-center gap-1.5">
                                <Badge variant="outline" className="gap-1 text-[11px] font-medium">
                                    <Layers className="h-3 w-3" />
                                    <span>{t(goalLevelLabelKey(goal.level))}</span>
                                </Badge>
                                <Badge
                                    variant="outline"
                                    className={cn('text-[11px] font-medium', goalStatusBadgeClass(goal.status))}
                                >
                                    {t(goalStatusLabelKey(goal.status))}
                                </Badge>
                                <Badge variant="default" className="text-[11px]">
                                    {goal.timeframe}
                                </Badge>
                                {goal.project && (
                                    <Link
                                        href={`/projects/${goal.project.id}/goals`}
                                        className="inline-flex items-center gap-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                                    >
                                        <FolderKanban className="h-3 w-3" />
                                        <span>{goal.project.key}</span>
                                    </Link>
                                )}
                            </div>

                            <div className="flex items-center gap-2">
                                <button
                                    type="button"
                                    onClick={() => onSelectGoal(goal)}
                                    data-testid={`goal-select-${goal.id}`}
                                    className="truncate text-left text-sm font-semibold text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline cursor-pointer"
                                >
                                    {goal.title}
                                </button>
                                <Link
                                    href={`/goals/${goal.id}`}
                                    title={goal.title}
                                    data-testid={`goal-open-${goal.id}`}
                                    className="shrink-0 rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                >
                                    <ExternalLink className="h-3.5 w-3.5" />
                                </Link>
                            </div>

                            <div className="flex flex-wrap items-center gap-3 text-xs text-[var(--text-muted)]">
                                <span className="inline-flex items-center gap-1.5">
                                    <Avatar className="h-4 w-4">
                                        <AvatarImage src={goal.owner.avatar_url ?? undefined} alt={goal.owner.name} />
                                        <AvatarFallback className="text-[9px]">
                                            {userInitials(goal.owner.name)}
                                        </AvatarFallback>
                                    </Avatar>
                                    <span>{goal.owner.name}</span>
                                </span>
                                <span className="inline-flex items-center gap-1">
                                    <ListChecks className="h-3.5 w-3.5" />
                                    <span>
                                        {goal.key_results.length} {t('views.goals.keyResults')}
                                    </span>
                                </span>
                                <span className="inline-flex items-center gap-1">
                                    <Link2 className="h-3.5 w-3.5" />
                                    <span>{totalLinksCount}</span>
                                </span>
                                {goal.due_date && <span>{goal.due_date}</span>}
                            </div>
                        </div>
                    </div>

                    <div className="flex items-center justify-between gap-3 sm:justify-end">
                        <div className="w-36 space-y-1">
                            <div className="flex items-center justify-between text-xs">
                                <span className="text-[var(--text-muted)]">{t('views.goals.progress')}</span>
                                <span
                                    className="font-semibold tabular-nums text-[var(--text-primary)]"
                                    data-testid={`goal-progress-${goal.id}`}
                                >
                                    {pct}%
                                </span>
                            </div>
                            <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                <div
                                    className={cn(
                                        'h-full rounded-full transition-all',
                                        goalProgressBarClass(goal.status, pct),
                                    )}
                                    style={{ width: `${pct}%` }}
                                />
                            </div>
                        </div>

                        <div className="flex items-center gap-1">
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onSelectGoal(goal)}
                                className="h-7 px-2.5 text-xs"
                                data-testid={`goal-inspect-${goal.id}`}
                            >
                                {t('common.edit')}
                            </Button>
                            {goal.can_delete && onDeleteGoal && (
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="ghost"
                                    onClick={() => setDeleteTarget(goal)}
                                    aria-label={t('views.goals.deleteGoal')}
                                    data-testid={`goal-delete-${goal.id}`}
                                    className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                >
                                    <Trash2 className="h-3.5 w-3.5" />
                                </Button>
                            )}
                        </div>
                    </div>
                </div>

                {hasChildren && !isCollapsed && (
                    <div className="space-y-1.5">{children.map((child) => renderNode(child, depth + 1))}</div>
                )}
            </div>
        );
    };

    return (
        <>
            <div className="space-y-2" data-testid="goal-tree">
                {tree.map((root) => renderNode(root, 0))}
            </div>

            <AlertDialog open={deleteTarget !== null} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('views.goals.deleteGoal')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('common.confirmDeleteDesc')}
                            {deleteTarget ? ` (${deleteTarget.title})` : ''}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={deleting}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            onClick={() => void confirmDelete()}
                            disabled={deleting}
                            className="bg-[var(--danger-primary,var(--danger-fg))] text-white hover:opacity-90"
                            data-testid="confirm-delete-goal-btn"
                        >
                            {deleting ? t('common.loading') : t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}
