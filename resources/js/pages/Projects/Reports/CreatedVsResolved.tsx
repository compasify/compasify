import { router } from '@inertiajs/react';
import { StatTile } from '@/components/admin/StatTile';
import { formatNumber, type TrendPoint } from '@/components/reports/reportData';
import { PeriodSelect, ReportCard, ReportPage, ReportTable } from '@/components/reports/ReportPage';
import { TrendCharts, UndatedNote } from '@/components/reports/TrendCharts';
import { useTranslation } from '@/i18n';
import type { Project } from '@/types/org';

interface CreatedVsResolvedReport {
    days: number;
    total_created: number;
    total_resolved: number;
    undated_completed: number;
    series: TrendPoint[];
}

export default function CreatedVsResolvedReportPage({
    project,
    report,
}: {
    project: Project;
    report: CreatedVsResolvedReport;
}) {
    const { t, locale } = useTranslation();
    const net = report.total_created - report.total_resolved;
    const active = report.series.filter((point) => point.created || point.resolved).reverse();

    return (
        <ReportPage
            project={project}
            slug="created-vs-resolved"
            titleTestId="created-resolved-title"
            controls={
                <PeriodSelect
                    days={report.days}
                    onChange={(days) =>
                        router.get(
                            `/projects/${project.id}/reports/created-vs-resolved`,
                            { days },
                            { preserveState: true, preserveScroll: true, replace: true },
                        )
                    }
                />
            }
            empty={
                report.series.some((point) => point.created || point.resolved || point.cumulative_unresolved)
                    ? undefined
                    : { title: t('agile.reports.noData') }
            }
            stats={
                <>
                    <StatTile
                        label={t('agile.reports.createdSeries')}
                        value={formatNumber(report.total_created, locale)}
                    />
                    <StatTile
                        label={t('agile.reports.resolvedSeries')}
                        value={formatNumber(report.total_resolved, locale)}
                    />
                    <StatTile
                        label={t('agile.reports.netChange')}
                        value={`${net > 0 ? '+' : ''}${formatNumber(net, locale)}`}
                        hint={t('agile.reports.netChangeHint')}
                    />
                    <StatTile
                        label={t('agile.reports.openItems')}
                        value={formatNumber(report.series.at(-1)?.cumulative_unresolved ?? 0, locale)}
                    />
                </>
            }
            csv={() => [
                [
                    t('ui.colDate'),
                    t('agile.reports.createdSeries'),
                    t('agile.reports.resolvedSeries'),
                    t('agile.reports.openItems'),
                ],
                ...report.series.map((point) => [
                    point.date,
                    point.created,
                    point.resolved,
                    point.cumulative_unresolved,
                ]),
            ]}
        >
            <UndatedNote count={report.undated_completed} />
            <ReportCard title={t('agile.reports.createdResolvedTitle')}>
                <TrendCharts points={report.series} height={320} />
            </ReportCard>
            {active.length > 0 && (
                <ReportCard title={t('agile.reports.dailyFigures')} flush>
                    <ReportTable
                        rows={active}
                        rowKey={(point) => point.date}
                        columns={[
                            { title: t('ui.colDate'), cell: (point) => point.date },
                            {
                                title: t('agile.reports.createdSeries'),
                                align: 'right',
                                cell: (point) => point.created,
                            },
                            {
                                title: t('agile.reports.resolvedSeries'),
                                align: 'right',
                                cell: (point) => point.resolved,
                            },
                            {
                                title: t('agile.reports.openItems'),
                                align: 'right',
                                cell: (point) => point.cumulative_unresolved,
                            },
                        ]}
                    />
                </ReportCard>
            )}
        </ReportPage>
    );
}
