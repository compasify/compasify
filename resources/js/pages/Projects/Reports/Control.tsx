import { router } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { useMemo, useState } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { line, referenceLines, useChartFrame } from '@/components/charts/chartPalette';
import { EChart } from '@/components/charts/EChart';
import { formatNumber, percentile, rollingAverage } from '@/components/reports/reportData';
import {
    IssueLink,
    PeriodSelect,
    ReportCard,
    ReportPage,
    ReportTable,
    SegmentedControl,
} from '@/components/reports/ReportPage';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { Project } from '@/types/org';

interface ControlPoint {
    issue_id: number;
    key: string;
    summary: string;
    resolved_date: string;
    cycle_time_days: number;
    lead_time_days: number;
}

const PAGE = 50;

export default function ControlReportPage({
    project,
    report,
}: {
    project: Project;
    report: { days: number; points: ControlPoint[] };
}) {
    const { t, locale } = useTranslation();
    const { palette, base, category, value } = useChartFrame();
    const [measure, setMeasure] = useState<'cycle' | 'lead'>('cycle');
    const [shown, setShown] = useState(PAGE);
    const { points } = report;
    const values = useMemo(
        () => points.map((point) => (measure === 'cycle' ? point.cycle_time_days : point.lead_time_days)),
        [measure, points],
    );
    const p50 = percentile(values, 50);
    const p85 = percentile(values, 85);
    const mean = values.length ? values.reduce((sum, days) => sum + days, 0) / values.length : null;
    const days = (amount: number | null) =>
        amount === null ? '—' : t('agile.reports.daysValue', { count: formatNumber(amount, locale) });
    const measureName = t(measure === 'cycle' ? 'agile.reports.cycleTime' : 'agile.reports.leadTime');

    const option = useMemo<EChartsOption>(() => {
        const at = points.map((point) => Date.parse(`${point.resolved_date}T00:00:00Z`));
        const lines = [
            ...(p50 === null ? [] : [{ label: `50% ≤ ${formatNumber(p50, locale)}`, value: p50 }]),
            ...(p85 === null || p85 === p50 ? [] : [{ label: `85% ≤ ${formatNumber(p85, locale)}`, value: p85 }]),
        ];
        return {
            ...base,
            tooltip: {
                ...base.tooltip,
                trigger: 'item',
                formatter: (params) => {
                    const entry = Array.isArray(params) ? params[0] : params;
                    const point = points[entry.dataIndex];
                    const summary = document.createElement('span');
                    summary.textContent = point.summary.length > 70 ? `${point.summary.slice(0, 70)}…` : point.summary;
                    return `<strong>${point.key}</strong> ${summary.innerHTML}<br/>${measureName}: ${formatNumber(values[entry.dataIndex], locale)}`;
                },
            },
            xAxis: { ...category, type: 'time', splitLine: { show: false } },
            yAxis: value,
            series: [
                {
                    name: measureName,
                    type: 'scatter',
                    symbolSize: 10,
                    cursor: 'pointer',
                    itemStyle: { color: palette.blue, borderColor: palette.surface, borderWidth: 1.5 },
                    data: values.map((amount, index) => [at[index], amount]),
                    markLine: referenceLines(palette, lines),
                },
                {
                    ...line(palette.orange),
                    name: t('agile.reports.rollingAvg'),
                    data: rollingAverage(values).map((amount, index) => [at[index], amount]),
                },
            ],
        };
    }, [base, category, locale, measureName, p50, p85, palette, points, t, value, values]);

    const recent = useMemo(() => [...points].reverse(), [points]);

    return (
        <ReportPage
            project={project}
            slug="control"
            titleTestId="control-title"
            controls={
                <>
                    <SegmentedControl
                        label={t('agile.reports.measure')}
                        value={measure}
                        onChange={setMeasure}
                        options={[
                            { value: 'cycle', label: t('agile.reports.cycleShort') },
                            { value: 'lead', label: t('agile.reports.leadShort') },
                        ]}
                    />
                    <PeriodSelect
                        days={report.days}
                        onChange={(next) =>
                            router.get(
                                `/projects/${project.id}/reports/control`,
                                { days: next },
                                { preserveState: true, preserveScroll: true, replace: true },
                            )
                        }
                    />
                </>
            }
            stats={
                <>
                    <StatTile
                        label={t('agile.reports.completed')}
                        value={formatNumber(points.length, locale)}
                        hint={t('agile.reports.lastDays', { count: report.days })}
                    />
                    <StatTile label={t('agile.reports.halfFinishIn')} value={days(p50)} />
                    <StatTile label={t('agile.reports.mostFinishIn')} value={days(p85)} />
                    <StatTile label={t('agile.reports.average')} value={days(mean)} />
                </>
            }
            csv={() => [
                [
                    t('ui.colIssue'),
                    t('globalCreate.summaryLabel'),
                    t('agile.reports.completedOn'),
                    t('agile.reports.cycleTime'),
                    t('agile.reports.leadTime'),
                ],
                ...points.map((point) => [
                    point.key,
                    point.summary,
                    point.resolved_date,
                    point.cycle_time_days,
                    point.lead_time_days,
                ]),
            ]}
        >
            <ReportCard title={measureName}>
                {points.length ? (
                    <EChart
                        option={option}
                        height={360}
                        testId="control-chart"
                        label={t('agile.reports.controlTitle')}
                        onSelect={(index) => router.visit(`/browse/${points[index].key}`)}
                    />
                ) : (
                    <p role="status" className="py-12 text-center text-sm text-[var(--text-muted)]">
                        {t('agile.reports.nothingCompleted')}
                    </p>
                )}
            </ReportCard>
            {recent.length > 0 && (
                <ReportCard title={t('ui.completedIssuesLabel')} flush>
                    <ReportTable
                        rows={recent.slice(0, shown)}
                        rowKey={(point) => point.issue_id}
                        columns={[
                            { title: t('ui.colIssue'), cell: (point) => <IssueLink issueKey={point.key} /> },
                            { title: t('globalCreate.summaryLabel'), cell: (point) => point.summary },
                            { title: t('agile.reports.completedOn'), cell: (point) => point.resolved_date },
                            {
                                title: t('agile.reports.cycleTime'),
                                align: 'right',
                                cell: (point) => formatNumber(point.cycle_time_days, locale),
                            },
                            {
                                title: t('agile.reports.leadTime'),
                                align: 'right',
                                cell: (point) => formatNumber(point.lead_time_days, locale),
                            },
                        ]}
                    />
                    {recent.length > shown && (
                        <div className="border-t border-[var(--border-subtle)] p-2 text-center">
                            <Button variant="ghost" size="sm" onClick={() => setShown(shown + PAGE)}>
                                {t('agile.reports.showMore', { count: Math.min(PAGE, recent.length - shown) })}
                            </Button>
                        </div>
                    )}
                </ReportCard>
            )}
        </ReportPage>
    );
}
