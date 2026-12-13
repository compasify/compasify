import { Head, Link, usePage } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { Activity, AlertTriangle, CheckCircle2, Clock, Layers, Users } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { EChart } from '@/components/charts/EChart';
import { BoardToolbar } from '@/components/boards/BoardToolbar';
import { useProjectIssueFilter } from '@/hooks/useProjectIssueFilter';
import { EMPTY_FILTERS, matchesFilters, type BoardFilters } from '@/components/boards/boardView';
import type { TableIssueRowDto } from '@/types/views';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { ProjectWidgets } from '@/components/projects/ProjectWidgets';
import { WeeklyActivity } from '@/components/projects/WeeklyActivity';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import type { SharedPageProps, UserSummary } from '@/types/auth';
import type { StatusCategory } from '@/types/issue';
import type { Project, ProjectTeamMiniDto } from '@/types/org';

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

function categoryColor(cat: StatusCategory): string {
    if (cat === 'done') return '#1F845A';
    if (cat === 'in_progress') return '#0C66E4';
    return '#8C9BAB';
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

    const statusChartOption = useMemo<EChartsOption>(
        () => ({
            tooltip: {
                trigger: 'item',
                formatter: '{b}: {c} ({d}%)',
            },
            legend: {
                bottom: 0,
                type: 'scroll',
            },
            series: [
                {
                    name: t('projects.summaryPage.statusBreakdown'),
                    type: 'pie',
                    radius: ['50%', '74%'],
                    center: ['50%', '44%'],
                    avoidLabelOverlap: true,
                    label: { show: false },
                    data: statusBreakdown.map((st) => ({
                        name: st.name,
                        value: st.count,
                        itemStyle: { color: categoryColor(st.category) },
                    })),
                },
            ],
        }),
        [statusBreakdown, t],
    );

    const maxPriorityCount = Math.max(1, ...priorityBreakdown.map((p) => p.count));
    const maxTypeCount = Math.max(1, ...typeBreakdown.map((tp) => tp.count));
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

    return (
        <ProjectLayout project={project} activeTab="summary" tabs>
            <Head title={`${project.key} · ${t('projects.summaryPage.title')}`} />
            <div className="mx-auto max-w-6xl space-y-6" data-testid="project-summary-page">
                {initialStats.total > 0 &&
                    (filter.failed ? (
                        <p role="alert">{t('projectUi.filterError')}</p>
                    ) : filter.ready ? (
                        <BoardToolbar scope="summary" {...filter.toolbar} currentUserId={auth?.user?.id} />
                    ) : (
                        <div className="h-8 text-sm">{t('common.loading')}</div>
                    ))}
                {filter.active && !stats.total && (
                    <p role="status" className="text-sm">
                        {t('agile.board.noMatches')}
                    </p>
                )}
                <ProjectWidgets
                    projectId={project.id}
                    preference="summaryWidgets"
                    widgets={[
                        {
                            id: 'metrics',
                            title: t('projectWidgets.totals'),
                            wide: true,
                            content: (
                                <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                                    <Card>
                                        <CardContent className="flex items-center justify-between p-4">
                                            <div>
                                                <p className="text-xs text-[var(--text-muted)]">
                                                    {t('projects.summaryPage.totalIssues')}
                                                </p>
                                                <p className="text-2xl font-bold" data-testid="summary-stat-total">
                                                    {stats.total}
                                                </p>
                                                <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                                                    {t('projects.summaryPage.createdLast7Days', {
                                                        count: weekly.length
                                                            ? weekly.reduce((total, day) => total + day.created, 0)
                                                            : stats.created_last_7_days,
                                                    })}
                                                </p>
                                            </div>
                                            <Layers className="h-5 w-5 text-[var(--accent-primary)]" />
                                        </CardContent>
                                    </Card>

                                    <Card>
                                        <CardContent className="flex items-center justify-between p-4">
                                            <div>
                                                <p className="text-xs text-[var(--text-muted)]">
                                                    {t('projects.summaryPage.completedIssues')}
                                                </p>
                                                <p className="text-2xl font-bold" data-testid="summary-stat-completed">
                                                    {stats.completed}
                                                </p>
                                                <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                                                    {stats.total > 0
                                                        ? `${Math.round((stats.completed / stats.total) * 100)}%`
                                                        : '0%'}
                                                </p>
                                            </div>
                                            <CheckCircle2 className="h-5 w-5 text-[#1F845A]" />
                                        </CardContent>
                                    </Card>

                                    <Card>
                                        <CardContent className="flex items-center justify-between p-4">
                                            <div>
                                                <p className="text-xs text-[var(--text-muted)]">
                                                    {t('projects.summaryPage.openIssues')}
                                                </p>
                                                <p className="text-2xl font-bold" data-testid="summary-stat-open">
                                                    {stats.open}
                                                </p>
                                            </div>
                                            <Clock className="h-5 w-5 text-[#0C66E4]" />
                                        </CardContent>
                                    </Card>

                                    <Card>
                                        <CardContent className="flex items-center justify-between p-4">
                                            <div>
                                                <p className="text-xs text-[var(--text-muted)]">
                                                    {t('projects.summaryPage.overdueIssues')}
                                                </p>
                                                <p
                                                    className={`text-2xl font-bold ${stats.overdue > 0 ? 'text-[var(--danger-fg)]' : ''}`}
                                                    data-testid="summary-stat-overdue"
                                                >
                                                    {stats.overdue}
                                                </p>
                                            </div>
                                            <AlertTriangle
                                                className={`h-5 w-5 ${stats.overdue > 0 ? 'text-[var(--danger-fg)]' : 'text-[var(--text-muted)]'}`}
                                            />
                                        </CardContent>
                                    </Card>
                                </div>
                            ),
                        },
                        {
                            id: 'weekly',
                            title: t('projectWidgets.weekly'),
                            wide: true,
                            content: <WeeklyActivity points={weekly} dueSoon={dueSoon} />,
                        },
                        {
                            id: 'status',
                            title: t('projects.summaryPage.statusBreakdown'),
                            content: (
                                <Card>
                                    <CardHeader className="flex flex-row items-center justify-between pb-2">
                                        <CardTitle className="text-sm font-semibold">
                                            {t('projects.summaryPage.statusBreakdown')}
                                        </CardTitle>
                                        <Link
                                            className="text-xs text-[var(--accent-fg)] hover:underline"
                                            href={listUrl()}
                                        >
                                            {t('projects.views.issues')} ({stats.total})
                                        </Link>
                                    </CardHeader>
                                    <CardContent>
                                        {statusBreakdown.length === 0 ? (
                                            <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.noData')}
                                            </p>
                                        ) : (
                                            <div className="space-y-3">
                                                <EChart
                                                    option={statusChartOption}
                                                    height={240}
                                                    testId="summary-status-chart"
                                                />
                                                <div className="flex flex-wrap gap-2">
                                                    {statusBreakdown.map((st) => (
                                                        <Link
                                                            href={listUrl({ statusIds: [st.id] })}
                                                            key={st.id}
                                                            className="flex items-center gap-1.5 text-xs hover:underline"
                                                        >
                                                            <StatusBadge name={st.name} category={st.category} />
                                                            <span className="font-mono font-semibold">{st.count}</span>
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
                            id: 'priority',
                            title: t('projects.summaryPage.priorityBreakdown'),
                            content: (
                                <Card>
                                    <CardHeader className="pb-2">
                                        <CardTitle className="text-sm font-semibold">
                                            {t('projects.summaryPage.priorityBreakdown')}
                                        </CardTitle>
                                    </CardHeader>
                                    <CardContent>
                                        {priorityBreakdown.length === 0 ? (
                                            <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.noData')}
                                            </p>
                                        ) : (
                                            <div className="space-y-3 pt-1">
                                                {priorityBreakdown.map((pr) => {
                                                    const pct = Math.round((pr.count / maxPriorityCount) * 100);
                                                    return (
                                                        <div key={pr.id} className="space-y-1">
                                                            <div className="flex items-center justify-between text-xs">
                                                                <span className="inline-flex items-center gap-1.5 font-medium">
                                                                    <PriorityIcon
                                                                        slug={pr.slug}
                                                                        color={pr.color}
                                                                        size={13}
                                                                    />
                                                                    <Link
                                                                        className="hover:underline"
                                                                        href={listUrl({ priorityIds: [pr.id] })}
                                                                    >
                                                                        {pr.name}
                                                                    </Link>
                                                                </span>
                                                                <span className="font-mono text-[var(--text-muted)]">
                                                                    {pr.count}
                                                                </span>
                                                            </div>
                                                            <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                                                <div
                                                                    className="h-full rounded-full transition-all"
                                                                    style={{
                                                                        width: `${pct}%`,
                                                                        backgroundColor: pr.color || '#0C66E4',
                                                                    }}
                                                                />
                                                            </div>
                                                        </div>
                                                    );
                                                })}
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
                                <Card>
                                    <CardHeader className="pb-2">
                                        <CardTitle className="text-sm font-semibold">
                                            {t('projects.summaryPage.typeBreakdown')}
                                        </CardTitle>
                                    </CardHeader>
                                    <CardContent>
                                        {typeBreakdown.length === 0 ? (
                                            <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.noData')}
                                            </p>
                                        ) : (
                                            <div className="space-y-3 pt-1">
                                                {typeBreakdown.map((tp) => {
                                                    const pct = Math.round((tp.count / maxTypeCount) * 100);
                                                    return (
                                                        <div key={tp.id} className="space-y-1">
                                                            <div className="flex items-center justify-between text-xs">
                                                                <span className="inline-flex items-center gap-1.5 font-medium">
                                                                    <IssueTypeIcon
                                                                        slug={tp.slug}
                                                                        icon={tp.icon}
                                                                        color={tp.color}
                                                                        size={14}
                                                                    />
                                                                    <Link
                                                                        className="hover:underline"
                                                                        href={listUrl({ typeIds: [tp.id] })}
                                                                    >
                                                                        {tp.name}
                                                                    </Link>
                                                                </span>
                                                                <span className="font-mono text-[var(--text-muted)]">
                                                                    {tp.count}
                                                                </span>
                                                            </div>
                                                            <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                                                <div
                                                                    className="h-full rounded-full transition-all"
                                                                    style={{
                                                                        width: `${pct}%`,
                                                                        backgroundColor: tp.color || '#0C66E4',
                                                                    }}
                                                                />
                                                            </div>
                                                        </div>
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
                                <Card>
                                    <CardHeader className="pb-2">
                                        <CardTitle className="text-sm font-semibold">
                                            {t('projects.summaryPage.workload')}
                                        </CardTitle>
                                    </CardHeader>
                                    <CardContent>
                                        {workload.length === 0 ? (
                                            <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.noData')}
                                            </p>
                                        ) : (
                                            <div className="space-y-3 pt-1">
                                                {workload.map((row, idx) => {
                                                    const pct =
                                                        stats.total > 0
                                                            ? Math.round((row.count / stats.total) * 100)
                                                            : 0;
                                                    const name =
                                                        row.assignee?.name ?? t('projects.summaryPage.unassigned');
                                                    return (
                                                        <div
                                                            key={row.assignee?.id ?? `unassigned-${idx}`}
                                                            className="space-y-1 text-xs"
                                                        >
                                                            <div className="flex items-center justify-between gap-2">
                                                                <span className="flex items-center gap-2 min-w-0">
                                                                    <Avatar className="h-5 w-5 shrink-0">
                                                                        {row.assignee?.avatar_url && (
                                                                            <AvatarImage
                                                                                src={row.assignee.avatar_url}
                                                                            />
                                                                        )}
                                                                        <AvatarFallback className="text-[9px]">
                                                                            {name.slice(0, 2).toUpperCase()}
                                                                        </AvatarFallback>
                                                                    </Avatar>
                                                                    <Link
                                                                        href={listUrl({
                                                                            assigneeIds: [row.assignee?.id ?? 'none'],
                                                                        })}
                                                                        className="truncate font-medium hover:underline"
                                                                    >
                                                                        {name}
                                                                    </Link>
                                                                </span>
                                                                <span className="shrink-0 font-mono text-[var(--text-muted)]">
                                                                    {row.done_count}/{row.count}
                                                                </span>
                                                            </div>
                                                            <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                                                <div
                                                                    className="h-full rounded-full bg-[var(--accent-primary)] transition-all"
                                                                    style={{ width: `${pct}%` }}
                                                                />
                                                            </div>
                                                        </div>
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
                            wide: true,
                            content: (
                                <Card>
                                    <CardHeader className="pb-2">
                                        <CardTitle className="text-sm font-semibold">
                                            {t('projectUi.epicProgress')}
                                        </CardTitle>
                                    </CardHeader>
                                    <CardContent className="max-h-64 space-y-3 overflow-auto">
                                        {!epics.length && (
                                            <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                                                {t('projects.summaryPage.noData')}
                                            </p>
                                        )}
                                        {epics.map(({ epic, total, done }) => (
                                            <Link
                                                key={epic.id}
                                                href={listUrl({ epicIds: [epic.id] })}
                                                className="grid grid-cols-[minmax(0,1fr)_30%_auto] items-center gap-3 rounded p-1 text-sm hover:bg-[var(--bg-hover)]"
                                            >
                                                <span className="truncate">
                                                    <span className="mr-2 text-xs text-[var(--accent-fg)]">
                                                        {epic.key}
                                                    </span>
                                                    {epic.summary}
                                                </span>
                                                <progress
                                                    className="h-2 w-full accent-[var(--accent-primary)]"
                                                    aria-label={epic.key}
                                                    value={done}
                                                    max={total}
                                                />
                                                <span className="text-xs tabular-nums">
                                                    {done}/{total} · {Math.round((done * 100) / total)}%
                                                </span>
                                            </Link>
                                        ))}
                                    </CardContent>
                                </Card>
                            ),
                        },
                        {
                            id: 'activity',
                            title: t('projects.summaryPage.recentActivity'),
                            content: (
                                <Card>
                                    <CardHeader className="pb-2">
                                        <CardTitle className="flex items-center gap-2 text-sm font-semibold">
                                            <Activity className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{t('projects.summaryPage.recentActivity')}</span>
                                        </CardTitle>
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
                                            <div className="divide-y divide-[var(--border-subtle)]">
                                                {recentActivities.map((act) => (
                                                    <div
                                                        key={act.id}
                                                        className="flex items-start gap-2.5 py-2.5 text-xs"
                                                    >
                                                        <Avatar className="h-6 w-6 shrink-0">
                                                            {act.actor?.avatar_url && (
                                                                <AvatarImage src={act.actor.avatar_url} />
                                                            )}
                                                            <AvatarFallback className="text-[9px]">
                                                                {(act.actor?.name ?? 'SY').slice(0, 2).toUpperCase()}
                                                            </AvatarFallback>
                                                        </Avatar>
                                                        <div className="min-w-0 flex-1 space-y-0.5">
                                                            <p className="text-[var(--text-primary)]">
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
                                                                    className="font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                                                                >
                                                                    {act.issue_key}
                                                                </Link>
                                                            </p>
                                                            {(act.old_display || act.new_display) && (
                                                                <p className="text-[11px] text-[var(--text-muted)]">
                                                                    {act.old_display && (
                                                                        <span className="line-through mr-1.5">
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
                                                            <p className="text-[10px] text-[var(--text-muted)]">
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
                            id: 'teams',
                            title: t('projects.summaryPage.contributingTeams'),
                            content: (
                                <Card>
                                    <CardHeader className="pb-2">
                                        <CardTitle className="flex items-center gap-2 text-sm font-semibold">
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
                                                        <span className="flex items-center gap-2 min-w-0">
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
                    ]}
                />
            </div>
        </ProjectLayout>
    );
}
