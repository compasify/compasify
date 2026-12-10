import { useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { Link } from '@inertiajs/react';
import { GripVertical, Settings2, Trash2 } from 'lucide-react';
import { EChart } from '@/components/charts/EChart';
import { IssueTypeIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { DashboardGadgetDto, NavigatorIssueDto } from '@/types/m3';

function textOr(v: unknown, fallback = ''): string {
    if (typeof v === 'string') return v;
    if (typeof v === 'number' || typeof v === 'boolean') return String(v);
    return fallback;
}

interface DashboardGadgetCardProps {
    gadget: DashboardGadgetDto;
    canEdit: boolean;
    onConfigure: (gadget: DashboardGadgetDto) => void;
    onDelete: (gadget: DashboardGadgetDto) => void;
}

function IssueMiniList({ items, emptyText }: { items: NavigatorIssueDto[]; emptyText: string }) {
    if (items.length === 0) {
        return <p className="py-6 text-center text-xs text-[var(--text-muted)]">{emptyText}</p>;
    }
    return (
        <div className="divide-y divide-[var(--border-subtle)]">
            {items.map((issue) => (
                <div key={issue.id} className="flex items-center justify-between gap-2 py-2 text-xs">
                    <div className="flex min-w-0 items-center gap-2">
                        <IssueTypeIcon
                            slug={issue.issue_type?.slug}
                            icon={issue.issue_type?.icon}
                            color={issue.issue_type?.color}
                            size={13}
                        />
                        <Link
                            href={`/browse/${issue.key}`}
                            className="shrink-0 font-mono font-medium text-[var(--accent-fg)] hover:underline"
                        >
                            {issue.key}
                        </Link>
                        <Link
                            href={`/browse/${issue.key}`}
                            className="truncate text-[var(--text-primary)] hover:underline"
                        >
                            {issue.summary}
                        </Link>
                    </div>
                    {issue.status && (
                        <StatusBadge
                            name={issue.status.name}
                            category={issue.status.category}
                            className="shrink-0 text-[10px]"
                        />
                    )}
                </div>
            ))}
        </div>
    );
}

export function DashboardGadgetCard({ gadget, canEdit, onConfigure, onDelete }: DashboardGadgetCardProps) {
    const { t } = useTranslation();
    const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
        id: gadget.id,
        disabled: !canEdit,
    });

    const style = {
        transform: CSS.Transform.toString(transform),
        transition,
        opacity: isDragging ? 0.55 : 1,
    };

    const data = gadget.data ?? {};

    const renderBody = () => {
        switch (gadget.gadget_type) {
            case 'assigned_to_me':
            case 'filter_results': {
                const items = Array.isArray(data.items) ? (data.items as NavigatorIssueDto[]) : [];
                const total = typeof data.total === 'number' ? data.total : items.length;
                return (
                    <div>
                        <IssueMiniList items={items} emptyText={t('m3.navigator.noResults')} />
                        <div className="mt-2 flex items-center justify-between border-t border-[var(--border-subtle)] pt-2 text-[11px] text-[var(--text-muted)]">
                            <span>{t('m3.navigator.totalResults').replace('{count}', String(total))}</span>
                            {typeof data.jql === 'string' && (
                                <Link
                                    href={`/issues?jql=${encodeURIComponent(data.jql)}`}
                                    className="text-[var(--accent-fg)] hover:underline"
                                >
                                    {t('m3.filters.openInNavigator')} →
                                </Link>
                            )}
                        </div>
                    </div>
                );
            }

            case 'pie_chart': {
                const slices = Array.isArray(data.slices) ? (data.slices as { name: string; value: number }[]) : [];
                if (slices.length === 0) {
                    return (
                        <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                            {t('m3.navigator.noResults')}
                        </p>
                    );
                }
                return (
                    <EChart
                        height={240}
                        option={{
                            tooltip: { trigger: 'item' },
                            legend: { bottom: 0, type: 'scroll' },
                            series: [
                                {
                                    type: 'pie',
                                    radius: ['42%', '70%'],
                                    center: ['50%', '44%'],
                                    data: slices,
                                    label: { show: false },
                                },
                            ],
                        }}
                    />
                );
            }

            case 'two_dimensional': {
                const xLabels = Array.isArray(data.x_labels) ? (data.x_labels as string[]) : [];
                const yLabels = Array.isArray(data.y_labels) ? (data.y_labels as string[]) : [];
                const matrix = Array.isArray(data.matrix) ? (data.matrix as number[][]) : [];
                if (xLabels.length === 0 || yLabels.length === 0) {
                    return (
                        <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                            {t('m3.navigator.noResults')}
                        </p>
                    );
                }
                return (
                    <div className="overflow-x-auto">
                        <table className="w-full border-collapse text-xs">
                            <thead>
                                <tr className="border-b border-[var(--border-subtle)] text-left text-[var(--text-muted)]">
                                    <th className="py-1.5 pr-2 font-medium">
                                        {textOr(data.y_field)} \ {textOr(data.x_field)}
                                    </th>
                                    {xLabels.map((xl) => (
                                        <th key={xl} className="px-2 py-1.5 text-center font-medium">
                                            {xl}
                                        </th>
                                    ))}
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-[var(--border-subtle)]">
                                {yLabels.map((yl, yi) => (
                                    <tr key={yl}>
                                        <td className="py-1.5 pr-2 font-medium text-[var(--text-primary)]">{yl}</td>
                                        {xLabels.map((xl, xi) => {
                                            const count = matrix[yi]?.[xi] ?? 0;
                                            return (
                                                <td key={xl} className="px-2 py-1.5 text-center tabular-nums">
                                                    {count > 0 ? (
                                                        <span className="rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 font-semibold text-[var(--accent-fg)]">
                                                            {count}
                                                        </span>
                                                    ) : (
                                                        <span className="text-[var(--text-muted)]">0</span>
                                                    )}
                                                </td>
                                            );
                                        })}
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                );
            }

            case 'created_vs_resolved': {
                const dates = Array.isArray(data.dates) ? (data.dates as string[]) : [];
                const created = Array.isArray(data.created) ? (data.created as number[]) : [];
                const resolved = Array.isArray(data.resolved) ? (data.resolved as number[]) : [];
                return (
                    <EChart
                        height={240}
                        option={{
                            tooltip: { trigger: 'axis' },
                            legend: { bottom: 0, data: ['Created', 'Resolved'] },
                            grid: { top: 16, left: 32, right: 12, bottom: 38 },
                            xAxis: { type: 'category', data: dates },
                            yAxis: { type: 'value', minInterval: 1 },
                            series: [
                                {
                                    name: 'Created',
                                    type: 'line',
                                    data: created,
                                    smooth: true,
                                    itemStyle: { color: '#ef4444' },
                                },
                                {
                                    name: 'Resolved',
                                    type: 'line',
                                    data: resolved,
                                    smooth: true,
                                    itemStyle: { color: '#10b981' },
                                },
                            ],
                        }}
                    />
                );
            }

            case 'sprint_health': {
                const sprint = data.sprint as { name?: string } | null;
                if (!sprint) {
                    return (
                        <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                            {t('m3.navigator.noResults')}
                        </p>
                    );
                }
                const pct = Number(data.completion_percent ?? 0);
                return (
                    <div className="space-y-3">
                        <div className="flex items-center justify-between text-xs">
                            <span className="font-semibold text-[var(--text-primary)]">{sprint.name}</span>
                            <span className="font-mono font-semibold text-emerald-600 dark:text-emerald-400">
                                {pct}%
                            </span>
                        </div>
                        <div className="h-2.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                            <div className="h-full bg-emerald-500 transition-all" style={{ width: `${pct}%` }} />
                        </div>
                        <div className="grid grid-cols-3 gap-2 text-center text-xs">
                            <div className="rounded-lg bg-[var(--bg-subtle)] p-2">
                                <div className="text-[11px] text-[var(--text-muted)]">{t('m5Extra.statusToDo')}</div>
                                <div className="text-base font-semibold">{textOr(data.todo_count, '0')}</div>
                            </div>
                            <div className="rounded-lg bg-[var(--bg-subtle)] p-2">
                                <div className="text-[11px] text-[var(--text-muted)]">
                                    {t('m5Extra.statusInProgress')}
                                </div>
                                <div className="text-base font-semibold">{textOr(data.in_progress_count, '0')}</div>
                            </div>
                            <div className="rounded-lg bg-[var(--bg-subtle)] p-2">
                                <div className="text-[11px] text-[var(--text-muted)]">{t('m5Extra.statusDone')}</div>
                                <div className="text-base font-semibold">{textOr(data.done_count, '0')}</div>
                            </div>
                        </div>
                        <div className="flex justify-between text-[11px] text-[var(--text-muted)]">
                            <span>
                                {t('issues.storyPoints')}: {textOr(data.completed_points, '0')} /{' '}
                                {textOr(data.total_points, '0')}
                            </span>
                            <span>{t('m3.navigator.totalResults', { count: textOr(data.total_issues, '0') })}</span>
                        </div>
                    </div>
                );
            }

            case 'sprint_burndown': {
                const series = Array.isArray(data.series)
                    ? (data.series as { date: string; ideal: number; actual: number | null }[])
                    : [];
                if (series.length === 0) {
                    return (
                        <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                            {t('m3.navigator.noResults')}
                        </p>
                    );
                }
                return (
                    <EChart
                        height={240}
                        option={{
                            tooltip: { trigger: 'axis' },
                            legend: { bottom: 0, data: ['Ideal', 'Actual'] },
                            grid: { top: 16, left: 36, right: 12, bottom: 38 },
                            xAxis: { type: 'category', data: series.map((s) => s.date) },
                            yAxis: { type: 'value' },
                            series: [
                                {
                                    name: 'Ideal',
                                    type: 'line',
                                    data: series.map((s) => s.ideal),
                                    lineStyle: { type: 'dashed' },
                                },
                                {
                                    name: 'Actual',
                                    type: 'line',
                                    data: series.map((s) => s.actual),
                                    smooth: false,
                                },
                            ],
                        }}
                    />
                );
            }

            case 'activity_stream': {
                const acts = Array.isArray(data.activities)
                    ? (data.activities as {
                          id: number;
                          issue_key: string;
                          issue_summary: string;
                          actor_name: string;
                          action: string;
                          field_name: string | null;
                          old_display: string | null;
                          new_display: string | null;
                          created_at: string;
                      }[])
                    : [];
                if (acts.length === 0) {
                    return (
                        <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                            {t('m3.navigator.noResults')}
                        </p>
                    );
                }
                return (
                    <div className="divide-y divide-[var(--border-subtle)]">
                        {acts.map((act) => (
                            <div key={act.id} className="py-2 text-xs">
                                <div className="flex items-center justify-between gap-2">
                                    <span className="font-medium text-[var(--text-primary)]">{act.actor_name}</span>
                                    <span className="text-[11px] text-[var(--text-muted)]">
                                        {String(act.created_at).slice(0, 10)}
                                    </span>
                                </div>
                                <div className="mt-0.5 text-[var(--text-secondary)]">
                                    <span>{act.action}</span>{' '}
                                    <Link
                                        href={`/browse/${act.issue_key}`}
                                        className="font-mono text-[var(--accent-fg)] hover:underline"
                                    >
                                        {act.issue_key}
                                    </Link>
                                    {act.field_name && (
                                        <span className="text-[var(--text-muted)]">
                                            {' '}
                                            ({act.field_name}: {act.old_display ?? '∅'} → {act.new_display ?? '∅'})
                                        </span>
                                    )}
                                </div>
                            </div>
                        ))}
                    </div>
                );
            }
        }
    };

    return (
        <div
            ref={setNodeRef}
            style={style}
            className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xs"
        >
            <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3.5 py-2.5">
                <div className="flex min-w-0 items-center gap-2">
                    {canEdit && (
                        <button
                            type="button"
                            {...attributes}
                            {...listeners}
                            className="cursor-grab text-[var(--text-muted)] hover:text-[var(--text-primary)] active:cursor-grabbing"
                            aria-label={t('m5Extra.dragGadget')}
                            title={t('m5Extra.dragGadget')}
                        >
                            <GripVertical className="h-4 w-4" />
                        </button>
                    )}
                    <h3 className="truncate text-sm font-semibold text-[var(--text-primary)]">{gadget.title}</h3>
                </div>
                {canEdit && (
                    <div className="flex items-center gap-1">
                        <Button
                            size="sm"
                            variant="ghost"
                            onClick={() => onConfigure(gadget)}
                            className="h-7 w-7 p-0"
                            title={t('m3.dashboards.configureGadget')}
                        >
                            <Settings2 className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                            size="sm"
                            variant="ghost"
                            onClick={() => onDelete(gadget)}
                            className="h-7 w-7 p-0 text-rose-500 hover:text-rose-600"
                            title={t('m3.dashboards.removeGadget')}
                        >
                            <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                    </div>
                )}
            </div>
            <div className="p-3.5">{renderBody()}</div>
        </div>
    );
}
