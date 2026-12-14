import { describe, it, expect } from 'vite-plus/test';
import { EMPTY_FILTERS, type BoardFilters } from '../../../components/boards/boardView';
import {
    boardQueryNeedsRefresh,
    hasUnappliedBoardJql,
    initialSharedFilters,
    sharedFilterJql,
    sharedFilters,
    sharedQuery,
    updateBoardFilterEdits,
} from '../sharedFilters';

describe('shared project filters', () => {
    it('carries multi-select criteria without leaking private search text or board-only conditions', () => {
        const filters = {
            ...EMPTY_FILTERS,
            assigneeIds: [12, 'none' as const],
            statusIds: [3, 7],
            epicIds: ['none' as const],
            labelIds: [9],
            priorityIds: [1],
            typeIds: [2],
            text: 'private query',
            blocked: 'blocked' as const,
        };
        const url = `/projects/1/calendar?${sharedQuery(filters)}`;
        expect(url).not.toContain('private');
        expect(initialSharedFilters(url)).toEqual(sharedFilters(filters));
        expect(initialSharedFilters(url)).not.toHaveProperty('blocked');
    });
    it('explicit clear overrides a saved default, while normal navigation restores it', () => {
        const saved = sharedFilters({ ...EMPTY_FILTERS, statusIds: [7] });
        expect(initialSharedFilters('/projects/1/summary', saved)).toEqual(saved);
        expect(initialSharedFilters('/projects/1/summary?shared=1', saved)).toEqual(sharedFilters(EMPTY_FILTERS));
    });
    it('keeps ID and unassigned matching when saving a named project filter', () => {
        expect(
            sharedFilterJql(1, { ...EMPTY_FILTERS, assigneeIds: [12, 'none'], epicIds: ['none'], labelIds: [9] }),
        ).toBe(
            'project = 1 AND (assignee IN (12) OR assignee IS EMPTY) AND epic IS EMPTY AND labels IN (9) ORDER BY updated DESC',
        );
    });
    it.each([
        { text: 'private' },
        { teamIds: [1] },
        { parentIds: ['none'] },
        { flagged: 'flagged' },
        { blocked: 'blocked' },
        { subtasks: 'has_subtasks' },
        { due: 'overdue' },
    ] satisfies Partial<BoardFilters>[])('refuses to widen a named filter with %o', (conditions) => {
        expect(sharedFilterJql(1, { ...EMPTY_FILTERS, ...conditions })).toBeNull();
    });
    it('refuses to drop additional board conditions', () => {
        expect(sharedFilterJql(1, EMPTY_FILTERS, true)).toBeNull();
    });
});

it('requires applying or clearing JQL before saving a pinned Board', () => {
    expect(hasUnappliedBoardJql('status = Open', '', false)).toBe(true);
    expect(hasUnappliedBoardJql('', 'status = Open', false)).toBe(true);
    expect(hasUnappliedBoardJql('status = Open', 'status = Open', true)).toBe(true);
    expect(hasUnappliedBoardJql(' status = Open ', 'status = Open', false)).toBe(false);
});

it('keeps local Board edits over late saved filters and refreshes only the implicit server query', () => {
    const edits = updateBoardFilterEdits({}, EMPTY_FILTERS, { ...EMPTY_FILTERS, text: 'local' });
    expect(edits).toEqual({ text: 'local' });
    const saved = {
        filters: { ...EMPTY_FILTERS, statusIds: [1], text: 'saved' },
        quickFilterIds: [3],
        jql: 'status = Open',
        search: '',
    };
    expect({ ...saved.filters, ...edits }).toMatchObject({ statusIds: [1], text: 'local' });
    const previous = { quickFilterIds: [], jql: '', search: '' };
    expect(boardQueryNeedsRefresh(new URLSearchParams('pinned=abc'), saved, previous)).toBe(true);
    expect(boardQueryNeedsRefresh(new URLSearchParams('pinned=abc&board_query=1'), saved, previous)).toBe(false);
    expect(boardQueryNeedsRefresh(new URLSearchParams('pinned=abc'), saved, saved)).toBe(false);
});
