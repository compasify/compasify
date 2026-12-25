import { router } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { useMemo } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { line, useChartFrame } from '@/components/charts/chartPalette';
import { EChart } from '@/components/charts/EChart';
import { formatNumber, shortDate } from '@/components/reports/reportData';
import { PeriodSelect, ReportCard, ReportPage } from '@/components/reports/ReportPage';
import { useTranslation } from '@/i18n';
import type { Project } from '@/types/org';

interface CfdPoint {
    date: string;
    to_do: number;
    in_progress: number;
    done: number;
}

export default function CfdReportPage({
    project,
    report,
}: {
    project: Project;
    report: { days: number; series: CfdPoint[] };
}) {
    const { t, locale } = useTranslation();
    const { palette, base, category, value } = useChartFrame();
    const first = report.series[0];
    const last = report.series.at(-1);
    const change = (key: 'to_do' | 'in_progress' | 'done') => {
        const amount = (last?.[key] ?? 0) - (first?.[key] ?? 0);
        return t('agile.reports.changeInPeriod', {
            change: `${amount > 0 ? '+' : ''}${formatNumber(amount, locale)}`,
        });
    };
    const averageWip = report.series.length
        ? report.series.reduce((sum, point) => sum + point.in_progress, 0) / report.series.length
        : 0;

    const option = useMemo<EChartsOption>(() => {
        const band = (name: string, color: string, data: number[]) => ({
            ...line(color),
            name,
            stack: 'total',
            areaStyle: { color, opacity: 0.55 },
            data,
        });
        return {
            ...base,
            xAxis: {
                ...category,
                boundaryGap: false,
                data: report.series.map((point) => shortDate(point.date, locale)),
            },
            yAxis: value,
            series: [
                band(
                    t('ui.statusDone'),
                    palette.green,
                    report.series.map((point) => point.done),
                ),
                band(
                    t('ui.statusInProgress'),
                    palette.blue,
                    report.series.map((point) => point.in_progress),
                ),
                band(
                    t('ui.statusToDo'),
                    palette.neutral,
                    report.series.map((point) => point.to_do),
                ),
            ],
        };
    }, [base, category, locale, palette, report.series, t, value]);

    return (
        <ReportPage
            project={project}
            slug="cfd"
            titleTestId="cfd-title"
            controls={
                <PeriodSelect
                    days={report.days}
                    onChange={(days) =>
                        router.get(
                            `/projects/${project.id}/reports/cfd`,
                            { days },
                            { preserveState: true, preserveScroll: true, replace: true },
                        )
                    }
                />
            }
            empty={
                last && last.to_do + last.in_progress + last.done > 0 ? undefined : { title: t('agile.reports.noData') }
            }
            stats={
                <>
                    <StatTile
                        label={t('ui.statusToDo')}
                        value={formatNumber(last?.to_do ?? 0, locale)}
                        hint={change('to_do')}
                    />
                    <StatTile
                        label={t('ui.statusInProgress')}
                        value={formatNumber(last?.in_progress ?? 0, locale)}
                        hint={change('in_progress')}
                    />
                    <StatTile
                        label={t('ui.statusDone')}
                        value={formatNumber(last?.done ?? 0, locale)}
                        hint={change('done')}
                    />
                    <StatTile label={t('agile.reports.averageWip')} value={formatNumber(averageWip, locale)} />
                </>
            }
            csv={() => [
                [t('ui.colDate'), t('ui.statusToDo'), t('ui.statusInProgress'), t('ui.statusDone')],
                ...report.series.map((point) => [point.date, point.to_do, point.in_progress, point.done]),
            ]}
        >
            <ReportCard title={t('agile.reports.itemsByStage')}>
                <EChart option={option} height={380} testId="cfd-chart" label={t('agile.reports.cfdTitle')} />
            </ReportCard>
        </ReportPage>
    );
}
