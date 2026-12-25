import type { EChartsOption } from 'echarts';
import { useMemo, useState } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { bar, referenceLines, useChartFrame } from '@/components/charts/chartPalette';
import { EChart } from '@/components/charts/EChart';
import { formatNumber, type Measure } from '@/components/reports/reportData';
import { MeasureSelect, ReportCard, ReportPage, ReportTable, useSprintState } from '@/components/reports/ReportPage';
import { useTranslation } from '@/i18n';
import type { SprintState } from '@/types/board';
import type { Project } from '@/types/org';

interface VelocitySprintRow {
    sprint_id: number;
    sprint_name: string;
    state: SprintState;
    committed_points: number;
    completed_points: number;
    committed_count: number;
    completed_count: number;
}

interface VelocityReport {
    sprints: VelocitySprintRow[];
    average_velocity_points: number;
    average_velocity_count: number;
}

export default function VelocityReportPage({ project, report }: { project: Project; report: VelocityReport }) {
    const { t, locale } = useTranslation();
    const stateLabel = useSprintState();
    const { palette, base, category, value } = useChartFrame();
    const [measure, setMeasure] = useState<Measure>(() =>
        report.sprints.some((sprint) => sprint.committed_points || sprint.completed_points) ? 'points' : 'count',
    );
    const rows = useMemo(
        () =>
            report.sprints.map((sprint) => ({
                id: sprint.sprint_id,
                name: sprint.sprint_name,
                state: sprint.state,
                committed: measure === 'points' ? sprint.committed_points : sprint.committed_count,
                completed: measure === 'points' ? sprint.completed_points : sprint.completed_count,
            })),
        [measure, report.sprints],
    );
    const closed = rows.filter((row) => row.state === 'closed');
    const average = measure === 'points' ? report.average_velocity_points : report.average_velocity_count;
    const recent = closed.slice(-3);
    const recentAverage = recent.length ? recent.reduce((sum, row) => sum + row.completed, 0) / recent.length : null;
    const committed = closed.reduce((sum, row) => sum + row.committed, 0);
    const completed = closed.reduce((sum, row) => sum + row.completed, 0);
    const number = (amount: number) => formatNumber(amount, locale);

    const option = useMemo<EChartsOption>(
        () => ({
            ...base,
            xAxis: { ...category, data: rows.map((row) => row.name) },
            yAxis: value,
            series: [
                {
                    ...bar(palette.neutral),
                    name: t('agile.reports.committed'),
                    barGap: '10%',
                    data: rows.map((row) => row.committed),
                },
                {
                    ...bar(palette.green),
                    name: t('agile.reports.completed'),
                    data: rows.map((row) => row.completed),
                    markLine: referenceLines(
                        palette,
                        average > 0
                            ? [
                                  {
                                      label: `${t('agile.reports.averageVelocity')}: ${formatNumber(average, locale)}`,
                                      value: average,
                                  },
                              ]
                            : [],
                    ),
                },
            ],
        }),
        [average, base, category, locale, palette, rows, t, value],
    );

    return (
        <ReportPage
            project={project}
            slug="velocity"
            titleTestId="velocity-title"
            controls={
                rows.length > 0 && <MeasureSelect value={measure} onChange={(next) => setMeasure(next as Measure)} />
            }
            empty={
                rows.length
                    ? undefined
                    : {
                          title: t('agile.reports.noStartedSprints'),
                          action: { label: t('agile.board.goToBacklog'), href: `/projects/${project.id}/backlog` },
                      }
            }
            stats={
                <>
                    <StatTile
                        label={t('agile.reports.averageVelocity')}
                        value={closed.length ? number(average) : '—'}
                        hint={t('agile.reports.closedSprints', { count: closed.length })}
                    />
                    <StatTile
                        label={t('agile.reports.recentVelocity')}
                        value={recentAverage === null ? '—' : number(recentAverage)}
                    />
                    <StatTile
                        label={t('agile.reports.commitmentKept')}
                        value={committed > 0 ? `${Math.round((completed / committed) * 100)}%` : '—'}
                        hint={t('agile.reports.commitmentHint')}
                    />
                    <StatTile label={t('agile.reports.completed')} value={number(completed)} />
                </>
            }
            csv={() => [
                [t('ui.colSprint'), t('ui.colState'), t('agile.reports.committed'), t('agile.reports.completed')],
                ...rows.map((row) => [row.name, stateLabel(row.state), row.committed, row.completed]),
            ]}
        >
            <ReportCard title={t('agile.reports.committedVsCompleted')}>
                <EChart option={option} height={360} testId="velocity-chart" label={t('agile.reports.velocityTitle')} />
            </ReportCard>
            <ReportCard title={t('ui.sprintBreakdown')} flush>
                <ReportTable
                    rows={rows}
                    rowKey={(row) => row.id}
                    columns={[
                        { title: t('ui.colSprint'), cell: (row) => <span className="font-medium">{row.name}</span> },
                        { title: t('ui.colState'), cell: (row) => stateLabel(row.state) },
                        {
                            title: t('agile.reports.committed'),
                            align: 'right',
                            cell: (row) => number(row.committed),
                        },
                        {
                            title: t('agile.reports.completed'),
                            align: 'right',
                            cell: (row) => number(row.completed),
                        },
                    ]}
                />
            </ReportCard>
        </ReportPage>
    );
}
