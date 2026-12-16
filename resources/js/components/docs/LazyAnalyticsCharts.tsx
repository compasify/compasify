import type { EChartsOption } from 'echarts';
import { useMemo } from 'react';
import { EChart } from '@/components/charts/EChart';
import { useTranslation } from '@/i18n';
import type { DocsAnalyticsDailyPoint } from '@/types/docs';

export default function LazyAnalyticsCharts({ daily }: { daily: DocsAnalyticsDailyPoint[] }) {
    const { t } = useTranslation();

    const option = useMemo<EChartsOption>(
        () => ({
            tooltip: {
                trigger: 'axis',
            },
            legend: {
                top: 0,
                data: [t('docs.analytics.seriesViews'), t('docs.analytics.seriesUnique')],
            },
            grid: {
                left: 36,
                right: 16,
                top: 36,
                bottom: 28,
            },
            xAxis: {
                type: 'category',
                boundaryGap: false,
                data: daily.map((d) => d.day),
            },
            yAxis: {
                type: 'value',
                minInterval: 1,
            },
            series: [
                {
                    name: t('docs.analytics.seriesViews'),
                    type: 'line',
                    smooth: true,
                    data: daily.map((d) => d.views),
                    areaStyle: { opacity: 0.14 },
                    itemStyle: { color: '#0C66E4' },
                },
                {
                    name: t('docs.analytics.seriesUnique'),
                    type: 'line',
                    smooth: true,
                    data: daily.map((d) => d.unique_readers),
                    areaStyle: { opacity: 0.1 },
                    itemStyle: { color: '#1F845A' },
                },
            ],
        }),
        [daily, t],
    );

    if (daily.length === 0) {
        return (
            <div className="flex h-64 items-center justify-center rounded-lg border border-dashed border-[var(--border-default)] text-xs text-[var(--text-muted)]">
                {t('docs.analytics.noDataChart')}
            </div>
        );
    }

    return <EChart option={option} height={300} testId="docs-analytics-chart" />;
}
