import { Head, Link, router } from '@inertiajs/react';
import { AlertTriangle, CheckCircle2, CircleDashed, Clock, Hourglass, PlusCircle, UserX } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { ProjectWidgets, type ProjectWidget } from '@/components/projects/ProjectWidgets';
import { BreakdownBars, DIMENSION_LABELS, StatusBar, StatusLegend } from '@/components/reports/BreakdownBars';
import type { ReportNeeds } from '@/components/reports/reportCatalog';
import {
    type AgingItem,
    type Breakdown,
    type Dimension,
    formatNumber,
    listUrl,
    shortDate,
    type TrendPoint,
} from '@/components/reports/reportData';
import { ReportList } from '@/components/reports/ReportList';
import { IssueLink, OptionSelect, PeriodSelect, ReportCard, SegmentedControl } from '@/components/reports/ReportPage';
import { TrendCharts, UndatedNote } from '@/components/reports/TrendCharts';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { Project } from '@/types/org';

interface PeriodStats {
    created: number;
    completed: number;
    median_cycle_days: number | null;
    open: number;
}

interface SprintProgress {
    id: number;
    name: string;
    goal: string | null;
    start_date: string | null;
    end_date: string | null;
    to_do: number;
    in_progress: number;
    done: number;
    points_total: number;
    points_done: number;
}

interface Overview {
    days: number;
    from: string;
    to: string;
    total: number;
    done: number;
    current: PeriodStats;
    previous: PeriodStats;
    attention: { overdue: number; unassigned: number; stuck: number; undated_completed: number };
    trend: TrendPoint[];
    breakdowns: Breakdown[];
    oldest: AgingItem[];
    active_sprint: SprintProgress | null;
    available: Record<ReportNeeds, boolean>;
    issue_types: { id: number; name: string }[];
    assignees: { id: number; name: string }[];
}

interface Filters {
    days: number;
    issue_type_id: number | null;
    assignee: string | null;
}

/** Change against the previous period. `better` says which direction is good news. */
function Delta({
    current,
    previous,
    better,
    unit = '',
}: {
    current: number | null;
    previous: number | null;
    better?: 'up' | 'down';
    unit?: string;
}) {
    const { t, locale } = useTranslation();
    if (current === null || previous === null) return <>{t('agile.reports.noComparison')}</>;
    const change = current - previous;
    if (Math.abs(change) < 0.05) return <>{t('agile.reports.sameAsBefore')}</>;
    const good = better && change > 0 === (better === 'up');
    const tone = !better
        ? 'text-[var(--text-secondary)]'
        : good
          ? 'text-[var(--success-fg)]'
          : 'text-[var(--danger-fg)]';
    return (
        <>
            <span className={`font-semibold ${tone}`}>
                {change > 0 ? '▲' : '▼'} {formatNumber(Math.abs(change), locale)}
                {unit}
            </span>{' '}
            {t('agile.reports.vsPrevious')}
        </>
    );
}

export default function ReportsIndex({
    project,
    overview,
    filters,
}: {
    project: Project;
    overview: Overview;
    filters: Filters;
}) {
    const { t, locale } = useTranslation();
    const { current, previous, attention } = overview;

    const applyFilters = (change: Partial<Filters>) => {
        const next = { ...filters, ...change };
        router.get(
            `/projects/${project.id}/reports`,
            {
                days: next.days,
                ...(next.issue_type_id ? { issue_type_id: next.issue_type_id } : {}),
                ...(next.assignee ? { assignee: next.assignee } : {}),
            },
            { preserveState: true, preserveScroll: true, replace: true },
        );
    };
    /** The list opened from a number keeps the filters chosen here. */
    const filteredList = (extra: Parameters<typeof listUrl>[1]) =>
        listUrl(project.id, {
            typeIds: filters.issue_type_id ? [filters.issue_type_id] : [],
            assigneeIds: filters.assignee ? [filters.assignee === 'none' ? 'none' : Number(filters.assignee)] : [],
            ...extra,
        });
    const days = (value: number | null) =>
        value === null ? '—' : t('agile.reports.daysValue', { count: formatNumber(value, locale) });

    const widgets: ProjectWidget[] = [
        {
            id: 'overview',
            title: t('projectWidgets.overview'),
            wide: true,
            content: (
                <div className="grid grid-cols-2 gap-3 lg:grid-cols-5">
                    <StatTile
                        icon={CheckCircle2}
                        label={t('agile.reports.completed')}
                        value={formatNumber(current.completed, locale)}
                        hint={<Delta current={current.completed} previous={previous.completed} better="up" />}
                        href={`/projects/${project.id}/reports/created-vs-resolved?days=${overview.days}`}
                        data-testid="report-stat-completed"
                    />
                    <StatTile
                        icon={PlusCircle}
                        label={t('agile.reports.createdSeries')}
                        value={formatNumber(current.created, locale)}
                        hint={<Delta current={current.created} previous={previous.created} />}
                        href={`/projects/${project.id}/reports/created-vs-resolved?days=${overview.days}`}
                        data-testid="report-stat-created"
                    />
                    <StatTile
                        icon={CircleDashed}
                        label={t('agile.reports.openItems')}
                        value={formatNumber(current.open, locale)}
                        hint={<Delta current={current.open} previous={previous.open} better="down" />}
                        href={`/projects/${project.id}/reports/aging`}
                        data-testid="report-stat-open"
                    />
                    <StatTile
                        icon={Clock}
                        label={t('agile.reports.medianCycle')}
                        value={days(current.median_cycle_days)}
                        hint={
                            <Delta
                                current={current.median_cycle_days}
                                previous={previous.median_cycle_days}
                                better="down"
                                unit={` ${t('agile.reports.daysUnit')}`}
                            />
                        }
                        href={`/projects/${project.id}/reports/control?days=${overview.days}`}
                        data-testid="report-stat-cycle"
                    />
                    <StatTile
                        icon={AlertTriangle}
                        label={t('agile.reports.overdue')}
                        value={formatNumber(attention.overdue, locale)}
                        hint={t('agile.reports.overdueHint')}
                        href={filteredList({ due: 'overdue' })}
                        data-testid="report-stat-overdue"
                    />
                </div>
            ),
        },
        ...(overview.active_sprint
            ? [
                  {
                      id: 'sprint',
                      title: t('agile.reports.activeSprint'),
                      wide: true,
                      content: <SprintCard projectId={project.id} sprint={overview.active_sprint} />,
                  },
              ]
            : []),
        {
            id: 'weekly',
            title: t('agile.reports.createdResolvedTitle'),
            wide: true,
            content: (
                <ReportCard
                    title={t('agile.reports.createdResolvedTitle')}
                    actions={
                        <DetailLink
                            href={`/projects/${project.id}/reports/created-vs-resolved?days=${overview.days}`}
                        />
                    }
                >
                    <div className="space-y-3">
                        <UndatedNote count={attention.undated_completed} />
                        <TrendCharts points={overview.trend} />
                    </div>
                </ReportCard>
            ),
        },
        {
            id: 'breakdown',
            title: t('agile.reports.breakdownTitle'),
            content: <BreakdownCard projectId={project.id} breakdowns={overview.breakdowns} />,
        },
        {
            id: 'aging',
            title: t('agile.reports.needsAttention'),
            content: (
                <ReportCard
                    title={t('agile.reports.needsAttention')}
                    actions={<DetailLink href={`/projects/${project.id}/reports/aging`} />}
                >
                    <div className="mb-3 flex flex-wrap gap-2">
                        <AttentionLink
                            href={`/projects/${project.id}/reports/aging`}
                            icon={<Hourglass className="size-3.5" />}
                            text={t('agile.reports.stuckCount', { count: attention.stuck })}
                            active={attention.stuck > 0}
                        />
                        <AttentionLink
                            href={filteredList({ assigneeIds: ['none'] })}
                            icon={<UserX className="size-3.5" />}
                            text={t('agile.reports.unassignedCount', { count: attention.unassigned })}
                            active={attention.unassigned > 0}
                        />
                    </div>
                    {overview.oldest.length ? (
                        <>
                            <p className="mb-1 text-xs text-[var(--text-muted)]">{t('agile.reports.oldestCaption')}</p>
                            <ul className="divide-y divide-[var(--border-subtle)]">
                                {overview.oldest.map((item) => (
                                    <li key={item.issue_id} className="flex items-center gap-3 py-2 text-[13px]">
                                        <IssueLink issueKey={item.key} />
                                        <span className="min-w-0 flex-1 truncate" title={item.summary}>
                                            {item.summary}
                                        </span>
                                        <span className="shrink-0 text-xs text-[var(--text-muted)]">{item.status}</span>
                                        <span className="w-16 shrink-0 text-right font-medium tabular-nums">
                                            {days(Math.floor(item.days_in_status))}
                                        </span>
                                    </li>
                                ))}
                            </ul>
                        </>
                    ) : (
                        <p role="status" className="py-8 text-center text-sm text-[var(--text-muted)]">
                            {t('agile.reports.nothingInProgress')}
                        </p>
                    )}
                </ReportCard>
            ),
        },
        {
            id: 'catalog',
            title: t('projectWidgets.catalog'),
            wide: true,
            content: <ReportList projectId={project.id} available={overview.available} />,
        },
    ];

    return (
        <ProjectLayout project={project} activeTab="reports" tabs>
            <Head title={`${project.key} · ${t('agile.reports.title')}`} />
            <div className="mx-auto max-w-6xl space-y-4" data-testid="reports-page">
                <ProjectWidgets
                    projectId={project.id}
                    preference="reportWidgets"
                    headerLeft={
                        <div className="flex flex-wrap items-center gap-2">
                            <PeriodSelect days={overview.days} onChange={(value) => applyFilters({ days: value })} />
                            <OptionSelect
                                label={t('agile.reports.filterType')}
                                value={filters.issue_type_id ? String(filters.issue_type_id) : 'all'}
                                onChange={(value) =>
                                    applyFilters({ issue_type_id: value === 'all' ? null : Number(value) })
                                }
                                options={[
                                    { value: 'all', label: t('agile.reports.allTypes') },
                                    ...overview.issue_types.map((type) => ({
                                        value: String(type.id),
                                        label: type.name,
                                    })),
                                ]}
                                testId="report-filter-type"
                            />
                            <OptionSelect
                                label={t('agile.reports.filterAssignee')}
                                value={filters.assignee || 'all'}
                                onChange={(value) => applyFilters({ assignee: value === 'all' ? null : value })}
                                options={[
                                    { value: 'all', label: t('agile.reports.allAssignees') },
                                    { value: 'none', label: t('agile.reports.noAssignee') },
                                    ...overview.assignees.map((person) => ({
                                        value: String(person.id),
                                        label: person.name,
                                    })),
                                ]}
                                className="w-48"
                                testId="report-filter-assignee"
                            />
                            <span className="text-xs text-[var(--text-muted)] tabular-nums">
                                {shortDate(overview.from, locale)} – {shortDate(overview.to, locale)}
                            </span>
                        </div>
                    }
                    widgets={widgets}
                />
            </div>
        </ProjectLayout>
    );
}

function DetailLink({ href }: { href: string }) {
    const { t } = useTranslation();
    return (
        <Link href={href} className="text-xs text-[var(--accent-fg)] hover:underline">
            {t('agile.reports.viewReport')}
        </Link>
    );
}

function AttentionLink({ href, icon, text, active }: { href: string; icon: ReactNode; text: string; active: boolean }) {
    return (
        <Link
            href={href}
            className={`inline-flex items-center gap-1.5 rounded-md px-2 py-1 text-xs font-medium hover:underline ${
                active
                    ? 'bg-[var(--warning-bg)] text-[var(--warning-fg)]'
                    : 'bg-[var(--bg-subtle)] text-[var(--text-secondary)]'
            }`}
        >
            {icon}
            {text}
        </Link>
    );
}

function BreakdownCard({ projectId, breakdowns }: { projectId: number; breakdowns: Breakdown[] }) {
    const { t } = useTranslation();
    const [dimension, setDimension] = useState<Dimension>('status');
    const selected = breakdowns.find((entry) => entry.dimension === dimension) ?? breakdowns[0];
    return (
        <ReportCard
            title={t('agile.reports.breakdownTitle')}
            actions={<DetailLink href={`/projects/${projectId}/reports/breakdown?by=${dimension}`} />}
        >
            <div className="space-y-3">
                <SegmentedControl
                    label={t('agile.reports.groupBy')}
                    value={dimension}
                    onChange={setDimension}
                    options={breakdowns.map((entry) => ({
                        value: entry.dimension,
                        label: t(DIMENSION_LABELS[entry.dimension]),
                    }))}
                />
                <StatusLegend />
                <BreakdownBars projectId={projectId} breakdown={selected} measure="count" limit={8} />
            </div>
        </ReportCard>
    );
}

function SprintCard({ projectId, sprint }: { projectId: number; sprint: SprintProgress }) {
    const { t, locale } = useTranslation();
    const total = sprint.to_do + sprint.in_progress + sprint.done;
    const [today] = useState(() => new Date().toISOString().slice(0, 10));
    const daysLeft = sprint.end_date
        ? Math.round((Date.parse(sprint.end_date) - Date.parse(today)) / 86_400_000)
        : null;
    return (
        <ReportCard
            title={sprint.name}
            actions={<DetailLink href={`/projects/${projectId}/reports/burndown?sprint_id=${sprint.id}`} />}
        >
            <div className="space-y-2.5">
                {sprint.goal && <p className="text-[13px] text-[var(--text-secondary)]">{sprint.goal}</p>}
                <StatusBar
                    counts={{ toDo: sprint.to_do, inProgress: sprint.in_progress, done: sprint.done }}
                    max={total}
                />
                <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-1">
                    <StatusLegend />
                    <p className="text-xs text-[var(--text-secondary)] tabular-nums">
                        {t('agile.reports.sprintDone', { done: sprint.done, total })}
                        {sprint.points_total > 0 &&
                            ` · ${t('agile.reports.sprintPoints', {
                                done: formatNumber(sprint.points_done, locale),
                                total: formatNumber(sprint.points_total, locale),
                            })}`}
                        {daysLeft !== null &&
                            ` · ${
                                daysLeft >= 0
                                    ? t('agile.reports.daysLeft', { count: daysLeft })
                                    : t('agile.reports.daysLate', { count: -daysLeft })
                            }`}
                    </p>
                </div>
            </div>
        </ReportCard>
    );
}
