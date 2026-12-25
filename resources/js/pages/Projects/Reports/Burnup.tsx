import { router } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { useMemo } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { line, useChartFrame } from '@/components/charts/chartPalette';
import { EChart } from '@/components/charts/EChart';
import { formatNumber, shortDate } from '@/components/reports/reportData';
import { MeasureSelect, ReportCard, ReportPage, SprintSelect } from '@/components/reports/ReportPage';
import { netScopeChange, type ScopeChange, ScopeChanges } from '@/components/reports/ScopeChanges';
import { useTranslation } from '@/i18n';
import type { SprintDto } from '@/types/board';
import type { Project } from '@/types/org';

interface BurnupReport {
    sprint: SprintDto | null;
    sprints: SprintDto[];
    metric: string;
    total_scope: number;
    completed_scope: number;
    series: { date: string; total_scope: number; completed: number | null; ideal_completed: number }[];
    scope_events: ScopeChange[];
}

export default function BurnupReportPage({ project, report }: { project: Project; report: BurnupReport }) {
    const { t, locale } = useTranslation();
    const { palette, base, category, value } = useChartFrame();

    const navigate = (sprintId: string, metric: string) =>
        router.get(
            `/projects/${project.id}/reports/burnup`,
            { sprint_id: sprintId, metric },
            { preserveState: true, preserveScroll: true, replace: true },
        );

    const option = useMemo<EChartsOption>(
        () => ({
            ...base,
            xAxis: {
                ...category,
                boundaryGap: false,
                data: report.series.map((point) => shortDate(point.date, locale)),
            },
            yAxis: value,
            series: [
                {
                    ...line(palette.orange),
                    name: t('agile.reports.totalScope'),
                    step: 'end',
                    data: report.series.map((point) => point.total_scope),
                },
                {
                    ...line(palette.green, { wash: true }),
                    name: t('agile.reports.completedWork'),
                    data: report.series.map((point) => point.completed),
                },
                {
                    ...line(palette.neutral),
                    name: t('agile.reports.idealProgress'),
                    lineStyle: { type: [6, 4], width: 1.5, color: palette.neutral },
                    data: report.series.map((point) => point.ideal_completed),
                },
            ],
        }),
        [base, category, locale, palette, report.series, t, value],
    );

    return (
        <ReportPage
            project={project}
            slug="burnup"
            titleTestId="burnup-title"
            controls={
                report.sprint && (
                    <>
                        <SprintSelect
                            sprints={report.sprints}
                            value={report.sprint}
                            onChange={(id) => navigate(id, report.metric)}
                        />
                        <MeasureSelect
                            value={report.metric}
                            onChange={(metric) => navigate(String(report.sprint?.id ?? ''), metric)}
                        />
                    </>
                )
            }
            empty={
                report.sprint
                    ? undefined
                    : {
                          title: t('agile.reports.noSprints'),
                          action: { label: t('agile.board.goToBacklog'), href: `/projects/${project.id}/backlog` },
                      }
            }
            stats={
                <>
                    <StatTile label={t('agile.reports.totalScope')} value={formatNumber(report.total_scope, locale)} />
                    <StatTile
                        label={t('agile.reports.completedWork')}
                        value={formatNumber(report.completed_scope, locale)}
                    />
                    <StatTile
                        label={t('agile.reports.completionRate')}
                        value={
                            report.total_scope > 0
                                ? `${Math.round((report.completed_scope / report.total_scope) * 100)}%`
                                : '—'
                        }
                    />
                    <StatTile
                        label={t('agile.reports.scopeChanges')}
                        value={netScopeChange(report.scope_events)}
                        hint={t('agile.reports.changesCount', { count: report.scope_events.length })}
                    />
                </>
            }
            csv={() => [
                [
                    t('ui.colDate'),
                    t('agile.reports.totalScope'),
                    t('agile.reports.completedWork'),
                    t('agile.reports.idealProgress'),
                ],
                ...report.series.map((point) => [
                    point.date,
                    point.total_scope,
                    point.completed,
                    point.ideal_completed,
                ]),
            ]}
        >
            <ReportCard title={report.sprint?.name}>
                <EChart option={option} height={360} testId="burnup-chart" label={t('agile.reports.burnupTitle')} />
            </ReportCard>
            <ScopeChanges changes={report.scope_events} />
        </ReportPage>
    );
}
