import { Link } from '@inertiajs/react';
import { AlertTriangle } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { formatNumber, listUrl } from '@/components/reports/reportData';
import { ReportCard, ReportPage, ReportTable, SegmentedControl } from '@/components/reports/ReportPage';
import {
    type AnalysisFilters,
    filterParams,
    listFilters,
    openReport,
    WorkFilters,
} from '@/components/reports/WorkFilters';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { useTranslation } from '@/i18n';
import { getInitials } from '@/lib/utils';
import type { Project } from '@/types/org';

interface Person {
    id: number | null;
    name: string | null;
    avatar_url: string | null;
    to_do: number;
    in_progress: number;
    points: number;
    remaining_minutes: number;
    unestimated: number;
    overdue: number;
    stuck: number;
}

type WorkloadMeasure = 'items' | 'points' | 'hours';

const open = (person: Person) => person.to_do + person.in_progress;
const hours = (person: Person) => person.remaining_minutes / 60;

export default function WorkloadReportPage({
    project,
    report,
}: {
    project: Project;
    report: { filters: AnalysisFilters; stuck_after_days: number; people: Person[] };
}) {
    const { t, locale } = useTranslation();
    const [measure, setMeasure] = useState<WorkloadMeasure>('items');
    const { filters, people } = report;
    const number = (amount: number) => formatNumber(amount, locale);
    const time = (amount: number) => t('agile.reports.hoursValue', { count: number(amount) });
    const name = (person: Person) => person.name ?? t('agile.reports.noAssignee');
    const amount = { items: open, points: (person: Person) => person.points, hours }[measure];
    const assigned = people.filter((person) => person.id !== null);
    const total = assigned.reduce((sum, person) => sum + amount(person), 0);
    const average = assigned.length ? total / assigned.length : 0;
    const max = Math.max(...people.map(amount), 1);
    const unassigned = people.find((person) => person.id === null);
    const sum = (key: 'overdue' | 'stuck' | 'unestimated') => people.reduce((all, person) => all + person[key], 0);
    const isHeavy = (person: Person) => person.id !== null && assigned.length > 1 && amount(person) > average * 1.5;
    const heavy = assigned.filter(isHeavy);
    const show = (value: number) => (measure === 'hours' ? time(value) : number(value));

    const personLink = (person: Person, content: ReactNode, extra: Parameters<typeof listUrl>[1] = {}) => (
        <Link
            href={listUrl(project.id, {
                ...listFilters(filters),
                assigneeIds: [person.id ?? 'none'],
                statusIds: filters.open_status_ids,
                ...extra,
            })}
            className="font-medium text-[var(--accent-fg)] hover:underline"
        >
            {content}
        </Link>
    );

    return (
        <ReportPage
            project={project}
            slug="workload"
            titleTestId="workload-title"
            image={false}
            controls={
                <WorkFilters
                    filters={filters}
                    issueTypes={filters.issue_types}
                    assignees={filters.assignees}
                    period={false}
                    onChange={(change) => openReport(project.id, 'workload', filterParams({ ...filters, ...change }))}
                />
            }
            stats={
                <>
                    <StatTile
                        label={t('agile.reports.openItems')}
                        value={number(people.reduce((all, person) => all + open(person), 0))}
                        hint={t('agile.reports.peopleCount', { count: assigned.length })}
                    />
                    <StatTile
                        label={t('agile.reports.noAssignee')}
                        value={number(unassigned ? open(unassigned) : 0)}
                        hint={t('agile.reports.unassignedHint')}
                    />
                    <StatTile
                        label={t('agile.reports.overdue')}
                        value={number(sum('overdue'))}
                        hint={t('agile.reports.overdueHint')}
                    />
                    <StatTile
                        label={t('agile.reports.stuck')}
                        value={number(sum('stuck'))}
                        hint={t('agile.reports.stuckHint', { count: report.stuck_after_days })}
                    />
                </>
            }
            csv={() => [
                [
                    t('agile.reports.byAssignee'),
                    t('ui.statusToDo'),
                    t('ui.statusInProgress'),
                    t('agile.reports.metricPoints'),
                    t('agile.reports.remainingHours'),
                    t('agile.reports.withoutEstimate'),
                    t('agile.reports.overdue'),
                    t('agile.reports.stuck'),
                ],
                ...people.map((person) => [
                    name(person),
                    person.to_do,
                    person.in_progress,
                    person.points,
                    Math.round(hours(person) * 100) / 100,
                    person.unestimated,
                    person.overdue,
                    person.stuck,
                ]),
            ]}
            empty={people.length ? undefined : { title: t('agile.reports.nothingOpen') }}
        >
            <ReportCard
                title={t('agile.reports.openPerPerson')}
                actions={
                    <SegmentedControl
                        label={t('agile.reports.measure')}
                        value={measure}
                        onChange={setMeasure}
                        options={[
                            { value: 'items', label: t('agile.reports.metricCount') },
                            { value: 'points', label: t('agile.reports.metricPoints') },
                            { value: 'hours', label: t('agile.reports.remainingHours') },
                        ]}
                    />
                }
            >
                <ul className="space-y-0.5" data-testid="workload-bars">
                    {people.map((person) => {
                        const value = amount(person);
                        return (
                            <li
                                key={person.id ?? 'none'}
                                className="grid grid-cols-[minmax(0,9rem)_minmax(0,1fr)_4.5rem] items-center gap-3 px-2 py-1.5 text-[13px]"
                            >
                                <span className="flex min-w-0 items-center gap-2" title={name(person)}>
                                    {person.id !== null && (
                                        <Avatar className="size-5 shrink-0">
                                            {person.avatar_url && <AvatarImage src={person.avatar_url} alt="" />}
                                            <AvatarFallback className="text-[9px]">
                                                {getInitials(name(person))}
                                            </AvatarFallback>
                                        </Avatar>
                                    )}
                                    <span className="truncate">{name(person)}</span>
                                </span>
                                <span className="h-3">
                                    <span
                                        className="block h-full min-w-0.5 rounded-sm"
                                        style={{
                                            width: `${(value / max) * 100}%`,
                                            background:
                                                person.id === null ? 'var(--chart-to-do)' : 'var(--chart-in-progress)',
                                        }}
                                    />
                                </span>
                                <span className="flex items-center justify-end gap-2 font-medium tabular-nums">
                                    {isHeavy(person) && (
                                        <AlertTriangle
                                            className="size-3.5 text-[var(--warning-fg)]"
                                            aria-label={t('agile.reports.aboveAverage')}
                                        />
                                    )}
                                    {show(value)}
                                </span>
                            </li>
                        );
                    })}
                </ul>
                {assigned.length > 1 && (
                    <p className="mt-2 px-2 text-xs text-[var(--text-muted)]">
                        {t('agile.reports.averagePerPerson', { count: show(average) })}
                        {heavy.length > 0 &&
                            ` · ${t('agile.reports.aboveAverage')}: ${heavy.map((person) => person.name).join(', ')}`}
                        {measure === 'hours' &&
                            sum('unestimated') > 0 &&
                            ` · ${t('agile.reports.unestimatedNote', { count: sum('unestimated') })}`}
                    </p>
                )}
            </ReportCard>
            <ReportCard title={t('agile.reports.figures')} flush>
                <ReportTable
                    rows={people}
                    rowKey={(person) => person.id ?? 'none'}
                    columns={[
                        { title: t('agile.reports.byAssignee'), cell: name },
                        {
                            title: t('agile.reports.openItems'),
                            align: 'right',
                            cell: (person) => personLink(person, number(open(person))),
                        },
                        { title: t('ui.statusToDo'), align: 'right', cell: (person) => number(person.to_do) },
                        {
                            title: t('ui.statusInProgress'),
                            align: 'right',
                            cell: (person) => number(person.in_progress),
                        },
                        {
                            title: t('agile.reports.metricPoints'),
                            align: 'right',
                            cell: (person) => number(person.points),
                        },
                        {
                            title: t('agile.reports.remainingHours'),
                            align: 'right',
                            cell: (person) => (person.unestimated === open(person) ? '—' : time(hours(person))),
                        },
                        {
                            title: t('agile.reports.overdue'),
                            align: 'right',
                            cell: (person) =>
                                person.overdue ? personLink(person, number(person.overdue), { due: 'overdue' }) : '0',
                        },
                        { title: t('agile.reports.stuck'), align: 'right', cell: (person) => number(person.stuck) },
                    ]}
                />
            </ReportCard>
        </ReportPage>
    );
}
