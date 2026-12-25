import { describe, expect, it } from 'vitest';
import { en } from '@/i18n/en';
import { vi } from '@/i18n/vi';
import { toCsv } from '@/lib/csv';
import { REPORTS } from '../reportCatalog';
import { bucketTrend, groupUrl, percentile, rollingAverage, type TrendPoint } from '../reportData';
import { filterParams, listFilters } from '../WorkFilters';

function days(count: number): TrendPoint[] {
    return Array.from({ length: count }, (_, index) => ({
        date: new Date(Date.UTC(2026, 0, 1 + index)).toISOString().slice(0, 10),
        created: 1,
        resolved: 0,
        cumulative_unresolved: index + 1,
    }));
}

describe('report data', () => {
    it('keeps days for a month and sums longer periods by week without losing any', () => {
        expect(bucketTrend(days(30))).toHaveLength(30);
        const weeks = bucketTrend(days(90));
        expect(weeks).toHaveLength(13);
        expect(weeks.reduce((sum, week) => sum + week.created, 0)).toBe(90);
        expect(weeks.at(-1)).toMatchObject({ created: 7, cumulative_unresolved: 90 });
    });

    it('picks observed values for percentiles', () => {
        expect(percentile([], 50)).toBeNull();
        expect(percentile([10, 1, 2, 3, 4, 5, 6, 7, 8, 9], 85)).toBe(9);
        expect(rollingAverage([2, 4, 6], 2)).toEqual([2, 3, 5]);
    });

    it('links a group to its list, and nowhere when the list cannot filter by it', () => {
        const url = groupUrl(4, 'assignee', null);
        const filters = JSON.parse(new URLSearchParams(url!.split('?')[1]).get('summaryFilters')!);
        expect(filters.assigneeIds).toEqual(['none']);
        expect(groupUrl(4, 'sprint', 3)).toBeNull();
    });

    it('carries the filters in use into the address and the list', () => {
        const nobody = { days: 30, issue_type_id: 2, assignee: 'none' };
        expect(filterParams(nobody)).toEqual({ days: 30, issue_type_id: 2, assignee: 'none' });
        expect(listFilters(nobody)).toEqual({ typeIds: [2], assigneeIds: ['none'] });
        const everyone = { days: 90, issue_type_id: null, assignee: null };
        expect(filterParams(everyone)).toEqual({ days: 90 });
        expect(listFilters(everyone)).toEqual({ typeIds: [], assigneeIds: [] });
    });

    it('gives every report its own title', () => {
        const titles = Object.values(REPORTS).map((report) => report.title);
        expect(new Set(titles).size).toBe(titles.length);
    });

    it('quotes CSV cells and never lets text run as a formula', () => {
        expect(toCsv([['a,b', 'say "hi"', -2, null, '=1+1']])).toBe('"a,b","say ""hi""",-2,,\'=1+1\r\n');
    });

    it('has every report text in both languages', () => {
        expect(Object.keys(vi.agile.reports).sort()).toEqual(Object.keys(en.agile.reports).sort());
    });
});
