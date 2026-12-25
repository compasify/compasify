import type { EChartsOption } from 'echarts';
import { useMemo, useState } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { bar, useChartFrame } from '@/components/charts/chartPalette';
import { EChart } from '@/components/charts/EChart';
import { type AgingItem, formatNumber } from '@/components/reports/reportData';
import { IssueLink, ReportCard, ReportPage, ReportTable, SegmentedControl } from '@/components/reports/ReportPage';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { Project } from '@/types/org';

const BUCKETS = [0, 7, 14, 30, 90];
const PAGE = 50;

function bucketOf(days: number) {
    return BUCKETS.findLastIndex((start) => days >= start);
}

export default function AgingReportPage({
    project,
    report,
}: {
    project: Project;
    report: {
        stuck_after_days: number;
        cycle_p50_days: number | null;
        cycle_p85_days: number | null;
        items: AgingItem[];
    };
}) {
    const { t, locale } = useTranslation();
    const { palette, base, category, value } = useChartFrame();
    const started = useMemo(() => report.items.filter((item) => item.category === 'in_progress'), [report.items]);
    const [scope, setScope] = useState<'started' | 'open'>(started.length ? 'started' : 'open');
    const [bucket, setBucket] = useState<number | null>(null);
    const [shown, setShown] = useState(PAGE);
    const scoped = scope === 'started' ? started : report.items;
    const rows = bucket === null ? scoped : scoped.filter((item) => bucketOf(item.days_in_status) === bucket);
    const stuck = started.filter((item) => item.days_in_status >= report.stuck_after_days).length;
    const days = (amount: number | null) =>
        amount === null ? '—' : t('agile.reports.daysValue', { count: formatNumber(amount, locale) });
    const bucketLabels = useMemo(
        () =>
            BUCKETS.map((start, index) =>
                index === BUCKETS.length - 1
                    ? t('agile.reports.daysFrom', { from: start })
                    : t('agile.reports.daysBetween', { from: start, to: BUCKETS[index + 1] }),
            ),
        [t],
    );

    const option = useMemo<EChartsOption>(() => {
        const count = (state: AgingItem['category']) =>
            BUCKETS.map(
                (_, index) =>
                    scoped.filter((item) => item.category === state && bucketOf(item.days_in_status) === index).length,
            );
        const gap = { borderColor: palette.surface, borderWidth: 1 };
        const series = [
            { state: 'in_progress' as const, name: t('ui.statusInProgress'), color: palette.blue },
            { state: 'to_do' as const, name: t('ui.statusToDo'), color: palette.neutral },
        ].slice(0, scope === 'started' ? 1 : 2);
        return {
            ...base,
            xAxis: { ...category, data: bucketLabels },
            yAxis: value,
            series: series.map((entry) => ({
                ...bar(entry.color),
                name: entry.name,
                stack: 'age',
                cursor: 'pointer',
                itemStyle: { color: entry.color, ...gap },
                data: count(entry.state),
            })),
        };
    }, [base, bucketLabels, category, palette, scope, scoped, t, value]);

    return (
        <ReportPage
            project={project}
            slug="aging"
            titleTestId="aging-title"
            controls={
                <SegmentedControl
                    label={t('agile.reports.agingScope')}
                    value={scope}
                    onChange={(next) => {
                        setScope(next);
                        setBucket(null);
                        setShown(PAGE);
                    }}
                    options={[
                        { value: 'started', label: t('agile.reports.startedOnly') },
                        { value: 'open', label: t('agile.reports.allOpen') },
                    ]}
                />
            }
            empty={report.items.length ? undefined : { title: t('agile.reports.nothingOpen') }}
            stats={
                <>
                    <StatTile
                        label={t('ui.statusInProgress')}
                        value={formatNumber(started.length, locale)}
                        hint={t('agile.reports.ofOpen', { count: report.items.length })}
                    />
                    <StatTile
                        label={t('agile.reports.stuck')}
                        value={formatNumber(stuck, locale)}
                        hint={t('agile.reports.stuckHint', { count: report.stuck_after_days })}
                    />
                    <StatTile
                        label={t('agile.reports.halfFinishIn')}
                        value={days(report.cycle_p50_days)}
                        hint={t('agile.reports.cycleBasis')}
                    />
                    <StatTile
                        label={t('agile.reports.mostFinishIn')}
                        value={days(report.cycle_p85_days)}
                        hint={t('agile.reports.cycleBasis')}
                    />
                </>
            }
            csv={() => [
                [
                    t('ui.colIssue'),
                    t('globalCreate.summaryLabel'),
                    t('ui.colState'),
                    t('agile.reports.byAssignee'),
                    t('agile.reports.daysInStatus'),
                    t('agile.reports.ageSinceCreated'),
                    t('agile.reports.dueDate'),
                ],
                ...rows.map((item) => [
                    item.key,
                    item.summary,
                    item.status,
                    item.assignee?.name ?? '',
                    item.days_in_status,
                    item.age_days,
                    item.due_date,
                ]),
            ]}
        >
            <ReportCard title={t('agile.reports.daysInStatus')}>
                <EChart
                    option={option}
                    height={260}
                    testId="aging-chart"
                    label={t('agile.reports.agingTitle')}
                    onSelect={(index) => {
                        setBucket(bucket === index ? null : index);
                        setShown(PAGE);
                    }}
                />
            </ReportCard>
            <ReportCard
                title={t('agile.reports.itemsCount', { count: rows.length })}
                actions={
                    <SegmentedControl
                        label={t('agile.reports.daysInStatus')}
                        value={String(bucket ?? 'all')}
                        onChange={(next) => {
                            setBucket(next === 'all' ? null : Number(next));
                            setShown(PAGE);
                        }}
                        options={[
                            { value: 'all', label: t('agile.reports.anyAge') },
                            ...bucketLabels.map((label, index) => ({ value: String(index), label })),
                        ]}
                    />
                }
                flush
            >
                <ReportTable
                    rows={rows.slice(0, shown)}
                    rowKey={(item) => item.issue_id}
                    columns={[
                        { title: t('ui.colIssue'), cell: (item) => <IssueLink issueKey={item.key} /> },
                        {
                            title: t('globalCreate.summaryLabel'),
                            cell: (item) => <span className="line-clamp-2 min-w-48">{item.summary}</span>,
                        },
                        { title: t('ui.colState'), cell: (item) => item.status },
                        {
                            title: t('agile.reports.byAssignee'),
                            cell: (item) =>
                                item.assignee?.name ?? (
                                    <span className="text-[var(--text-muted)]">{t('agile.reports.noAssignee')}</span>
                                ),
                        },
                        {
                            title: t('agile.reports.dueDate'),
                            cell: (item) =>
                                item.overdue ? <Badge variant="danger">{item.due_date}</Badge> : (item.due_date ?? '—'),
                        },
                        {
                            title: t('agile.reports.ageSinceCreated'),
                            align: 'right',
                            cell: (item) => days(Math.floor(item.age_days)),
                        },
                        {
                            title: t('agile.reports.daysInStatus'),
                            align: 'right',
                            cell: (item) => (
                                <span className="font-semibold">{days(Math.floor(item.days_in_status))}</span>
                            ),
                        },
                    ]}
                />
                {rows.length > shown && (
                    <div className="border-t border-[var(--border-subtle)] p-2 text-center">
                        <Button variant="ghost" size="sm" onClick={() => setShown(shown + PAGE)}>
                            {t('agile.reports.showMore', { count: Math.min(PAGE, rows.length - shown) })}
                        </Button>
                    </div>
                )}
            </ReportCard>
        </ReportPage>
    );
}
