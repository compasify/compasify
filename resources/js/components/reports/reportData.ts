import { EMPTY_FILTERS, type BoardFilters } from '@/components/boards/boardView';
import type { Locale } from '@/types/auth';
import type { StatusCategory } from '@/types/issue';

export interface TrendPoint {
    date: string;
    created: number;
    resolved: number;
    cumulative_unresolved: number;
}

export type Dimension = 'status' | 'assignee' | 'type' | 'priority' | 'epic' | 'sprint';
export type Measure = 'count' | 'points';

export interface BreakdownGroup {
    id: number | null;
    name: string | null;
    avatar_url: string | null;
    to_do: number;
    in_progress: number;
    done: number;
    to_do_points: number;
    in_progress_points: number;
    done_points: number;
}

export interface Breakdown {
    dimension: Dimension;
    groups: BreakdownGroup[];
}

export interface AgingItem {
    issue_id: number;
    key: string;
    summary: string;
    status: string;
    status_id: number;
    category: StatusCategory;
    assignee: { id: number; name: string; avatar_url: string | null } | null;
    due_date: string | null;
    overdue: boolean;
    age_days: number;
    days_in_status: number;
}

export const PERIODS = [7, 14, 30, 60, 90, 180];

/** Daily points for short periods, seven-day sums for longer ones so bars stay readable. */
export function bucketTrend(points: TrendPoint[]): TrendPoint[] {
    if (points.length <= 31) return points;
    const buckets: TrendPoint[] = [];
    // Counting from the end keeps the latest bucket a full week.
    for (let end = points.length; end > 0; end -= 7) {
        const week = points.slice(Math.max(0, end - 7), end);
        buckets.unshift({
            date: week[0].date,
            created: week.reduce((sum, point) => sum + point.created, 0),
            resolved: week.reduce((sum, point) => sum + point.resolved, 0),
            cumulative_unresolved: week[week.length - 1].cumulative_unresolved,
        });
    }
    return buckets;
}

export function shortDate(date: string, locale: Locale): string {
    return new Date(`${date.slice(0, 10)}T00:00:00Z`).toLocaleDateString(locale, {
        day: '2-digit',
        month: '2-digit',
        timeZone: 'UTC',
    });
}

export function formatNumber(value: number, locale: Locale): string {
    return value.toLocaleString(locale, { maximumFractionDigits: 1 });
}

/** Nearest-rank percentile, the same method the server uses. */
export function percentile(values: number[], rank: number): number | null {
    if (!values.length) return null;
    const sorted = [...values].sort((a, b) => a - b);
    return sorted[Math.max(1, Math.ceil((sorted.length * rank) / 100)) - 1];
}

export function rollingAverage(values: number[], size = 5): number[] {
    return values.map((_, index) => {
        const window = values.slice(Math.max(0, index - size + 1), index + 1);
        return Math.round((window.reduce((sum, value) => sum + value, 0) / window.length) * 100) / 100;
    });
}

export function groupTotals(group: BreakdownGroup, measure: Measure) {
    const [toDo, inProgress, done] =
        measure === 'points'
            ? [group.to_do_points, group.in_progress_points, group.done_points]
            : [group.to_do, group.in_progress, group.done];
    return { toDo, inProgress, done, total: toDo + inProgress + done };
}

export function listUrl(projectId: number, filters: Partial<BoardFilters>): string {
    return `/projects/${projectId}/issues?summaryFilters=${encodeURIComponent(JSON.stringify({ ...EMPTY_FILTERS, ...filters }))}`;
}

/** The list filter that shows one group, or null when the list cannot filter by it. */
export function groupFilters(dimension: Dimension, id: number | null): Partial<BoardFilters> | null {
    if (dimension === 'assignee') return { assigneeIds: [id ?? 'none'] };
    if (dimension === 'epic') return { epicIds: [id ?? 'none'] };
    if (id === null) return null;
    if (dimension === 'status') return { statusIds: [id] };
    if (dimension === 'type') return { typeIds: [id] };
    if (dimension === 'priority') return { priorityIds: [id] };
    return null;
}

/** Where a group's items are listed, or null when the list has no such filter. */
export function groupUrl(projectId: number, dimension: Dimension, id: number | null): string | null {
    const filters = groupFilters(dimension, id);
    return filters && listUrl(projectId, filters);
}
