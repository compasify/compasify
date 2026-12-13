import { EMPTY_FILTERS, hasAnyFilter, type BoardFilters } from '@/components/boards/boardView';
import { filtersToQueryParams, queryParamsToFilters } from './calendarUtils';

// Only criteria with identical semantics on all six screens travel between tabs.
export function sharedFilters({ assigneeIds, statusIds, typeIds, priorityIds, epicIds, labelIds }: BoardFilters) {
    return { assigneeIds, statusIds, typeIds, priorityIds, epicIds, labelIds };
}
export type SharedFilters = ReturnType<typeof sharedFilters>;

export interface BoardFilterSnapshot {
    filters: BoardFilters;
    quickFilterIds: number[];
    jql: string;
    search: string;
}

export function hasUnappliedBoardJql(draft: string, applied: string, invalid: boolean) {
    return draft.trim() !== applied.trim() || invalid;
}

export function updateBoardFilterEdits(edits: Partial<BoardFilters>, visible: BoardFilters, next: BoardFilters) {
    return {
        ...edits,
        ...Object.fromEntries(
            Object.entries(next).filter(([key, value]) => value !== visible[key as keyof BoardFilters]),
        ),
    };
}

export function boardQueryNeedsRefresh(
    params: URLSearchParams,
    saved: BoardFilterSnapshot,
    applied: Omit<BoardFilterSnapshot, 'filters'>,
) {
    if (['board_query', 'qf', 'q', 'jql'].some((key) => params.has(key))) return false;
    return (
        saved.jql.trim() !== applied.jql.trim() ||
        saved.search !== applied.search ||
        saved.quickFilterIds.length !== applied.quickFilterIds.length ||
        saved.quickFilterIds.some((id) => !applied.quickFilterIds.includes(id))
    );
}

export function sharedQuery(filters: BoardFilters) {
    return new URLSearchParams({
        shared: '1',
        ...filtersToQueryParams({ ...EMPTY_FILTERS, ...sharedFilters(filters) }),
    }).toString();
}

export function sharedFilterJql(projectId: number, filters: BoardFilters, hasAdditionalConditions = false) {
    const localOnly = { ...filters, ...sharedFilters(EMPTY_FILTERS) };
    if (hasAdditionalConditions || hasAnyFilter(localOnly)) return null;
    const fields = {
        assignee: filters.assigneeIds,
        epic: filters.epicIds,
        status: filters.statusIds,
        issueType: filters.typeIds,
        priority: filters.priorityIds,
        labels: filters.labelIds,
    };
    const clauses = [`project = ${projectId}`];
    for (const [field, values] of Object.entries(fields)) {
        const ids = values.filter((id): id is number => typeof id === 'number' && Number.isSafeInteger(id) && id > 0);
        const missing = values.filter((id) => id === 'none');
        if (ids.length + missing.length !== values.length) return null;
        const conditions = [];
        if (ids.length) conditions.push(`${field} IN (${ids.join(', ')})`);
        if (missing.length) conditions.push(`${field} IS EMPTY`);
        if (conditions.length) clauses.push(conditions.length === 1 ? conditions[0] : `(${conditions.join(' OR ')})`);
    }
    return `${clauses.join(' AND ')} ORDER BY updated DESC`;
}

export function initialSharedFilters(url: string, saved?: SharedFilters) {
    const search = url.split('?')[1]?.split('#')[0] ?? '';
    if (new URLSearchParams(search).get('shared') !== '1') return saved;
    return sharedFilters({ ...EMPTY_FILTERS, ...queryParamsToFilters(search) });
}
