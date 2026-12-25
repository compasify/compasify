import { usePage } from '@inertiajs/react';
import { useState } from 'react';
import { BreakdownBars, DIMENSION_LABELS, StatusLegend, useGroupLabel } from '@/components/reports/BreakdownBars';
import {
    type Breakdown,
    type Dimension,
    formatNumber,
    groupTotals,
    type Measure,
} from '@/components/reports/reportData';
import { MeasureSelect, ReportCard, ReportPage, ReportTable, SegmentedControl } from '@/components/reports/ReportPage';
import { useTranslation } from '@/i18n';
import type { Project } from '@/types/org';

export default function BreakdownReportPage({
    project,
    report,
}: {
    project: Project;
    report: { total: number; breakdowns: Breakdown[] };
}) {
    const { t, locale } = useTranslation();
    const { url } = usePage();
    const groupLabel = useGroupLabel();
    const [dimension, setDimension] = useState<Dimension>(() => {
        const requested = new URLSearchParams(url.split('?')[1]).get('by');
        return report.breakdowns.find((entry) => entry.dimension === requested)?.dimension ?? 'status';
    });
    const [measure, setMeasure] = useState<Measure>('count');
    const breakdown = report.breakdowns.find((entry) => entry.dimension === dimension) ?? report.breakdowns[0];
    const rows = breakdown.groups.map((group) => ({ group, ...groupTotals(group, measure) }));
    const total = rows.reduce((sum, row) => sum + row.total, 0);
    const share = (value: number) => (total ? Math.round((value / total) * 100) : 0);
    const number = (value: number) => formatNumber(value, locale);

    return (
        <ReportPage
            project={project}
            slug="breakdown"
            titleTestId="breakdown-title"
            image={false}
            controls={<MeasureSelect value={measure} onChange={(value) => setMeasure(value as Measure)} />}
            empty={report.total ? undefined : { title: t('agile.reports.noData') }}
            csv={() => [
                [
                    t(DIMENSION_LABELS[dimension]),
                    t('ui.statusToDo'),
                    t('ui.statusInProgress'),
                    t('ui.statusDone'),
                    t('agile.reports.total'),
                    '%',
                ],
                ...rows.map((row) => [
                    groupLabel(dimension, row.group),
                    row.toDo,
                    row.inProgress,
                    row.done,
                    row.total,
                    share(row.total),
                ]),
            ]}
        >
            <SegmentedControl
                label={t('agile.reports.groupBy')}
                value={dimension}
                onChange={setDimension}
                options={report.breakdowns.map((entry) => ({
                    value: entry.dimension,
                    label: t(DIMENSION_LABELS[entry.dimension]),
                }))}
            />
            <ReportCard title={t(DIMENSION_LABELS[dimension])} actions={<StatusLegend />}>
                <BreakdownBars projectId={project.id} breakdown={breakdown} measure={measure} limit={25} />
            </ReportCard>
            <ReportCard title={t('agile.reports.figures')} flush>
                <ReportTable
                    rows={rows}
                    rowKey={(row) => row.group.id ?? 'none'}
                    columns={[
                        { title: t(DIMENSION_LABELS[dimension]), cell: (row) => groupLabel(dimension, row.group) },
                        { title: t('ui.statusToDo'), align: 'right', cell: (row) => number(row.toDo) },
                        { title: t('ui.statusInProgress'), align: 'right', cell: (row) => number(row.inProgress) },
                        { title: t('ui.statusDone'), align: 'right', cell: (row) => number(row.done) },
                        { title: t('agile.reports.total'), align: 'right', cell: (row) => number(row.total) },
                        { title: '%', align: 'right', cell: (row) => `${share(row.total)}%` },
                    ]}
                />
            </ReportCard>
        </ReportPage>
    );
}
