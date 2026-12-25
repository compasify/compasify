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

interface BurndownReport {
    sprint: SprintDto | null;
    sprints: SprintDto[];
    metric: string;
    initial_scope: number;
    remaining_scope: number;
    series: { date: string; ideal: number; actual: number | null }[];
    scope_events: ScopeChange[];
}

export default function BurndownReportPage({ project, report }: { project: Project; report: BurndownReport }) {
    const { t, locale } = useTranslation();
    const { palette, base, category, value } = useChartFrame();

    const navigate = (sprintId: string, metric: string) =>
        router.get(
            `/projects/${project.id}/reports/burndown`,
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
                    ...line(palette.neutral),
                    name: t('agile.reports.idealRemaining'),
                    lineStyle: { type: [6, 4], width: 1.5, color: palette.neutral },
                    data: report.series.map((point) => point.ideal),
                },
                {
                    ...line(palette.blue, { wash: true }),
                    name: t('agile.reports.actualRemaining'),
                    data: report.series.map((point) => point.actual),
                },
            ],
        }),
        [base, category, locale, palette, report.series, t, value],
    );

    return (
        <ReportPage
            project={project}
            slug="burndown"
            titleTestId="burndown-title"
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
                    <StatTile label={t('agile.reports.committed')} value={formatNumber(report.initial_scope, locale)} />
                    <StatTile
                        label={t('agile.reports.actualRemaining')}
                        value={formatNumber(report.remaining_scope, locale)}
                    />
                    <StatTile
                        label={t('agile.reports.scopeChanges')}
                        value={netScopeChange(report.scope_events)}
                        hint={t('agile.reports.changesCount', { count: report.scope_events.length })}
                    />
                    <StatTile
                        label={t('agile.reports.sprintEnds')}
                        value={report.series.length ? shortDate(report.series.at(-1)!.date, locale) : '—'}
                    />
                </>
            }
            csv={() => [
                [t('ui.colDate'), t('agile.reports.idealRemaining'), t('agile.reports.actualRemaining')],
                ...report.series.map((point) => [point.date, point.ideal, point.actual]),
            ]}
        >
            <ReportCard title={report.sprint?.name}>
                <EChart option={option} height={360} testId="burndown-chart" label={t('agile.reports.burndownTitle')} />
            </ReportCard>
            <ScopeChanges changes={report.scope_events} />
        </ReportPage>
    );
}
