import { Link, router } from '@inertiajs/react';
import type { EChartsOption } from 'echarts';
import { useMemo } from 'react';
import { StatTile } from '@/components/admin/StatTile';
import { bar, type ChartPalette, useChartFrame } from '@/components/charts/chartPalette';
import { EChart } from '@/components/charts/EChart';
import { DIMENSION_LABELS, useGroupLabel } from '@/components/reports/BreakdownBars';
import { type Dimension, formatNumber, groupFilters, listUrl } from '@/components/reports/reportData';
import { IssueLink, OptionSelect, ReportCard, ReportPage, ReportTable } from '@/components/reports/ReportPage';
import {
    type AnalysisFilters,
    filterParams,
    listFilters,
    openReport,
    WorkFilters,
} from '@/components/reports/WorkFilters';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { Project } from '@/types/org';

const MEASURES = {
    count: 'agile.reports.metricCount',
    points: 'agile.reports.metricPoints',
    cycle: 'agile.reports.cycleShort',
    lead: 'agile.reports.leadShort',
    wait: 'agile.reports.waitTime',
    age: 'agile.reports.ageSinceCreated',
} as const satisfies Record<string, TranslationKey>;

const SCOPES = {
    open: 'agile.reports.scopeOpen',
    created: 'agile.reports.scopeCreated',
    completed: 'agile.reports.scopeCompleted',
    all: 'agile.reports.scopeAll',
} as const satisfies Record<string, TranslationKey>;

type ExploreMeasure = keyof typeof MEASURES;
type Scope = keyof typeof SCOPES;

interface Named {
    id: number | null;
    name: string | null;
}

interface ExploreReport {
    filters: AnalysisFilters;
    measure: ExploreMeasure;
    scope: Scope;
    by: Dimension;
    split: Dimension | null;
    items: number;
    value: number | null;
    groups: (Named & { items: number; value: number; p85: number | null; parts: number[] })[];
    hidden_groups: number;
    segments: (Named & { rest: boolean })[];
    points: { key: string; summary: string; group: number; segment: number; days: number }[];
    hidden_points: number;
}

/** Moves dots off the center line, always the same way, so equal times stay visible. */
function spread(order: number) {
    return ((order * 7) % 23) - 11;
}

/** Segment colors in a fixed order. The last one is neutral, so no color appears twice. */
function segmentColor(palette: ChartPalette, index: number, rest: boolean) {
    return rest ? palette.neutral : (palette.series[index] ?? palette.neutral);
}

export default function ExploreReportPage({ project, report }: { project: Project; report: ExploreReport }) {
    const { t, locale } = useTranslation();
    const groupLabel = useGroupLabel();
    const { palette, base, category, value } = useChartFrame({ legend: report.segments.length > 0 });
    const { filters, measure, scope, by, split, groups, segments, points } = report;
    const isTime = measure !== 'count' && measure !== 'points';
    const unit = t(MEASURES[measure]);
    const number = (amount: number) => formatNumber(amount, locale);
    const show = (amount: number | null) =>
        amount === null ? '—' : isTime ? t('agile.reports.daysValue', { count: number(amount) }) : number(amount);

    const labels = groups.map((group) => groupLabel(by, group));
    const segmentLabels = segments.map((segment) =>
        segment.rest || split === null ? t('agile.reports.hiddenValue') : groupLabel(split, segment),
    );

    const update = (change: Partial<Record<'measure' | 'scope' | 'by' | 'split', string>>, next = filters) => {
        const query = { measure, scope, by, split: split ?? 'none', ...change };
        openReport(project.id, 'explore', {
            ...filterParams(next),
            measure: query.measure,
            scope: query.scope,
            by: query.by,
            ...(query.split === 'none' || query.split === query.by ? {} : { split: query.split }),
        });
    };

    /** The list has no date filter, so only current work can be opened from a number. */
    const groupHref = (group: Named) => {
        if (scope !== 'open' && scope !== 'all') return null;
        const extra = groupFilters(by, group.id);
        if (!extra) return null;
        return listUrl(project.id, {
            ...listFilters(filters),
            ...(scope === 'open' ? { statusIds: filters.open_status_ids } : {}),
            ...extra,
        });
    };

    const labelKey = labels.join('\n');
    const segmentKey = segmentLabels.join('\n');
    const option = useMemo<EChartsOption>(() => {
        const names = labelKey.split('\n');
        const series = segments.length
            ? segmentKey.split('\n').map((name, index) => ({
                  name,
                  color: segmentColor(palette, index, segments[index].rest),
              }))
            : [{ name: unit, color: palette.blue }];
        const legend = { ...base.legend, type: 'scroll' as const };
        const axes = {
            xAxis: { ...value, minInterval: isTime ? 0 : 1 },
            yAxis: {
                ...category,
                inverse: true,
                data: names,
                axisLabel: { ...category.axisLabel, width: 150, overflow: 'truncate' as const },
            },
        };
        if (!isTime) {
            return {
                ...base,
                ...axes,
                legend,
                tooltip: { ...base.tooltip, axisPointer: { type: 'shadow' } },
                series: series.map(({ name, color }, index) => ({
                    ...bar(color),
                    name,
                    stack: 'total',
                    itemStyle: { color, borderColor: palette.surface, borderWidth: segments.length ? 1 : 0 },
                    data: groups.map((group) => (segments.length ? group.parts[index] : group.value)),
                })),
            };
        }
        return {
            ...base,
            ...axes,
            legend,
            tooltip: {
                ...base.tooltip,
                trigger: 'item',
                formatter: (params) => {
                    const entry = Array.isArray(params) ? params[0] : params;
                    const text = document.createElement('span');
                    if (entry.seriesId === 'median') {
                        text.textContent = `${names[entry.dataIndex]}: ${formatNumber(groups[entry.dataIndex].value, locale)}`;
                        return `${t('agile.reports.medianMark')}<br/>${text.innerHTML}`;
                    }
                    const point = points.filter((item) => item.segment === entry.seriesIndex)[entry.dataIndex];
                    text.textContent = point.summary.length > 70 ? `${point.summary.slice(0, 70)}…` : point.summary;
                    return `<strong>${point.key}</strong> ${text.innerHTML}<br/>${unit}: ${formatNumber(point.days, locale)}`;
                },
            },
            series: [
                ...series.map(({ name, color }, index) => ({
                    name,
                    type: 'scatter' as const,
                    symbolSize: 9,
                    cursor: 'pointer',
                    itemStyle: { color, opacity: 0.75, borderColor: palette.surface, borderWidth: 1 },
                    data: points
                        .filter((point) => point.segment === index)
                        .map((point, order) => ({
                            value: [point.days, point.group],
                            symbolOffset: [0, spread(order)],
                        })),
                })),
                {
                    id: 'median',
                    name: t('agile.reports.medianMark'),
                    type: 'scatter' as const,
                    symbol: 'rect',
                    symbolSize: [3, 26],
                    z: 5,
                    itemStyle: { color: palette.text },
                    data: groups.map((group, index) => [group.value, index]),
                },
            ],
        };
    }, [base, category, groups, isTime, labelKey, locale, palette, points, segmentKey, segments, t, unit, value]);

    const openItem = (index: number, seriesIndex: number) => {
        if (isTime) {
            const point = points.filter((item) => item.segment === seriesIndex)[index];
            if (point && seriesIndex < Math.max(segments.length, 1)) router.visit(`/browse/${point.key}`);
            return;
        }
        const href = groupHref(groups[index]);
        if (href) router.visit(href);
    };

    const dimensions = (Object.keys(DIMENSION_LABELS) as Dimension[]).map((dimension) => ({
        value: dimension as string,
        label: t(DIMENSION_LABELS[dimension]),
    }));
    const largest = groups.reduce((top, group, index) => (group.value > (groups[top]?.value ?? -1) ? index : top), 0);

    return (
        <ReportPage
            project={project}
            slug="explore"
            titleTestId="explore-title"
            toolbar={
                <div className="flex flex-wrap items-end gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3">
                    <Field label={t('agile.reports.measure')}>
                        <OptionSelect
                            label={t('agile.reports.measure')}
                            value={measure}
                            onChange={(next) => update({ measure: next })}
                            options={Object.entries(MEASURES).map(([key, label]) => ({ value: key, label: t(label) }))}
                            testId="explore-measure"
                        />
                    </Field>
                    {!isTime && (
                        <Field label={t('agile.reports.whichWork')}>
                            <OptionSelect
                                label={t('agile.reports.whichWork')}
                                value={scope}
                                onChange={(next) => update({ scope: next })}
                                options={Object.entries(SCOPES).map(([key, label]) => ({
                                    value: key,
                                    label: t(label),
                                }))}
                                className="w-48"
                                testId="explore-scope"
                            />
                        </Field>
                    )}
                    <Field label={t('agile.reports.groupBy')}>
                        <OptionSelect
                            label={t('agile.reports.groupBy')}
                            value={by}
                            onChange={(next) => update({ by: next })}
                            options={dimensions}
                            testId="explore-by"
                        />
                    </Field>
                    <Field label={t('agile.reports.splitBy')}>
                        <OptionSelect
                            label={t('agile.reports.splitBy')}
                            value={split ?? 'none'}
                            onChange={(next) => update({ split: next })}
                            options={[
                                { value: 'none', label: t('agile.reports.noSplit') },
                                ...dimensions.filter((dimension) => dimension.value !== by),
                            ]}
                            testId="explore-split"
                        />
                    </Field>
                    <Field label={t('agile.reports.filterLabel')}>
                        <WorkFilters
                            filters={filters}
                            issueTypes={filters.issue_types}
                            assignees={filters.assignees}
                            period={scope === 'created' || scope === 'completed'}
                            onChange={(change) => update({}, { ...filters, ...change })}
                        />
                    </Field>
                </div>
            }
            stats={
                <>
                    <StatTile label={t('agile.reports.itemsIncluded')} value={number(report.items)} />
                    <StatTile
                        label={isTime ? t('agile.reports.medianMark') : t('agile.reports.total')}
                        value={show(report.value)}
                        hint={unit}
                    />
                    <StatTile label={t(DIMENSION_LABELS[by])} value={number(groups.length + report.hidden_groups)} />
                    <StatTile
                        label={t(isTime ? 'agile.reports.slowestGroup' : 'agile.reports.largestGroup')}
                        value={labels[largest] ?? '—'}
                        hint={groups[largest] ? show(groups[largest].value) : undefined}
                    />
                </>
            }
            csv={() => [
                [
                    t(DIMENSION_LABELS[by]),
                    t('agile.reports.itemsIncluded'),
                    isTime ? t('agile.reports.medianMark') : unit,
                    ...(isTime ? [t('agile.reports.p85Mark')] : segmentLabels),
                ],
                ...groups.map((group, index) => [
                    labels[index],
                    group.items,
                    group.value,
                    ...(isTime ? [group.p85] : group.parts),
                ]),
            ]}
        >
            <ReportCard title={`${unit} · ${t(DIMENSION_LABELS[by])}`}>
                {groups.length ? (
                    <>
                        <EChart
                            option={option}
                            height={Math.max(220, 80 + groups.length * (isTime ? 44 : 32))}
                            testId="explore-chart"
                            label={t('agile.reports.exploreTitle')}
                            onSelect={openItem}
                        />
                        {(report.hidden_groups > 0 || report.hidden_points > 0) && (
                            <p className="mt-1 text-xs text-[var(--text-muted)]">
                                {[
                                    report.hidden_groups > 0 &&
                                        t('agile.reports.hiddenGroups', { count: report.hidden_groups }),
                                    report.hidden_points > 0 &&
                                        t('agile.reports.hiddenPoints', { count: points.length }),
                                ]
                                    .filter(Boolean)
                                    .join(' ')}
                            </p>
                        )}
                    </>
                ) : (
                    <p role="status" className="py-12 text-center text-sm text-[var(--text-muted)]">
                        {t('agile.reports.nothingMatches')}
                    </p>
                )}
            </ReportCard>
            {groups.length > 0 && (
                <ReportCard title={t('agile.reports.figures')} flush>
                    <ReportTable
                        rows={groups.map((group, index) => ({ ...group, label: labels[index] }))}
                        rowKey={(group) => group.id ?? 'none'}
                        columns={[
                            {
                                title: t(DIMENSION_LABELS[by]),
                                cell: (group) => {
                                    const href = groupHref(group);
                                    return href ? (
                                        <Link href={href} className="text-[var(--accent-fg)] hover:underline">
                                            {group.label}
                                        </Link>
                                    ) : (
                                        group.label
                                    );
                                },
                            },
                            {
                                title: t('agile.reports.itemsIncluded'),
                                align: 'right',
                                cell: (group) => number(group.items),
                            },
                            ...(isTime
                                ? [
                                      {
                                          title: t('agile.reports.medianMark'),
                                          align: 'right' as const,
                                          cell: (group: ExploreReport['groups'][number]) => show(group.value),
                                      },
                                      {
                                          title: t('agile.reports.p85Mark'),
                                          align: 'right' as const,
                                          cell: (group: ExploreReport['groups'][number]) => show(group.p85),
                                      },
                                  ]
                                : [
                                      ...segmentLabels.map((title, index) => ({
                                          title,
                                          align: 'right' as const,
                                          cell: (group: ExploreReport['groups'][number]) => number(group.parts[index]),
                                      })),
                                      {
                                          title: t('agile.reports.total'),
                                          align: 'right' as const,
                                          cell: (group: ExploreReport['groups'][number]) => number(group.value),
                                      },
                                  ]),
                        ]}
                    />
                </ReportCard>
            )}
            {points.length > 0 && (
                <ReportCard title={t('agile.reports.slowestItems')} flush>
                    <ReportTable
                        rows={points.slice(0, 10)}
                        rowKey={(point) => point.key}
                        columns={[
                            { title: t('ui.colIssue'), cell: (point) => <IssueLink issueKey={point.key} /> },
                            { title: t('globalCreate.summaryLabel'), cell: (point) => point.summary },
                            {
                                title: t(DIMENSION_LABELS[by]),
                                cell: (point) => labels[point.group],
                            },
                            { title: unit, align: 'right', cell: (point) => show(point.days) },
                        ]}
                    />
                </ReportCard>
            )}
        </ReportPage>
    );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
    return (
        <div className="space-y-1">
            <p className="text-xs font-medium text-[var(--text-muted)]">{label}</p>
            <div className="flex flex-wrap gap-2">{children}</div>
        </div>
    );
}
