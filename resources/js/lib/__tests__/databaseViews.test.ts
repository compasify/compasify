import { describe, expect, it } from 'vite-plus/test';
import { coverImage, dayNumber, dayString, monthWeeks, timelineSpans } from '../databaseViews';

describe('database date views', () => {
    it('lays a month out in Monday-first weeks', () => {
        const weeks = monthWeeks(2026, 11);

        expect(weeks.every((week) => week.length === 7)).toBe(true);
        expect(dayString(weeks[0][0])).toBe('2026-11-30');
        expect(dayString(weeks[weeks.length - 1][6])).toBe('2027-01-03');
    });

    it('places dated items on a shared range and skips the rest', () => {
        const rows = [
            { id: 1, start: '2026-12-03', end: '2026-12-04' },
            { id: 2, start: '', end: '' },
            { id: 3, start: '2026-12-01', end: '2026-11-01' },
        ];
        const { spans, from, to } = timelineSpans(
            rows,
            (r) => r.start,
            (r) => r.end,
        );

        expect(spans.map((s) => s.item.id)).toEqual([3, 1]);
        expect([dayString(from), dayString(to)]).toEqual(['2026-12-01', '2026-12-04']);
        expect([spans[1].left, spans[1].width]).toEqual([50, 50]);
        expect(dayNumber('soon')).toBeNull();
    });

    it('uses only safe image addresses as covers', () => {
        expect(coverImage(['notes', '/docs/assets/a.png'])).toBe('/docs/assets/a.png');
        expect(coverImage(['javascript:alert(1).png', '//evil.test/a.png', 'a.png'])).toBeNull();
    });
});
