import { describe, expect, it } from 'vitest';
import type { TableIssueRowDto } from '@/types/views';
import { keepListedRows, mergeTableRows } from '../tableRows';

const row = (id: number, summary: string) => ({ id, summary }) as TableIssueRowDto;
const nobody = new Set<number>();

describe('refreshing the issue list', () => {
    it('updates rows in place and adds new ones', () => {
        const merged = mergeTableRows([row(1, 'old'), row(2, 'same')], [row(1, 'new'), row(3, 'added')], nobody);
        expect(merged.map((r) => r.summary)).toEqual(['new', 'same', 'added']);
    });

    it('leaves a row alone while its edit is being saved', () => {
        const merged = mergeTableRows([row(1, 'typed by me')], [row(1, 'older')], new Set([1]));
        expect(merged[0].summary).toBe('typed by me');
    });

    it('drops rows that left the list and follows the new order', () => {
        const kept = keepListedRows([row(1, 'a'), row(2, 'b'), row(3, 'c')], new Set([3, 1]));
        expect(kept.map((r) => r.id)).toEqual([3, 1]);
    });
});
