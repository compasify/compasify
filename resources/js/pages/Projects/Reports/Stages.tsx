import { Link } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { useMemo } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { bar, useChartFrame } from '@/components/charts/chartPalette';
import { EChart } from '@/components/charts/EChart';
import { formatNumber, listUrl } from '@/components/reports/reportData';
import { ReportCard, ReportPage, ReportTable } from '@/components/reports/ReportPage';
import {
    type AnalysisFilters,
    filterParams,
    listFilters,
    openReport,
    WorkFilters,
} from '@/components/reports/WorkFilters';
import { useTranslation } from '@/i18n';
import type { StatusCategory } from '@/types/issue';
import type { Project } from '@/types/org';

interface Stage {
    status_id: number;
    name: string;
    category: StatusCategory;
    items: number;
    median_days: number;
    p85_days: number;
    average_days: number;
    share: number;
    now: number;
}

export default function StagesReportPage({
    project,
    report,
}: {
    project: Project;
    report: {
        filters: AnalysisFilters;
        completed: number;
        median_lead_days: number | null;
        flow_efficiency: number | null;
        stages: Stage[];
    };
}) {
    const { t, locale } = useTranslation();
    const { palette, base, category, value } = useChartFrame();
    const { filters } = report;
    const number = (amount: number) => formatNumber(amount, locale);
    const days = (amount: number | null) =>
        amount === null ? '—' : t('agile.reports.daysValue', { count: number(amount) });
    const measured = useMemo(() => report.stages.filter((stage) => stage.items > 0), [report.stages]);
    const longest = measured.reduce<Stage | null>(
        (slowest, stage) => (slowest && slowest.share >= stage.share ? slowest : stage),
        null,
    );

    const option = useMemo<EChartsOption>(
        () => ({
            ...base,
            tooltip: { ...base.tooltip, axisPointer: { type: 'shadow' } },
            xAxis: { ...value, minInterval: 0 },
            yAxis: { ...category, inverse: true, data: measured.map((stage) => stage.name) },
            series: [
                {
                    name: t('agile.reports.medianMark'),
                    color: palette.blue,
                    pick: (stage: Stage) => stage.median_days,
                },
                {
                    name: t('agile.reports.p85Mark'),
                    color: palette.neutral,
                    pick: (stage: Stage) => stage.p85_days,
                },
            ].map(({ name, color, pick }) => ({
                ...bar(color),
                name,
                barMaxWidth: 14,
                barGap: '15%',
                itemStyle: { color, borderRadius: [0, 4, 4, 0] },
                data: measured.map(pick),
            })),
        }),
        [base, category, measured, palette, t, value],
    );

    return (
        <ReportPage
            project={project}
            slug="stages"
            titleTestId="stages-title"
            controls={
                <WorkFilters
                    filters={filters}
                    issueTypes={filters.issue_types}
                    assignees={filters.assignees}
                    onChange={(change) => openReport(project.id, 'stages', filterParams({ ...filters, ...change }))}
                />
            }
            stats={
                <>
                    <StatTile
                        label={t('agile.reports.completed')}
                        value={number(report.completed)}
                        hint={t('agile.reports.lastDays', { count: filters.days })}
                    />
                    <StatTile
                        label={t('agile.reports.leadShort')}
                        value={days(report.median_lead_days)}
                        hint={t('agile.reports.leadHint')}
                    />
                    <StatTile
                        label={t('agile.reports.flowEfficiency')}
                        value={report.flow_efficiency === null ? '—' : `${number(report.flow_efficiency)}%`}
                        hint={t('agile.reports.flowEfficiencyHint')}
                    />
                    <StatTile
                        label={t('agile.reports.longestStage')}
                        value={longest?.name ?? '—'}
                        hint={longest ? t('agile.reports.shareOfTime', { percent: number(longest.share) }) : undefined}
                    />
                </>
            }
            csv={() => [
                [
                    t('agile.reports.byStatus'),
                    t('agile.reports.itemsPassed'),
                    t('agile.reports.medianMark'),
                    t('agile.reports.p85Mark'),
                    t('agile.reports.average'),
                    t('agile.reports.timeShare'),
                    t('agile.reports.inStageNow'),
                ],
                ...report.stages.map((stage) => [
                    stage.name,
                    stage.items,
                    stage.median_days,
                    stage.p85_days,
                    stage.average_days,
                    stage.share,
                    stage.now,
                ]),
            ]}
        >
            <ReportCard title={t('agile.reports.daysPerStage')}>
                {measured.length ? (
                    <EChart
                        option={option}
                        height={90 + measured.length * 46}
                        testId="stages-chart"
                        label={t('agile.reports.stagesTitle')}
                    />
                ) : (
                    <p role="status" className="py-12 text-center text-sm text-[var(--text-muted)]">
                        {t('agile.reports.nothingCompleted')}
                    </p>
                )}
            </ReportCard>
            {report.stages.length > 0 && (
                <ReportCard title={t('agile.reports.figures')} flush>
                    <ReportTable
                        rows={report.stages}
                        rowKey={(stage) => stage.status_id}
                        columns={[
                            { title: t('agile.reports.byStatus'), cell: (stage) => stage.name },
                            {
                                title: t('agile.reports.itemsPassed'),
                                align: 'right',
                                cell: (stage) => number(stage.items),
                            },
                            {
                                title: t('agile.reports.medianMark'),
                                align: 'right',
                                cell: (stage) => days(stage.items ? stage.median_days : null),
                            },
                            {
                                title: t('agile.reports.p85Mark'),
                                align: 'right',
                                cell: (stage) => days(stage.items ? stage.p85_days : null),
                            },
                            {
                                title: t('agile.reports.average'),
                                align: 'right',
                                cell: (stage) => days(stage.items ? stage.average_days : null),
                            },
                            {
                                title: t('agile.reports.timeShare'),
                                align: 'right',
                                cell: (stage) => (stage.items ? `${number(stage.share)}%` : '—'),
                            },
                            {
                                title: t('agile.reports.inStageNow'),
                                align: 'right',
                                cell: (stage) =>
                                    stage.now ? (
                                        <Link
                                            href={listUrl(project.id, {
                                                ...listFilters(filters),
                                                statusIds: [stage.status_id],
                                            })}
                                            className="font-medium text-[var(--accent-fg)] hover:underline"
                                        >
                                            {number(stage.now)}
                                        </Link>
                                    ) : (
                                        '0'
                                    ),
                            },
                        ]}
                    />
                </ReportCard>
            )}
        </ReportPage>
    );
}
