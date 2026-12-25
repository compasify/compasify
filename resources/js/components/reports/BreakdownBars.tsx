import { Link } from '@inertiajs/react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { type TranslationKey, useTranslation } from '@/i18n';
import { getInitials } from '@/lib/utils';
import {
    type Breakdown,
    type BreakdownGroup,
    type Dimension,
    formatNumber,
    groupTotals,
    groupUrl,
    type Measure,
} from './reportData';

export const DIMENSION_LABELS = {
    status: 'agile.reports.byStatus',
    assignee: 'agile.reports.byAssignee',
    type: 'agile.reports.byType',
    priority: 'agile.reports.byPriority',
    epic: 'agile.reports.byEpic',
    sprint: 'agile.reports.bySprint',
} as const satisfies Record<Dimension, TranslationKey>;

const EMPTY_LABELS: Partial<Record<Dimension, TranslationKey>> = {
    assignee: 'agile.reports.noAssignee',
    epic: 'agile.reports.noEpic',
    sprint: 'agile.reports.noSprint',
};

export function useGroupLabel() {
    const { t } = useTranslation();
    return (dimension: Dimension, group: Pick<BreakdownGroup, 'id' | 'name'>) =>
        group.name ?? t(group.id === null ? (EMPTY_LABELS[dimension] ?? 'common.none') : 'agile.reports.hiddenValue');
}

const SEGMENTS = [
    { key: 'done', label: 'ui.statusDone', color: 'var(--chart-done)' },
    { key: 'inProgress', label: 'ui.statusInProgress', color: 'var(--chart-in-progress)' },
    { key: 'toDo', label: 'ui.statusToDo', color: 'var(--chart-to-do)' },
] as const satisfies { key: string; label: TranslationKey; color: string }[];

export function StatusLegend() {
    const { t } = useTranslation();
    return (
        <ul className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-[var(--text-secondary)]">
            {SEGMENTS.map((segment) => (
                <li key={segment.key} className="flex items-center gap-1.5">
                    <span className="size-2.5 rounded-sm" style={{ background: segment.color }} />
                    {t(segment.label)}
                </li>
            ))}
        </ul>
    );
}

/** One bar split by how far the work has come. The width is relative to `max`. */
export function StatusBar({
    counts,
    max,
    className = 'h-3',
}: {
    counts: { toDo: number; inProgress: number; done: number };
    max: number;
    className?: string;
}) {
    const { t, locale } = useTranslation();
    const parts = SEGMENTS.filter((segment) => counts[segment.key] > 0).map((segment) => ({
        ...segment,
        text: `${t(segment.label)}: ${formatNumber(counts[segment.key], locale)}`,
    }));
    return (
        <div role="img" aria-label={parts.map((part) => part.text).join(', ')} className={`flex gap-0.5 ${className}`}>
            {parts.map((part) => (
                <span
                    key={part.key}
                    title={part.text}
                    className="h-full min-w-0.5 rounded-sm"
                    style={{ width: `${(counts[part.key] / Math.max(max, 1)) * 100}%`, background: part.color }}
                />
            ))}
        </div>
    );
}

export function BreakdownBars({
    projectId,
    breakdown,
    measure,
    limit,
}: {
    projectId: number;
    breakdown: Breakdown;
    measure: Measure;
    limit?: number;
}) {
    const { t, locale } = useTranslation();
    const groupLabel = useGroupLabel();
    const rows = breakdown.groups.map((group) => ({ group, totals: groupTotals(group, measure) }));
    const filled = rows.filter(({ totals }) => totals.total > 0);
    const max = Math.max(1, ...filled.map(({ totals }) => totals.total));
    const shown = limit ? filled.slice(0, limit) : filled;

    if (!filled.length) {
        return (
            <p role="status" className="py-8 text-center text-sm text-[var(--text-muted)]">
                {t(measure === 'points' ? 'agile.reports.noPoints' : 'agile.reports.noData')}
            </p>
        );
    }

    return (
        <ul className="space-y-0.5">
            {shown.map(({ group, totals }) => {
                const label = groupLabel(breakdown.dimension, group);
                const href = groupUrl(projectId, breakdown.dimension, group.id);
                const content = (
                    <>
                        <span className="flex min-w-0 items-center gap-2 text-[13px]" title={label}>
                            {breakdown.dimension === 'assignee' && group.id !== null && (
                                <Avatar className="size-5 shrink-0">
                                    {group.avatar_url && <AvatarImage src={group.avatar_url} alt="" />}
                                    <AvatarFallback className="text-[9px]">{getInitials(label)}</AvatarFallback>
                                </Avatar>
                            )}
                            <span className="truncate">{label}</span>
                        </span>
                        <StatusBar counts={totals} max={max} />
                        <span className="text-right text-[13px] font-medium tabular-nums">
                            {formatNumber(totals.total, locale)}
                        </span>
                    </>
                );
                const layout =
                    'grid grid-cols-[minmax(0,9rem)_minmax(0,1fr)_3rem] items-center gap-3 rounded-md px-2 py-1.5';
                return (
                    <li key={group.id ?? 'none'}>
                        {href ? (
                            <Link
                                href={href}
                                className={`${layout} hover:bg-[var(--bg-hover)]/50 focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none`}
                            >
                                {content}
                            </Link>
                        ) : (
                            <div className={layout}>{content}</div>
                        )}
                    </li>
                );
            })}
            {shown.length < filled.length && (
                <li className="px-2 pt-1 text-xs text-[var(--text-muted)]">
                    {t('agile.reports.moreGroups', { count: filled.length - shown.length })}
                </li>
            )}
        </ul>
    );
}
