import { useCallback, useEffect, useState } from 'react';
import type { BoardCardLayout, BoardIssueDto, SwimlaneBy } from '@/types/board';

export type BoardGroupBy = SwimlaneBy | 'issue_type';

export type CardField = keyof BoardCardLayout;

export const CARD_FIELDS: CardField[] = [
    'show_key',
    'show_epic',
    'show_labels',
    'show_due_date',
    'show_priority',
    'show_story_points',
    'show_assignee',
];

export interface BoardFilters {
    text: string;
    assigneeIds: (number | 'none')[];
    typeIds: number[];
    priorityIds: number[];
    labelIds: number[];
    epicIds: (number | 'none')[];
}

export const EMPTY_FILTERS: BoardFilters = {
    text: '',
    assigneeIds: [],
    typeIds: [],
    priorityIds: [],
    labelIds: [],
    epicIds: [],
};

export function countActiveFilters(f: BoardFilters): number {
    return f.assigneeIds.length + f.typeIds.length + f.priorityIds.length + f.labelIds.length + f.epicIds.length;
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
    return true;
}

export function toggleValue<T>(list: T[], value: T): T[] {
    return list.includes(value) ? list.filter((v) => v !== value) : [...list, value];
}

interface StoredView {
    groupBy?: BoardGroupBy;
    cardLayout?: BoardCardLayout;
    // Keyed by column name: saving board settings recreates columns with new ids.
    collapsedColumns?: string[];
}

function readStored(key: string): StoredView {
    if (typeof window === 'undefined') return {};
    try {
        return JSON.parse(window.localStorage.getItem(key) ?? '{}') as StoredView;
    } catch {
        return {};
    }
}

export function useBoardViewPrefs(boardId: number, boardGroupBy: SwimlaneBy, boardLayout: BoardCardLayout) {
    const storageKey = `compasify:board-view:${boardId}`;
    const [stored, setStored] = useState<StoredView>(() => readStored(storageKey));

    useEffect(() => {
        if (typeof window === 'undefined') return;
        window.localStorage.setItem(storageKey, JSON.stringify(stored));
    }, [storageKey, stored]);

    const groupBy: BoardGroupBy =
        stored.groupBy === 'query' && boardGroupBy !== 'query' ? boardGroupBy : (stored.groupBy ?? boardGroupBy);
    const cardLayout: BoardCardLayout = { ...boardLayout, ...stored.cardLayout };
    const collapsedColumns = stored.collapsedColumns ?? [];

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

    const reset = useCallback(() => setStored({}), []);

    return { groupBy, setGroupBy, cardLayout, setCardField, collapsedColumns, toggleColumn, reset };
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
