import { useCallback, useEffect, useState } from 'react';
import type { BoardIssueDto, BoardSwimlaneBy, ExtendedBoardCardLayout } from '@/types/board';

export type BoardGroupBy = BoardSwimlaneBy;

export type CardField = keyof ExtendedBoardCardLayout;

export const CARD_FIELDS: CardField[] = [
    'show_key',
    'show_epic',
    'show_labels',
    'show_due_date',
    'show_priority',
    'show_story_points',
    'show_assignee',
    'show_flagged',
    'show_development',
];

export type ColumnWidthMode = 'fixed' | 'flexible';
export type BoardScrollMode = 'board' | 'column';
export type FlaggedFilter = 'any' | 'flagged' | 'unflagged';
export type BlockedFilter = 'any' | 'blocked' | 'unblocked';
export type SubtasksFilter = 'any' | 'has_subtasks' | 'is_subtask';
export type DueFilter = 'any' | 'overdue' | 'due_soon' | 'no_due_date';

export interface BoardFilters {
    text: string;
    assigneeIds: (number | 'none')[];
    typeIds: number[];
    priorityIds: number[];
    labelIds: number[];
    epicIds: (number | 'none')[];
    statusIds: number[];
    teamIds: (number | 'none')[];
    flagged: FlaggedFilter;
    blocked: BlockedFilter;
    subtasks: SubtasksFilter;
    due: DueFilter;
}

export const EMPTY_FILTERS: BoardFilters = {
    text: '',
    assigneeIds: [],
    typeIds: [],
    priorityIds: [],
    labelIds: [],
    epicIds: [],
    statusIds: [],
    teamIds: [],
    flagged: 'any',
    blocked: 'any',
    subtasks: 'any',
    due: 'any',
};

export function countActiveFilters(f: BoardFilters): number {
    return (
        f.assigneeIds.length +
        f.typeIds.length +
        f.priorityIds.length +
        f.labelIds.length +
        f.epicIds.length +
        f.statusIds.length +
        f.teamIds.length +
        (f.flagged !== 'any' ? 1 : 0) +
        (f.blocked !== 'any' ? 1 : 0) +
        (f.subtasks !== 'any' ? 1 : 0) +
        (f.due !== 'any' ? 1 : 0)
    );
}

export function hasAnyFilter(f: BoardFilters): boolean {
    return f.text.trim() !== '' || countActiveFilters(f) > 0;
}

export function matchesFilters(issue: BoardIssueDto, f: BoardFilters): boolean {
    const text = f.text.trim().toLowerCase();
    if (text && !issue.key.toLowerCase().includes(text) && !issue.summary.toLowerCase().includes(text)) {
        return false;
    }
    if (f.assigneeIds.length > 0 && !f.assigneeIds.includes(issue.assignee_id ?? 'none')) return false;
    if (f.typeIds.length > 0 && !f.typeIds.includes(issue.issue_type_id)) return false;
    if (f.priorityIds.length > 0 && !f.priorityIds.includes(issue.priority_id)) return false;
    if (f.labelIds.length > 0 && !issue.labels.some((l) => f.labelIds.includes(l.id))) return false;
    if (f.epicIds.length > 0 && !f.epicIds.includes(issue.epic_id ?? 'none')) return false;
    if (f.statusIds.length > 0 && !f.statusIds.includes(issue.status_id)) return false;
    if (f.teamIds.length > 0 && !f.teamIds.includes(issue.team_id ?? 'none')) return false;
    if (f.flagged === 'flagged' && !issue.is_flagged) return false;
    if (f.flagged === 'unflagged' && issue.is_flagged) return false;
    if (f.blocked === 'blocked' && !issue.is_blocked) return false;
    if (f.blocked === 'unblocked' && issue.is_blocked) return false;
    if (f.subtasks === 'has_subtasks' && issue.subtask_count <= 0) return false;
    if (f.subtasks === 'is_subtask' && issue.parent_id === null) return false;
    if (f.due !== 'any') {
        const isDone = issue.status.category === 'done';
        if (f.due === 'no_due_date') {
            if (issue.due_date !== null) return false;
        } else if (f.due === 'overdue') {
            if (isDone || !issue.due_date || daysUntil(issue.due_date) >= 0) return false;
        } else if (f.due === 'due_soon') {
            if (isDone || !issue.due_date) return false;
            const days = daysUntil(issue.due_date);
            if (days < 0 || days > 7) return false;
        }
    }
    return true;
}

export function toggleValue<T>(list: T[], value: T): T[] {
    return list.includes(value) ? list.filter((v) => v !== value) : [...list, value];
}

interface StoredView {
    groupBy?: BoardGroupBy;
    cardLayout?: ExtendedBoardCardLayout;
    // Keyed by column name: saving board settings recreates columns with new ids.
    collapsedColumns?: string[];
    hideDoneDays?: number | null;
    columnMode?: ColumnWidthMode;
    scrollMode?: BoardScrollMode;
}

function readStored(key: string): StoredView {
    if (typeof window === 'undefined') return {};
    try {
        return JSON.parse(window.localStorage.getItem(key) ?? '{}') as StoredView;
    } catch {
        return {};
    }
}

export function useBoardViewPrefs(
    boardId: number,
    boardGroupBy: BoardSwimlaneBy,
    boardLayout: ExtendedBoardCardLayout,
) {
    const storageKey = `compasify:board-view:${boardId}`;
    const [stored, setStored] = useState<StoredView>(() => readStored(storageKey));

    useEffect(() => {
        if (typeof window === 'undefined') return;
        window.localStorage.setItem(storageKey, JSON.stringify(stored));
    }, [storageKey, stored]);

    const groupBy: BoardGroupBy =
        stored.groupBy === 'query' && boardGroupBy !== 'query' ? boardGroupBy : (stored.groupBy ?? boardGroupBy);
    const cardLayout: ExtendedBoardCardLayout = { ...boardLayout, ...stored.cardLayout };
    const collapsedColumns = stored.collapsedColumns ?? [];
    const hideDoneDays: number | null = stored.hideDoneDays ?? null;
    const columnMode: ColumnWidthMode = stored.columnMode ?? 'fixed';
    const scrollMode: BoardScrollMode = stored.scrollMode ?? 'board';

    const setGroupBy = useCallback((next: BoardGroupBy) => setStored((s) => ({ ...s, groupBy: next })), []);

    const setCardField = useCallback(
        (field: CardField, visible: boolean) =>
            setStored((s) => ({ ...s, cardLayout: { ...s.cardLayout, [field]: visible } })),
        [],
    );

    const toggleColumn = useCallback(
        (columnName: string) =>
            setStored((s) => ({ ...s, collapsedColumns: toggleValue(s.collapsedColumns ?? [], columnName) })),
        [],
    );

    const setHideDoneDays = useCallback((days: number | null) => setStored((s) => ({ ...s, hideDoneDays: days })), []);

    const setColumnMode = useCallback((mode: ColumnWidthMode) => setStored((s) => ({ ...s, columnMode: mode })), []);

    const setScrollMode = useCallback((mode: BoardScrollMode) => setStored((s) => ({ ...s, scrollMode: mode })), []);

    const reset = useCallback(() => setStored({}), []);

    return {
        groupBy,
        setGroupBy,
        cardLayout,
        setCardField,
        collapsedColumns,
        toggleColumn,
        hideDoneDays,
        setHideDoneDays,
        columnMode,
        setColumnMode,
        scrollMode,
        setScrollMode,
        reset,
    };
}

export function parseIsoDate(value: string): Date {
    const [y, m, d] = value.slice(0, 10).split('-').map(Number);
    return new Date(y, (m ?? 1) - 1, d ?? 1);
}

export function formatShortDate(value: string, locale: string): string {
    return new Intl.DateTimeFormat(locale === 'vi' ? 'vi-VN' : 'en-US', {
        month: 'short',
        day: 'numeric',
        year: 'numeric',
    }).format(parseIsoDate(value));
}

const DAY_MS = 24 * 60 * 60 * 1000;

export function daysUntil(value: string): number {
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    return Math.round((parseIsoDate(value).getTime() - today.getTime()) / DAY_MS);
}

export function daysSince(timestamp: string): number {
    return Math.floor((Date.now() - new Date(timestamp).getTime()) / DAY_MS);
}

export type DueState = 'overdue' | 'soon' | 'normal';

export function dueState(dueDate: string | null, isDone: boolean): DueState | null {
    if (!dueDate) return null;
    if (isDone) return 'normal';
    const days = daysUntil(dueDate);
    if (days < 0) return 'overdue';
    if (days <= 2) return 'soon';
    return 'normal';
}

export function initials(name: string): string {
    const parts = name.trim().split(/\s+/);
    const letters = parts.length > 1 ? parts[0][0] + parts[parts.length - 1][0] : name.slice(0, 2);
    return letters.toUpperCase();
}
