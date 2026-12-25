import { describe, expect, it } from 'vite-plus/test';
import { clickedDateRange, day, rollupDates } from '../scheduling';

describe('timeline dates', () => {
    it('gives an undated task a range as long as the scale needs', () => {
        expect(clickedDateRange(day('2026-12-26'), 'week')).toEqual({ start: '2026-12-26', end: '2027-01-01' });
        expect(clickedDateRange(day('2026-12-26'), 'day')).toEqual({ start: '2026-12-26', end: '2026-12-28' });
    });

    it('spans undated parents over their descendants only', () => {
        const row = (id: number, depth: number, start: string | null = null, end: string | null = null) => ({
            id,
            depth,
            start,
            end,
        });
        const spans = rollupDates([
            row(1, 0),
            row(2, 1),
            row(3, 2, '2026-12-10', '2026-12-12'),
            row(4, 1, null, '2026-12-20'),
            row(5, 0, '2026-12-01', '2026-12-02'),
            row(6, 1, '2026-11-01', '2026-11-02'),
            row(7, 0),
        ]);
        expect(spans.get(1)).toEqual({ start: '2026-12-10', end: '2026-12-20' });
        expect(spans.get(2)).toEqual({ start: '2026-12-10', end: '2026-12-12' });
        expect([...spans.keys()]).toEqual([1, 2]);
    });
});
