import type { EChartsOption } from 'echarts';
import { useMemo } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { line, useChartFrame } from '@/components/charts/chartPalette';
import { EChart } from '@/components/charts/EChart';
import { Delta } from '@/components/reports/Delta';
import { formatNumber, shortDate } from '@/components/reports/reportData';
import { ReportCard, ReportPage, ReportTable } from '@/components/reports/ReportPage';
import { type AnalysisFilters, filterParams, openReport, WorkFilters } from '@/components/reports/WorkFilters';
import { useTranslation } from '@/i18n';
import type { Project } from '@/types/org';

interface TimeSummary {
    completed: number;
    median_lead_days: number | null;
    median_cycle_days: number | null;
    average_age_days: number | null;
}

interface TimeTrendPoint extends TimeSummary {
    from: string;
    to: string;
    open: number;
}

export default function TimeTrendsReportPage({
    project,
    report,
}: {
    project: Project;
    report: { filters: AnalysisFilters; current: TimeSummary; previous: TimeSummary; points: TimeTrendPoint[] };
}) {
    const { t, locale } = useTranslation();
    const speed = useChartFrame();
    const age = useChartFrame({ legend: false });
    const { filters, points, current, previous } = report;
    const number = (amount: number) => formatNumber(amount, locale);
    const days = (amount: number | null) =>
        amount === null ? '—' : t('agile.reports.daysValue', { count: number(amount) });
    const span = (point: TimeTrendPoint) =>
        point.from === point.to
            ? shortDate(point.to, locale)
            : `${shortDate(point.from, locale)} – ${shortDate(point.to, locale)}`;
    const labels = useMemo(() => points.map((point) => shortDate(point.to, locale)), [locale, points]);

    const speedOption = useMemo<EChartsOption>(
        () => ({
            ...speed.base,
            xAxis: { ...speed.category, data: labels },
            yAxis: { ...speed.value, minInterval: 0 },
            series: [
                {
                    ...line(speed.palette.orange),
                    name: t('agile.reports.leadShort'),
                    showSymbol: true,
                    connectNulls: true,
                    data: points.map((point) => point.median_lead_days),
                },
                {
                    ...line(speed.palette.blue),
                    name: t('agile.reports.cycleShort'),
                    showSymbol: true,
                    connectNulls: true,
                    data: points.map((point) => point.median_cycle_days),
                },
            ],
        }),
        [labels, points, speed, t],
    );
    const ageOption = useMemo<EChartsOption>(
        () => ({
            ...age.base,
            xAxis: { ...age.category, boundaryGap: false, data: labels },
            yAxis: { ...age.value, minInterval: 0 },
            series: [
                {
                    ...line(age.palette.blue, { wash: true }),
                    name: t('agile.reports.averageAge'),
                    data: points.map((point) => point.average_age_days),
                },
            ],
        }),
        [age, labels, points, t],
    );

    const change = (key: 'median_lead_days' | 'median_cycle_days' | 'average_age_days') => (
        <Delta current={current[key]} previous={previous[key]} better="down" unit={` ${t('agile.reports.daysUnit')}`} />
    );

    return (
        <ReportPage
            project={project}
            slug="time-trends"
            titleTestId="time-trends-title"
            controls={
                <WorkFilters
                    filters={filters}
                    issueTypes={filters.issue_types}
                    assignees={filters.assignees}
                    onChange={(next) => openReport(project.id, 'time-trends', filterParams({ ...filters, ...next }))}
                />
            }
            stats={
                <>
                    <StatTile
                        label={t('agile.reports.leadShort')}
                        value={days(current.median_lead_days)}
                        hint={change('median_lead_days')}
                    />
                    <StatTile
                        label={t('agile.reports.cycleShort')}
                        value={days(current.median_cycle_days)}
                        hint={change('median_cycle_days')}
                    />
                    <StatTile
                        label={t('agile.reports.averageAge')}
                        value={days(current.average_age_days)}
                        hint={change('average_age_days')}
                    />
                    <StatTile
                        label={t('agile.reports.completed')}
                        value={number(current.completed)}
                        hint={<Delta current={current.completed} previous={previous.completed} better="up" />}
                    />
                </>
            }
            csv={() => [
                [
                    t('agile.reports.period'),
                    '',
                    t('agile.reports.leadTime'),
                    t('agile.reports.cycleTime'),
                    t('agile.reports.averageAge'),
                    t('agile.reports.completed'),
                    t('agile.reports.openItems'),
                ],
                ...points.map((point) => [
                    point.from,
                    point.to,
                    point.median_lead_days,
                    point.median_cycle_days,
                    point.average_age_days,
                    point.completed,
                    point.open,
                ]),
            ]}
        >
            <ReportCard title={t('agile.reports.timeToFinish')}>
                {current.completed ? (
                    <EChart
                        option={speedOption}
                        height={280}
                        testId="time-trends-chart"
                        label={t('agile.reports.timeToFinish')}
                    />
                ) : (
                    <p role="status" className="py-12 text-center text-sm text-[var(--text-muted)]">
                        {t('agile.reports.nothingCompleted')}
                    </p>
                )}
            </ReportCard>
            <ReportCard title={t('agile.reports.averageAgeCaption')}>
                <EChart
                    option={ageOption}
                    height={240}
                    testId="average-age-chart"
                    label={t('agile.reports.averageAgeCaption')}
                />
            </ReportCard>
            <ReportCard title={t('agile.reports.figures')} flush>
                <ReportTable
                    rows={[...points].reverse()}
                    rowKey={(point) => point.to}
                    columns={[
                        { title: t('agile.reports.period'), cell: span },
                        {
                            title: t('agile.reports.leadShort'),
                            align: 'right',
                            cell: (point) => days(point.median_lead_days),
                        },
                        {
                            title: t('agile.reports.cycleShort'),
                            align: 'right',
                            cell: (point) => days(point.median_cycle_days),
                        },
                        {
                            title: t('agile.reports.averageAge'),
                            align: 'right',
                            cell: (point) => days(point.average_age_days),
                        },
                        {
                            title: t('agile.reports.completed'),
                            align: 'right',
                            cell: (point) => number(point.completed),
                        },
                        { title: t('agile.reports.openItems'), align: 'right', cell: (point) => number(point.open) },
                    ]}
                />
            </ReportCard>
        </ReportPage>
    );
}
