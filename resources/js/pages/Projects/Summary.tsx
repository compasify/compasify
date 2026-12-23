import { Head, Link, usePage } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { CalendarClock, CheckCircle2, FilePlus2, Pencil, Users } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { EChart } from '@/components/charts/EChart';
import { BoardToolbar } from '@/components/boards/BoardToolbar';
import { useProjectIssueFilter } from '@/hooks/useProjectIssueFilter';
import { EMPTY_FILTERS, matchesFilters, type BoardFilters } from '@/components/boards/boardView';
import type { TableIssueRowDto } from '@/types/views';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssueTypeIcon, PriorityIcon } from '@/components/icons/JiraIcons';
import { ProjectWidgets } from '@/components/projects/ProjectWidgets';
import { WeeklyActivity } from '@/components/projects/WeeklyActivity';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import type { SharedPageProps, UserSummary } from '@/types/auth';
import type { StatusCategory } from '@/types/issue';
import type { Project, ProjectTeamMiniDto } from '@/types/org';
import { getInitials } from '@/lib/utils';

interface SummaryStats {
    total: number;
    completed: number;
    open: number;
    overdue: number;
    created_last_7_days: number;
}

interface StatusBreakdownItem {
    id: number;
    name: string;
    slug: string;
    category: StatusCategory;
    count: number;
}

interface PriorityBreakdownItem {
    id: number;
    name: string;
    slug: string;
    rank: number;
    color: string;
    count: number;
}

interface TypeBreakdownItem {
    id: number;
    name: string;
    slug: string;
    icon: string;
    color: string;
    count: number;
}

interface WorkloadItem {
    assignee: UserSummary | null;
    count: number;
    done_count: number;
}

interface SummaryActivityItem {
    id: number;
    issue_id: number;
    issue_key: string;
    issue_summary: string;
    actor: UserSummary | null;
    action: string;
    field_name: string | null;
    old_display: string | null;
    new_display: string | null;
    created_at: string;
}

interface WeeklyIssueDates {
    id: number;
    created: string | null;
    resolved: string | null;
    updated: string | null;
    due_soon: boolean;
}

const STATUS_TODO_PALETTE = ['#9F8FEF', '#FEA362', '#F87168', '#6CC3E0', '#E774BB', '#8590A2'];

function statusSliceColor(cat: StatusCategory, index: number): string {
    if (cat === 'done') return '#4BCE97';
    if (cat === 'in_progress') return '#2684FF';
    return STATUS_TODO_PALETTE[index % STATUS_TODO_PALETTE.length];
}

async function loadFilteredActivities(projectId: number, rows: TableIssueRowDto[], signal: AbortSignal) {
    const matching: SummaryActivityItem[] = [];
    const chunks: number[][] = [];
    for (let start = 0; start < rows.length; start += 200) {
        chunks.push(rows.slice(start, start + 200).map(({ id }) => id));
    }
    for (let start = 0; start < chunks.length && !signal.aborted; start += 4) {
        const batches = await Promise.all(
            chunks.slice(start, start + 4).map(async (ids) => {
                const response = await fetch(`/projects/${projectId}/summary?activity_issue_ids=${ids.join(',')}`, {
                    signal,
                    headers: buildJsonHeaders(),
                });
                if (!response.ok) throw new Error('Activity unavailable');
                const body: { recentActivities: SummaryActivityItem[] } = await response.json();
                return body.recentActivities;
            }),
        );
        matching.push(...batches.flat());
    }
    return matching
        .sort((a, b) => {
            const first = a.created_at.replace(/Z$/, '');
            const second = b.created_at.replace(/Z$/, '');
            if (first === second) return b.id - a.id;
            return first < second ? 1 : -1;
        })
        .slice(0, 20);
}

function summarize(rows: TableIssueRowDto[]) {
    const today = new Date().toISOString().slice(0, 10);
    const cutoff = Date.now() - 7 * 86400000;
    const people = new Map<number | null, WorkloadItem>();
    const stats = { total: rows.length, completed: 0, open: 0, overdue: 0, created_last_7_days: 0 };
    for (const row of rows) {
        const person = people.get(row.assignee_id) ?? { assignee: row.assignee, count: 0, done_count: 0 };
        person.count++;
        if (row.status.category === 'done') {
            stats.completed++;
            person.done_count++;
        } else {
            stats.open++;
            if (row.due_date && row.due_date < today) stats.overdue++;
        }
        if (Date.parse(row.created_at) >= cutoff) stats.created_last_7_days++;
        people.set(row.assignee_id, person);
    }
    function breakdown<T extends { id: number }>(get: (row: TableIssueRowDto) => T) {
        const groups = new Map<number, T & { count: number }>();
        for (const row of rows) {
            const item = get(row);
            const group = groups.get(item.id);
            if (group) group.count++;
            else groups.set(item.id, { ...item, count: 1 });
        }
        return [...groups.values()];
    }
    return {
        stats,
        statusBreakdown: breakdown((r) => r.status).sort((a, b) => a.id - b.id),
        priorityBreakdown: breakdown((r) => r.priority).sort((a, b) => a.rank - b.rank),
        typeBreakdown: breakdown((r) => r.issue_type),
        workload: [...people.values()].sort((a, b) => b.count - a.count),
    };
}

export default function ProjectSummary({
    project,
    stats: initialStats,
    statusBreakdown: initialStatuses = [],
    priorityBreakdown: initialPriorities = [],
    typeBreakdown: initialTypes = [],
    workload: initialWorkload = [],
    recentActivities: activities = [],
    contributingTeams = [],
    weekDates = [],
    weeklyIssues = [],
}: {
    project: Project;
    stats: SummaryStats;
    statusBreakdown?: StatusBreakdownItem[];
    priorityBreakdown?: PriorityBreakdownItem[];
    typeBreakdown?: TypeBreakdownItem[];
    workload?: WorkloadItem[];
    recentActivities?: SummaryActivityItem[];
    contributingTeams?: ProjectTeamMiniDto[];
    weekDates?: string[];
    weeklyIssues?: WeeklyIssueDates[];
}) {
    const { t } = useTranslation();
    const { projectContext, auth } = usePage<SharedPageProps>().props;
    const filter = useProjectIssueFilter(project.id, initialStats.total > 0);
    const activeMatches = filter.active && filter.matches.length ? filter.matches : null;
    const [activityResult, setActivityResult] = useState<{
        projectId: number;
        matches: TableIssueRowDto[];
        items?: SummaryActivityItem[];
    }>();
    useEffect(() => {
        if (!activeMatches) return;
        const controller = new AbortController();
        void loadFilteredActivities(project.id, activeMatches, controller.signal).then(
            (items) => {
                if (!controller.signal.aborted)
                    setActivityResult({ projectId: project.id, matches: activeMatches, items });
            },
            () => {
                if (!controller.signal.aborted) setActivityResult({ projectId: project.id, matches: activeMatches });
            },
        );
        return () => controller.abort();
    }, [activeMatches, project.id]);
    const currentActivity =
        activityResult?.projectId === project.id && activityResult.matches === activeMatches ? activityResult : null;
    const recentActivities = filter.active ? (currentActivity?.items ?? []) : activities;
    const epics = useMemo(() => {
        const counts = new Map<number, { total: number; done: number }>();
        for (const row of filter.matches) {
            if (!row.epic_id) continue;
            const count = counts.get(row.epic_id) ?? { total: 0, done: 0 };
            count.total++;
            if (row.status.category === 'done') count.done++;
            counts.set(row.epic_id, count);
        }
        return filter.metadata.epics.flatMap((epic) => {
            const count = counts.get(epic.id);
            return count ? [{ epic, ...count }] : [];
        });
    }, [filter.matches, filter.metadata.epics]);
    const listUrl = (overrides: Partial<BoardFilters> = {}) =>
        `/projects/${project.id}/issues?summaryFilters=${encodeURIComponent(JSON.stringify({ ...filter.toolbar.filters, ...overrides }))}`;
    const filtered = useMemo(() => (filter.active ? summarize(filter.matches) : null), [filter.active, filter.matches]);
    const { stats, statusBreakdown, priorityBreakdown, typeBreakdown, workload } = filtered ?? {
        stats: initialStats,
        statusBreakdown: initialStatuses,
        priorityBreakdown: initialPriorities,
        typeBreakdown: initialTypes,
        workload: initialWorkload,
    };
    const teams = projectContext?.contributingTeams ?? contributingTeams;

    const statusSlices = useMemo(
        () =>
            statusBreakdown.map((st, idx) => ({
                ...st,
                sliceColor: statusSliceColor(st.category, idx),
            })),
        [statusBreakdown],
    );

    const statusChartOption = useMemo<EChartsOption>(
        () => ({
            tooltip: {
                trigger: 'item',
                formatter: '{b}: {c} ({d}%)',
            },
            series: [
                {
                    name: t('projects.summaryPage.statusBreakdown'),
                    type: 'pie',
                    radius: ['62%', '88%'],
                    center: ['50%', '50%'],
                    avoidLabelOverlap: true,
                    itemStyle: {
                        borderRadius: 3,
                        borderColor: 'transparent',
                        borderWidth: 2,
                    },
                    label: { show: false },
                    data: statusSlices.map((st) => ({
                        name: st.name,
                        value: st.count,
                        itemStyle: { color: st.sliceColor },
                    })),
                },
            ],
        }),
        [statusSlices, t],
    );

    const maxPriorityCount = Math.max(1, ...priorityBreakdown.map((p) => p.count));
    const totalTypeCount = Math.max(
        1,
        typeBreakdown.reduce((sum, tp) => sum + tp.count, 0),
    );
    const { weekly, dueSoon } = useMemo(() => {
        const matched = filter.active ? new Set(filter.matches.map(({ id }) => id)) : null;
        const days = new Map(weekDates.map((date) => [date, { date, created: 0, resolved: 0, updated: 0 }]));
        let dueSoon = 0;
        for (const issue of weeklyIssues) {
            if (matched && !matched.has(issue.id)) continue;
            if (issue.due_soon) dueSoon++;
            for (const metric of ['created', 'resolved', 'updated'] as const) {
                const day = days.get(issue[metric] ?? '');
                if (day) day[metric]++;
            }
        }
        if (filter.ready && !filter.failed) {
            dueSoon = filter.matches.filter((issue) =>
                matchesFilters(issue, { ...EMPTY_FILTERS, due: 'due_soon' }),
            ).length;
        }
        return { weekly: [...days.values()], dueSoon };
    }, [filter.active, filter.failed, filter.matches, filter.ready, weekDates, weeklyIssues]);

    const completedLast7 = weekly.length ? weekly.reduce((sum, day) => sum + day.resolved, 0) : stats.completed;
    const updatedLast7 = weekly.length ? weekly.reduce((sum, day) => sum + day.updated, 0) : stats.total;
    const createdLast7 = weekly.length ? weekly.reduce((sum, day) => sum + day.created, 0) : stats.created_last_7_days;
    const doneStatusIds = statusBreakdown.filter((st) => st.category === 'done').map((st) => st.id);

    const summaryToolbar =
        initialStats.total > 0 ? (
            filter.failed ? (
                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                    {t('projectUi.filterError')}
                </p>
            ) : filter.ready ? (
                <BoardToolbar scope="summary" {...filter.toolbar} currentUserId={auth?.user?.id} />
            ) : (
                <div className="h-8 text-sm text-[var(--text-muted)]">{t('common.loading')}</div>
            )
        ) : undefined;

    return (
        <ProjectLayout project={project} activeTab="summary" tabs>
            <Head title={`${project.key} · ${t('projects.summaryPage.title')}`} />
            <div className="mx-auto max-w-6xl space-y-4" data-testid="project-summary-page">
                {filter.active && !stats.total && (
                    <p role="status" className="text-sm text-[var(--text-muted)]">
                        {t('agile.board.noMatches')}
                    </p>
                )}
                <ProjectWidgets
                    projectId={project.id}
                    preference="summaryWidgets"
                    headerLeft={summaryToolbar}
                    widgets={[
                        {
                            id: 'metrics',
                            title: t('projectWidgets.totals'),
                            wide: true,
                            content: (
                                <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
                                    <Link
                                        href={doneStatusIds.length ? listUrl({ statusIds: doneStatusIds }) : listUrl()}
                                        className="group flex items-center gap-3.5 rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] px-4 py-3.5 shadow-[var(--shadow-sm)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]/40"
                                    >
                                        <span className="inline-flex size-10 shrink-0 items-center justify-center rounded-lg bg-[var(--bg-subtle)] text-[#1F845A]">
                                            <CheckCircle2 className="size-5" />
                                        </span>
                                        <div className="min-w-0">
                                            <p
                                                className="truncate text-[15px] font-semibold text-[var(--text-primary)] tabular-nums"
                                                data-testid="summary-stat-completed"
                                            >
                                                {t('projects.summaryPage.statCompleted', { count: completedLast7 })}
                                            </p>
                                            <p className="truncate text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.inLast7Days')}
                                            </p>
                                        </div>
                                    </Link>

                                    <Link
                                        href={listUrl()}
                                        className="group flex items-center gap-3.5 rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] px-4 py-3.5 shadow-[var(--shadow-sm)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]/40"
                                    >
                                        <span className="inline-flex size-10 shrink-0 items-center justify-center rounded-lg bg-[var(--bg-subtle)] text-[var(--text-secondary)]">
                                            <Pencil className="size-4" />
                                        </span>
                                        <div className="min-w-0">
                                            <p
                                                className="truncate text-[15px] font-semibold text-[var(--text-primary)] tabular-nums"
                                                data-testid="summary-stat-updated"
                                            >
                                                {t('projects.summaryPage.statUpdated', { count: updatedLast7 })}
                                            </p>
                                            <p className="truncate text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.inLast7Days')}
                                            </p>
                                        </div>
                                    </Link>

                                    <Link
                                        href={listUrl()}
                                        className="group flex items-center gap-3.5 rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] px-4 py-3.5 shadow-[var(--shadow-sm)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]/40"
                                    >
                                        <span className="inline-flex size-10 shrink-0 items-center justify-center rounded-lg bg-[var(--bg-subtle)] text-[var(--text-secondary)]">
                                            <FilePlus2 className="size-4" />
                                        </span>
                                        <div className="min-w-0">
                                            <p
                                                className="truncate text-[15px] font-semibold text-[var(--text-primary)] tabular-nums"
                                                data-testid="summary-stat-created"
                                            >
                                                {t('projects.summaryPage.statCreated', { count: createdLast7 })}
                                            </p>
                                            <p className="truncate text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.inLast7Days')}
                                            </p>
                                        </div>
                                    </Link>

                                    <Link
                                        href={listUrl({ due: 'due_soon' })}
                                        className="group flex items-center gap-3.5 rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] px-4 py-3.5 shadow-[var(--shadow-sm)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]/40"
                                    >
                                        <span className="inline-flex size-10 shrink-0 items-center justify-center rounded-lg bg-[var(--bg-subtle)] text-[#E56910]">
                                            <CalendarClock className="size-5" />
                                        </span>
                                        <div className="min-w-0">
                                            <p
                                                className="truncate text-[15px] font-semibold text-[var(--text-primary)] tabular-nums"
                                                data-testid="summary-stat-due-soon"
                                            >
                                                {t('projects.summaryPage.statDueSoon', { count: dueSoon })}
                                            </p>
                                            <p className="truncate text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.inNext7Days')}
                                            </p>
                                        </div>
                                    </Link>
                                </div>
                            ),
                        },
                        {
                            id: 'status',
                            title: t('projects.summaryPage.statusBreakdown'),
                            content: (
                                <Card className="h-full">
                                    <CardHeader className="pb-2">
                                        <CardTitle className="text-[15px] font-semibold">
                                            {t('projects.summaryPage.statusBreakdown')}
                                        </CardTitle>
                                        <CardDescription className="text-xs">
                                            {t('projects.summaryPage.statusDesc')}{' '}
                                            <Link
                                                className="font-medium text-[var(--accent-fg)] hover:underline"
                                                href={listUrl()}
                                            >
                                                {t('projects.summaryPage.viewAllWorkItems')}
                                            </Link>
                                        </CardDescription>
                                    </CardHeader>
                                    <CardContent>
                                        {statusSlices.length === 0 ? (
                                            <p className="py-10 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.noData')}
                                            </p>
                                        ) : (
                                            <div className="grid items-center gap-4 sm:grid-cols-[200px_1fr]">
                                                <div className="relative mx-auto h-[200px] w-[200px]">
                                                    <EChart
                                                        option={statusChartOption}
                                                        height={200}
                                                        testId="summary-status-chart"
                                                    />
                                                    <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center text-center">
                                                        <span
                                                            className="text-2xl font-bold leading-none text-[var(--text-primary)] tabular-nums"
                                                            data-testid="summary-stat-total"
                                                        >
                                                            {stats.total}
                                                        </span>
                                                        <span className="mt-1 max-w-[96px] text-[11px] leading-tight text-[var(--text-muted)]">
                                                            {t('projects.summaryPage.totalIssues')}
                                                        </span>
                                                    </div>
                                                </div>
                                                <div className="space-y-1.5">
                                                    {statusSlices.map((st) => (
                                                        <Link
                                                            href={listUrl({ statusIds: [st.id] })}
                                                            key={st.id}
                                                            className="flex items-center justify-between gap-2 rounded-md px-2 py-1 text-[13px] transition-colors hover:bg-[var(--bg-hover)]"
                                                        >
                                                            <span className="flex min-w-0 items-center gap-2">
                                                                <span
                                                                    className="size-3 shrink-0 rounded-[3px]"
                                                                    style={{ backgroundColor: st.sliceColor }}
                                                                />
                                                                <span className="truncate text-[var(--text-primary)]">
                                                                    {st.name}
                                                                </span>
                                                            </span>
                                                            <span className="shrink-0 font-mono text-xs font-medium text-[var(--text-secondary)] tabular-nums">
                                                                {st.count}
                                                            </span>
                                                        </Link>
                                                    ))}
                                                </div>
                                            </div>
                                        )}
                                    </CardContent>
                                </Card>
                            ),
                        },
                        {
                            id: 'activity',
                            title: t('projects.summaryPage.recentActivity'),
                            content: (
                                <Card className="h-full">
                                    <CardHeader className="pb-2">
                                        <CardTitle className="text-[15px] font-semibold">
                                            {t('projects.summaryPage.recentActivity')}
                                        </CardTitle>
                                        <CardDescription className="text-xs">
                                            {t('projects.summaryPage.activityDesc')}
                                        </CardDescription>
                                    </CardHeader>
                                    <CardContent>
                                        {activeMatches && !currentActivity ? (
                                            <p role="status" className="text-xs text-[var(--text-muted)]">
                                                {t('common.loading')}
                                            </p>
                                        ) : currentActivity && !currentActivity.items ? (
                                            <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                                {t('projectWidgets.activityFailed')}
                                            </p>
                                        ) : recentActivities.length === 0 ? (
                                            <EmptyState
                                                variant="generic"
                                                title={t('projects.summaryPage.recentActivity')}
                                                description={t('projects.summaryPage.noActivity')}
                                                className="py-8"
                                            />
                                        ) : (
                                            <div className="max-h-[224px] divide-y divide-[var(--border-subtle)] overflow-y-auto pr-1">
                                                {recentActivities.map((act) => (
                                                    <div
                                                        key={act.id}
                                                        className="flex items-start gap-2.5 py-2.5 text-xs first:pt-0"
                                                    >
                                                        <Avatar className="mt-0.5 h-6 w-6 shrink-0">
                                                            {act.actor?.avatar_url && (
                                                                <AvatarImage src={act.actor.avatar_url} />
                                                            )}
                                                            <AvatarFallback className="bg-[var(--accent-primary)] text-[9px] text-white">
                                                                {getInitials(act.actor?.name ?? 'SY')}
                                                            </AvatarFallback>
                                                        </Avatar>
                                                        <div className="min-w-0 flex-1 space-y-0.5">
                                                            <p className="leading-snug text-[var(--text-primary)]">
                                                                <span className="font-semibold">
                                                                    {act.actor?.name ?? 'System'}
                                                                </span>{' '}
                                                                <span className="text-[var(--text-secondary)]">
                                                                    {act.action}
                                                                    {act.field_name ? ` ${act.field_name}` : ''}
                                                                </span>{' '}
                                                                <Link
                                                                    href={`/browse/${act.issue_key}`}
                                                                    data-issue-preview={act.issue_id}
                                                                    className="inline-flex items-center rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--accent-fg)] hover:underline"
                                                                >
                                                                    {act.issue_key}
                                                                </Link>
                                                            </p>
                                                            {(act.old_display || act.new_display) && (
                                                                <p className="text-[11px] text-[var(--text-muted)]">
                                                                    {act.old_display && (
                                                                        <span className="mr-1.5 line-through">
                                                                            {act.old_display}
                                                                        </span>
                                                                    )}
                                                                    {act.old_display && act.new_display && (
                                                                        <span className="mr-1.5">→</span>
                                                                    )}
                                                                    {act.new_display && (
                                                                        <span className="font-medium text-[var(--text-primary)]">
                                                                            {act.new_display}
                                                                        </span>
                                                                    )}
                                                                </p>
                                                            )}
                                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                                {new Date(act.created_at).toLocaleString()}
                                                            </p>
                                                        </div>
                                                    </div>
                                                ))}
                                            </div>
                                        )}
                                    </CardContent>
                                </Card>
                            ),
                        },
                        {
                            id: 'priority',
                            title: t('projects.summaryPage.priorityBreakdown'),
                            content: (
                                <Card className="h-full">
                                    <CardHeader className="pb-2">
                                        <CardTitle className="text-[15px] font-semibold">
                                            {t('projects.summaryPage.priorityBreakdown')}
                                        </CardTitle>
                                        <CardDescription className="text-xs">
                                            {t('projects.summaryPage.priorityDesc')}
                                        </CardDescription>
                                    </CardHeader>
                                    <CardContent>
                                        {priorityBreakdown.length === 0 ? (
                                            <p className="py-10 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.noData')}
                                            </p>
                                        ) : (
                                            <div className="pt-2">
                                                <div className="relative flex h-44 items-end justify-around gap-3 border-b border-[var(--border-default)] px-2 pb-1">
                                                    <div className="pointer-events-none absolute inset-x-0 top-0 border-t border-dashed border-[var(--border-subtle)]" />
                                                    <div className="pointer-events-none absolute inset-x-0 top-1/2 border-t border-dashed border-[var(--border-subtle)]" />
                                                    {priorityBreakdown.map((pr) => {
                                                        const heightPct = Math.max(
                                                            10,
                                                            Math.round((pr.count / maxPriorityCount) * 100),
                                                        );
                                                        return (
                                                            <Link
                                                                key={pr.id}
                                                                href={listUrl({ priorityIds: [pr.id] })}
                                                                className="group flex h-full w-full max-w-[56px] flex-col items-center justify-end gap-1"
                                                            >
                                                                <span className="font-mono text-xs font-medium text-[var(--text-secondary)] tabular-nums">
                                                                    {pr.count}
                                                                </span>
                                                                <div
                                                                    className="w-8 rounded-t-md transition-opacity group-hover:opacity-85"
                                                                    style={{
                                                                        height: `${heightPct}%`,
                                                                        backgroundColor: pr.color || '#8590A2',
                                                                    }}
                                                                />
                                                            </Link>
                                                        );
                                                    })}
                                                </div>
                                                <div className="mt-2 flex items-center justify-around gap-3 px-2">
                                                    {priorityBreakdown.map((pr) => (
                                                        <Link
                                                            key={pr.id}
                                                            href={listUrl({ priorityIds: [pr.id] })}
                                                            className="inline-flex max-w-[84px] items-center gap-1 truncate text-xs text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:underline"
                                                        >
                                                            <PriorityIcon slug={pr.slug} color={pr.color} size={12} />
                                                            <span className="truncate">{pr.name}</span>
                                                        </Link>
                                                    ))}
                                                </div>
                                            </div>
                                        )}
                                    </CardContent>
                                </Card>
                            ),
                        },
                        {
                            id: 'type',
                            title: t('projects.summaryPage.typeBreakdown'),
                            content: (
                                <Card className="h-full">
                                    <CardHeader className="pb-2">
                                        <CardTitle className="text-[15px] font-semibold">
                                            {t('projects.summaryPage.typeBreakdown')}
                                        </CardTitle>
                                        <CardDescription className="text-xs">
                                            {t('projects.summaryPage.typeDesc')}
                                        </CardDescription>
                                    </CardHeader>
                                    <CardContent>
                                        {typeBreakdown.length === 0 ? (
                                            <p className="py-10 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.noData')}
                                            </p>
                                        ) : (
                                            <div className="space-y-2.5">
                                                <div className="grid grid-cols-[minmax(0,140px)_1fr] items-center gap-3 text-[11px] font-medium text-[var(--text-muted)]">
                                                    <span>{t('projects.summaryPage.typeColumn')}</span>
                                                    <span>{t('projects.summaryPage.distributionColumn')}</span>
                                                </div>
                                                {typeBreakdown.map((tp) => {
                                                    const pct = Math.round((tp.count / totalTypeCount) * 100);
                                                    return (
                                                        <Link
                                                            key={tp.id}
                                                            href={listUrl({ typeIds: [tp.id] })}
                                                            className="grid grid-cols-[minmax(0,140px)_1fr] items-center gap-3 rounded-md py-1 text-[13px] transition-colors hover:bg-[var(--bg-hover)]/60"
                                                        >
                                                            <span className="flex min-w-0 items-center gap-2 font-medium text-[var(--text-primary)]">
                                                                <IssueTypeIcon
                                                                    slug={tp.slug}
                                                                    icon={tp.icon}
                                                                    color={tp.color}
                                                                    size={15}
                                                                />
                                                                <span className="truncate">{tp.name}</span>
                                                            </span>
                                                            <div className="flex items-center gap-2.5">
                                                                <div className="h-3.5 flex-1 overflow-hidden rounded bg-[var(--bg-subtle)]">
                                                                    <div
                                                                        className="h-full rounded transition-all"
                                                                        style={{
                                                                            width: `${Math.max(pct, 4)}%`,
                                                                            backgroundColor: tp.color || '#626F86',
                                                                        }}
                                                                    />
                                                                </div>
                                                                <span className="w-10 shrink-0 text-right font-mono text-xs text-[var(--text-secondary)] tabular-nums">
                                                                    {pct}%
                                                                </span>
                                                            </div>
                                                        </Link>
                                                    );
                                                })}
                                            </div>
                                        )}
                                    </CardContent>
                                </Card>
                            ),
                        },
                        {
                            id: 'workload',
                            title: t('projects.summaryPage.workload'),
                            content: (
                                <Card className="h-full">
                                    <CardHeader className="pb-2">
                                        <CardTitle className="text-[15px] font-semibold">
                                            {t('projects.summaryPage.workload')}
                                        </CardTitle>
                                        <CardDescription className="text-xs">
                                            {t('projects.summaryPage.workloadDesc')}
                                        </CardDescription>
                                    </CardHeader>
                                    <CardContent>
                                        {workload.length === 0 ? (
                                            <p className="py-10 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.noData')}
                                            </p>
                                        ) : (
                                            <div className="space-y-2.5">
                                                <div className="grid grid-cols-[minmax(0,160px)_1fr] items-center gap-3 text-[11px] font-medium text-[var(--text-muted)]">
                                                    <span>{t('projects.summaryPage.assigneeColumn')}</span>
                                                    <span>{t('projects.summaryPage.workDistributionColumn')}</span>
                                                </div>
                                                {workload.map((row, idx) => {
                                                    const pct =
                                                        stats.total > 0
                                                            ? Math.round((row.count / stats.total) * 100)
                                                            : 0;
                                                    const name =
                                                        row.assignee?.name ?? t('projects.summaryPage.unassigned');
                                                    return (
                                                        <Link
                                                            key={row.assignee?.id ?? `unassigned-${idx}`}
                                                            href={listUrl({
                                                                assigneeIds: [row.assignee?.id ?? 'none'],
                                                            })}
                                                            className="grid grid-cols-[minmax(0,160px)_1fr] items-center gap-3 rounded-md py-1 text-[13px] transition-colors hover:bg-[var(--bg-hover)]/60"
                                                        >
                                                            <span className="flex min-w-0 items-center gap-2">
                                                                <Avatar className="h-6 w-6 shrink-0">
                                                                    {row.assignee?.avatar_url && (
                                                                        <AvatarImage src={row.assignee.avatar_url} />
                                                                    )}
                                                                    <AvatarFallback className="text-[9px]">
                                                                        {getInitials(name)}
                                                                    </AvatarFallback>
                                                                </Avatar>
                                                                <span className="truncate font-medium text-[var(--text-primary)]">
                                                                    {name}
                                                                </span>
                                                            </span>
                                                            <div className="flex items-center gap-2.5">
                                                                <div className="h-3.5 flex-1 overflow-hidden rounded bg-[var(--bg-subtle)]">
                                                                    <div
                                                                        className="h-full rounded bg-[var(--accent-primary)] transition-all"
                                                                        style={{ width: `${Math.max(pct, 4)}%` }}
                                                                    />
                                                                </div>
                                                                <span className="w-12 shrink-0 text-right font-mono text-xs text-[var(--text-secondary)] tabular-nums">
                                                                    {pct}%
                                                                </span>
                                                            </div>
                                                        </Link>
                                                    );
                                                })}
                                            </div>
                                        )}
                                    </CardContent>
                                </Card>
                            ),
                        },
                        {
                            id: 'epics',
                            title: t('projectUi.epicProgress'),
                            content: (
                                <Card className="h-full">
                                    <CardHeader className="pb-2">
                                        <CardTitle className="text-[15px] font-semibold">
                                            {t('projectUi.epicProgress')}
                                        </CardTitle>
                                        <CardDescription className="text-xs">
                                            {t('projects.summaryPage.epicDesc')}
                                        </CardDescription>
                                    </CardHeader>
                                    <CardContent className="max-h-60 space-y-2.5 overflow-auto">
                                        {!epics.length && (
                                            <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.noData')}
                                            </p>
                                        )}
                                        {epics.map(({ epic, total, done }) => {
                                            const pct = Math.round((done * 100) / total);
                                            return (
                                                <Link
                                                    key={epic.id}
                                                    href={listUrl({ epicIds: [epic.id] })}
                                                    className="block space-y-1.5 rounded-md p-1.5 transition-colors hover:bg-[var(--bg-hover)]/60"
                                                >
                                                    <div className="flex items-center justify-between gap-2 text-[13px]">
                                                        <span className="min-w-0 truncate font-medium text-[var(--text-primary)]">
                                                            <span className="mr-1.5 font-mono text-xs text-[var(--accent-fg)]">
                                                                {epic.key}
                                                            </span>
                                                            {epic.summary}
                                                        </span>
                                                        <span className="shrink-0 font-mono text-xs text-[var(--text-secondary)] tabular-nums">
                                                            {done}/{total} · {pct}%
                                                        </span>
                                                    </div>
                                                    <div className="h-2.5 w-full overflow-hidden rounded bg-[var(--bg-subtle)]">
                                                        <div
                                                            className="h-full rounded bg-[#1F845A] transition-all"
                                                            style={{ width: `${pct}%` }}
                                                        />
                                                    </div>
                                                </Link>
                                            );
                                        })}
                                    </CardContent>
                                </Card>
                            ),
                        },
                        {
                            id: 'teams',
                            title: t('projects.summaryPage.contributingTeams'),
                            content: (
                                <Card className="h-full">
                                    <CardHeader className="pb-2">
                                        <CardTitle className="flex items-center gap-2 text-[15px] font-semibold">
                                            <Users className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{t('projects.summaryPage.contributingTeams')}</span>
                                        </CardTitle>
                                    </CardHeader>
                                    <CardContent>
                                        {teams.length === 0 ? (
                                            <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.header.noTeamsLinked')}
                                            </p>
                                        ) : (
                                            <div className="space-y-2">
                                                {teams.map((team) => (
                                                    <Link
                                                        key={team.id}
                                                        href={`/teams/${team.id}`}
                                                        className="flex items-center justify-between rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-xs hover:bg-[var(--bg-hover)]"
                                                    >
                                                        <span className="flex min-w-0 items-center gap-2">
                                                            <span
                                                                className="h-2.5 w-2.5 shrink-0 rounded-full"
                                                                style={{
                                                                    backgroundColor: team.avatar_color || '#0C66E4',
                                                                }}
                                                            />
                                                            <span className="truncate font-medium text-[var(--text-primary)]">
                                                                {team.name}
                                                            </span>
                                                        </span>
                                                        <Badge variant="outline" className="shrink-0 text-[10px]">
                                                            {team.member_count}
                                                        </Badge>
                                                    </Link>
                                                ))}
                                            </div>
                                        )}
                                    </CardContent>
                                </Card>
                            ),
                        },
                        {
                            id: 'weekly',
                            title: t('projectWidgets.weekly'),
                            content: <WeeklyActivity points={weekly} dueSoon={dueSoon} />,
                        },
                    ]}
                />
            </div>
        </ProjectLayout>
    );
}
