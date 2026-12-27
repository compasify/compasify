import { describe, expect, it } from 'vite-plus/test';
import type { AvailableTransitionDto, BoardIssueDto } from '@/types/board';
import {
    boardCreateVersions,
    boardVersionSelection,
    canQuickCreateInBucket,
    issuesWithRankPreview,
    previewBoardRank,
    quickFilterCqlMode,
    readWipLimits,
    resolveBoardTransition,
    toggleColumnStatus,
    typesForCreationLane,
} from '../boardView';

describe('board settings and rank moves', () => {
    it('replaces only a preset-owned CQL automatically when quick filter rules change', () => {
        const draft = {
            originalSpec: { preset: 'only_my_issues' },
            preset: 'recently_updated',
            priority: '',
            text: '',
            cql: 'assignee = currentUser()',
        };
        expect(quickFilterCqlMode(draft)).toBe('clear-default');
        expect(quickFilterCqlMode({ ...draft, preset: 'only_my_issues' })).toBe('unchanged');
        expect(quickFilterCqlMode({ ...draft, cql: 'assignee = currentUser() AND priority = High' })).toBe(
            'confirm-custom',
        );
        expect(quickFilterCqlMode({ ...draft, preset: 'custom', originalSpec: { text: 'old' }, text: 'new' })).toBe(
            'confirm-custom',
        );
    });

    it('requires sprint management only when a sprint is assigned, and always requires issue creation permission', () => {
        expect(canQuickCreateInBucket({ canCreate: true, canManageSprints: false }, null)).toBe(true);
        expect(canQuickCreateInBucket({ canCreate: true, canManageSprints: false }, 10)).toBe(false);
        expect(canQuickCreateInBucket({ canCreate: true, canManageSprints: true }, 10)).toBe(true);
        expect(canQuickCreateInBucket({ canCreate: false, canManageSprints: true }, 10)).toBe(false);
        expect(canQuickCreateInBucket({ canCreate: false, canManageSprints: true }, null)).toBe(false);
    });

    it('limits creation to the issue type of a lane and suppresses creation in historical lanes', () => {
        const types = [{ id: 1 }, { id: 2 }];
        expect(typesForCreationLane(types)).toEqual(types);
        expect(typesForCreationLane(types, 2)).toEqual([{ id: 2 }]);
        expect(typesForCreationLane(types, 3)).toEqual([]);
    });
    it('moves a status to one column and accepts only valid optional WIP limits', () => {
        const columns = [{ status_ids: [1, 2] }, { status_ids: [3] }];
        expect(toggleColumnStatus(columns, 1, 2)).toEqual([{ status_ids: [1] }, { status_ids: [3, 2] }]);
        expect(toggleColumnStatus(columns, 0, 2)).toEqual([{ status_ids: [1] }, { status_ids: [3] }]);
        expect(readWipLimits('', '0')).toEqual({ min_wip: null, max_wip: 0 });
        expect(readWipLimits('', '')).toEqual({ min_wip: null, max_wip: null });
        for (const [min, max] of [
            ['2', '1'],
            ['-1', ''],
            ['', '1.5'],
            ['', 'NaN'],
            ['', '2147483648'],
        ]) {
            expect(readWipLimits(min, max)).toBeNull();
        }
    });

    it('prefers the lowest-ID matching specific transition even when a global transition is allowed', () => {
        const transition = (id: number, from_status_id: number | null, allowed = true) =>
            ({ id, from_status_id, to_status_id: 9, allowed }) as AvailableTransitionDto;
        const global = transition(1, null);
        const specific = transition(3, 4, false);
        const available_transitions = [global, transition(5, 4), transition(2, 6), specific];

        expect(resolveBoardTransition({ status_id: 4, available_transitions }, 9)).toBe(specific);
        expect(resolveBoardTransition({ status_id: 7, available_transitions }, 9)).toBe(global);
        expect(resolveBoardTransition({ status_id: 7, available_transitions }, 8)).toBeUndefined();
    });

    it('removes only the rank preview after a failed move and keeps newer board data', () => {
        const issue = (id: number, status_id: number) => ({ id, status_id }) as BoardIssueDto;
        const first = issue(1, 10);
        const second = issue(2, 20);
        const base = [first, second];
        const preview = previewBoardRank(base, issue(1, 20), null);
        expect(issuesWithRankPreview(base, preview)).toEqual([second, issue(1, 20)]);
        expect(issuesWithRankPreview(base, null)).toBe(base);

        const refreshed = [first, issue(2, 30)];
        expect(issuesWithRankPreview(refreshed, preview)).toBe(refreshed);
        expect(issuesWithRankPreview(refreshed, null)).toBe(refreshed);
    });

    it('isolates pinned version preferences and keeps the active version in quick-create drafts', () => {
        const versions = [{ id: 7 }, { id: 8 }];
        expect(boardVersionSelection(undefined, 7, false, versions)).toBe(7);
        expect(boardVersionSelection(undefined, 7, true, versions)).toBe('all');
        expect(boardVersionSelection(8, 7, true, versions)).toBe(8);
        expect(boardVersionSelection('all', 7, false, versions)).toBe('all');
        expect(boardVersionSelection(9, 7, false, versions)).toBe('all');
        expect(boardCreateVersions(7)).toEqual([7]);
        expect(boardCreateVersions(7, [7, 8])).toEqual([7, 8]);
        expect(boardCreateVersions('all', [8])).toEqual([8]);
    });
});
