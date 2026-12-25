import { Filter, PauseCircle, X } from 'lucide-react';
import { useMemo } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { BoardIssueDto } from '@/types/board';

export interface SliceFilterState {
    assigneeId: number | 'unassigned' | null;
    priorityId: number | null;
    labelName: string | null;
    onHoldOnly: boolean;
}

export const EMPTY_SLICE_FILTER: SliceFilterState = {
    assigneeId: null,
    priorityId: null,
    labelName: null,
    onHoldOnly: false,
};

export function hasActiveSlice(slice: SliceFilterState): boolean {
    return slice.assigneeId !== null || slice.priorityId !== null || slice.labelName !== null || slice.onHoldOnly;
}

export function applySliceFilter(issues: BoardIssueDto[], slice: SliceFilterState): BoardIssueDto[] {
    if (!hasActiveSlice(slice)) return issues;
    return issues.filter((issue) => {
        if (slice.onHoldOnly && !issue.is_on_hold) return false;
        if (slice.assigneeId === 'unassigned' && issue.assignee_id !== null) return false;
        if (typeof slice.assigneeId === 'number' && issue.assignee_id !== slice.assigneeId) return false;
        if (slice.priorityId !== null && issue.priority_id !== slice.priorityId) return false;
        if (slice.labelName !== null && !issue.labels.some((l) => l.name === slice.labelName)) return false;
        return true;
    });
}

export function SliceByPanel({
    issues,
    value,
    onChange,
    onClose,
}: {
    issues: BoardIssueDto[];
    value: SliceFilterState;
    onChange: (next: SliceFilterState) => void;
    onClose: () => void;
}) {
    const { t } = useTranslation();

    const facets = useMemo(() => {
        const assignees = new Map<number | 'unassigned', { label: string; count: number }>();
        const priorities = new Map<number, { label: string; color: string; count: number }>();
        const labels = new Map<string, number>();
        let onHoldCount = 0;

        for (const issue of issues) {
            if (issue.is_on_hold) onHoldCount += 1;
            const aKey = issue.assignee ? issue.assignee.id : 'unassigned';
            const aEntry = assignees.get(aKey) ?? {
                label: issue.assignee?.name ?? t('agile.board.unassigned'),
                count: 0,
            };
            aEntry.count += 1;
            assignees.set(aKey, aEntry);

            const pEntry = priorities.get(issue.priority.id) ?? {
                label: issue.priority.name,
                color: issue.priority.color,
                count: 0,
            };
            pEntry.count += 1;
            priorities.set(issue.priority.id, pEntry);

            for (const lbl of issue.labels) {
                labels.set(lbl.name, (labels.get(lbl.name) ?? 0) + 1);
            }
        }

        return {
            assignees: Array.from(assignees.entries()).sort((a, b) => b[1].count - a[1].count),
            priorities: Array.from(priorities.entries()).sort((a, b) => b[1].count - a[1].count),
            labels: Array.from(labels.entries()).sort((a, b) => b[1] - a[1]),
            onHoldCount,
        };
    }, [issues, t]);

    return (
        <aside
            data-testid="slice-by-panel"
            className="w-60 shrink-0 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 space-y-4 self-start max-h-full overflow-y-auto"
        >
            <div className="flex items-center justify-between">
                <div className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                    <Filter className="h-3.5 w-3.5 text-[var(--accent-primary)]" />
                    <span>{t('powerUx.sliceBy')}</span>
                </div>
                <div className="flex items-center gap-1">
                    {hasActiveSlice(value) && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-6 px-1.5 text-[11px]"
                            onClick={() => onChange(EMPTY_SLICE_FILTER)}
                        >
                            {t('agile.board.clearFilters')}
                        </Button>
                    )}
                    <button
                        type="button"
                        onClick={onClose}
                        className="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer"
                        aria-label={t('common.close')}
                    >
                        <X className="h-3.5 w-3.5" />
                    </button>
                </div>
            </div>

            {facets.onHoldCount > 0 && (
                <button
                    type="button"
                    onClick={() => onChange({ ...value, onHoldOnly: !value.onHoldOnly })}
                    className={`flex w-full items-center justify-between rounded px-2 py-1.5 text-xs cursor-pointer ${
                        value.onHoldOnly
                            ? 'bg-amber-500/15 text-amber-700 dark:text-amber-300 font-medium'
                            : 'hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]'
                    }`}
                >
                    <span className="inline-flex items-center gap-1.5">
                        <PauseCircle className="h-3.5 w-3.5" />
                        {t('powerUx.onHold')}
                    </span>
                    <Badge variant="outline" className="text-[10px] h-4 px-1.5">
                        {facets.onHoldCount}
                    </Badge>
                </button>
            )}

            <div className="space-y-1">
                <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    {t('issues.assignee')}
                </p>
                {facets.assignees.map(([id, item]) => {
                    const active = value.assigneeId === id;
                    return (
                        <button
                            key={String(id)}
                            type="button"
                            onClick={() => onChange({ ...value, assigneeId: active ? null : id })}
                            className={`flex w-full items-center justify-between rounded px-2 py-1 text-xs cursor-pointer ${
                                active
                                    ? 'bg-[var(--accent-primary)]/15 text-[var(--accent-primary)] font-medium'
                                    : 'hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]'
                            }`}
                        >
                            <span className="truncate">{item.label}</span>
                            <span className="text-[11px] text-[var(--text-muted)]">{item.count}</span>
                        </button>
                    );
                })}
            </div>

            <div className="space-y-1">
                <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    {t('issues.priority')}
                </p>
                {facets.priorities.map(([id, item]) => {
                    const active = value.priorityId === id;
                    return (
                        <button
                            key={id}
                            type="button"
                            onClick={() => onChange({ ...value, priorityId: active ? null : id })}
                            className={`flex w-full items-center justify-between rounded px-2 py-1 text-xs cursor-pointer ${
                                active
                                    ? 'bg-[var(--accent-primary)]/15 text-[var(--accent-primary)] font-medium'
                                    : 'hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]'
                            }`}
                        >
                            <span className="inline-flex items-center gap-1.5 truncate">
                                <span
                                    className="h-2 w-2 rounded-full shrink-0"
                                    style={{ backgroundColor: item.color }}
                                />
                                {item.label}
                            </span>
                            <span className="text-[11px] text-[var(--text-muted)]">{item.count}</span>
                        </button>
                    );
                })}
            </div>

            {facets.labels.length > 0 && (
                <div className="space-y-1">
                    <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                        {t('issues.labels')}
                    </p>
                    {facets.labels.slice(0, 12).map(([name, count]) => {
                        const active = value.labelName === name;
                        return (
                            <button
                                key={name}
                                type="button"
                                onClick={() => onChange({ ...value, labelName: active ? null : name })}
                                className={`flex w-full items-center justify-between rounded px-2 py-1 text-xs cursor-pointer ${
                                    active
                                        ? 'bg-[var(--accent-primary)]/15 text-[var(--accent-primary)] font-medium'
                                        : 'hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]'
                                }`}
                            >
                                <span className="truncate">{name}</span>
                                <span className="text-[11px] text-[var(--text-muted)]">{count}</span>
                            </button>
                        );
                    })}
                </div>
            )}
        </aside>
    );
}
