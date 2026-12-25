import type { EChartsOption } from 'echarts';
import { Info } from 'lucide-react';
import { useMemo } from 'react';
import { bar, line, useChartFrame } from '@/components/charts/chartPalette';
import { EChart } from '@/components/charts/EChart';
import { useTranslation } from '@/i18n';
import { bucketTrend, shortDate, type TrendPoint } from './reportData';

/** Work arriving against work finishing, and the backlog that results. */
export function TrendCharts({ points, height = 240 }: { points: TrendPoint[]; height?: number }) {
    const { t, locale } = useTranslation();
    const flow = useChartFrame();
    const backlog = useChartFrame({ legend: false });
    const buckets = useMemo(() => bucketTrend(points), [points]);
    const weekly = buckets !== points;
    const labels = useMemo(() => buckets.map((point) => shortDate(point.date, locale)), [buckets, locale]);

    const flowOption = useMemo<EChartsOption>(
        () => ({
            ...flow.base,
            xAxis: { ...flow.category, data: labels },
            yAxis: flow.value,
            series: [
                {
                    ...bar(flow.palette.blue),
                    name: t('agile.reports.createdSeries'),
                    barGap: '10%',
                    data: buckets.map((point) => point.created),
                },
                {
                    ...bar(flow.palette.green),
                    name: t('agile.reports.resolvedSeries'),
                    data: buckets.map((point) => point.resolved),
                },
            ],
        }),
        [buckets, flow, labels, t],
    );
    const backlogOption = useMemo<EChartsOption>(
        () => ({
            ...backlog.base,
            xAxis: { ...backlog.category, boundaryGap: false, data: labels },
            yAxis: backlog.value,
            series: [
                {
                    ...line(backlog.palette.blue, { wash: true }),
                    name: t('agile.reports.openItems'),
                    data: buckets.map((point) => point.cumulative_unresolved),
                },
            ],
        }),
        [backlog, buckets, labels, t],
    );

    return (
        <div className="grid gap-x-6 gap-y-4 lg:grid-cols-2">
            <figure className="min-w-0">
                <figcaption className="mb-1 text-xs text-[var(--text-muted)]">
                    {t(weekly ? 'agile.reports.flowPerWeek' : 'agile.reports.flowPerDay')}
                </figcaption>
                <EChart
                    option={flowOption}
                    height={height}
                    testId="created-resolved-chart"
                    label={t('agile.reports.createdResolvedTitle')}
                />
            </figure>
            <figure className="min-w-0">
                <figcaption className="mb-1 text-xs text-[var(--text-muted)]">
                    {t('agile.reports.openItemsCaption')}
                </figcaption>
                <EChart option={backlogOption} height={height} label={t('agile.reports.openItems')} />
            </figure>
        </div>
    );
}

export function UndatedNote({ count }: { count: number }) {
    const { t } = useTranslation();
    if (!count) return null;
    return (
        <p
            role="note"
            data-testid="undated-note"
            className="flex items-start gap-2 rounded-lg bg-[var(--warning-bg)] px-3 py-2 text-[13px] text-[var(--text-primary)]"
        >
            <Info className="mt-0.5 size-4 shrink-0 text-[var(--warning-fg)]" />
            {t('agile.reports.undatedNote', { count })}
        </p>
    );
}
