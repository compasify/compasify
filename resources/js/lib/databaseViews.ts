/** Date arithmetic for the calendar and timeline layouts of a docs database. */

const DAY = 86_400_000;

/** Whole days since 1970-01-01 for a `YYYY-MM-DD` cell, or null when it holds no date. */
export function dayNumber(value: unknown): number | null {
    const match = typeof value === 'string' ? /^(\d{4})-(\d{2})-(\d{2})/.exec(value) : null;
    if (!match) return null;
    const time = Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
    return Number.isNaN(time) ? null : time / DAY;
}

export function dayString(day: number): string {
    return new Date(day * DAY).toISOString().slice(0, 10);
}

/** The weeks shown for a month (0 = January), Monday first, including the neighbouring days. */
export function monthWeeks(year: number, month: number): number[][] {
    const first = Date.UTC(year, month, 1) / DAY;
    const last = Date.UTC(year, month + 1, 0) / DAY;
    const mondayOffset = (new Date(first * DAY).getUTCDay() + 6) % 7;
    const weeks: number[][] = [];
    for (let start = first - mondayOffset; start <= last; start += 7) {
        weeks.push(Array.from({ length: 7 }, (_, i) => start + i));
    }
    return weeks;
}

export interface TimelineSpan<T> {
    item: T;
    start: number;
    end: number;
    /** Position and width as percentages of the whole range. */
    left: number;
    width: number;
}

/** Items with a start date, earliest first, placed on one shared range. */
export function timelineSpans<T>(
    items: T[],
    startOf: (item: T) => unknown,
    endOf: (item: T) => unknown,
): { spans: TimelineSpan<T>[]; from: number; to: number } {
    const dated = items.flatMap((item) => {
        const start = dayNumber(startOf(item));
        if (start === null) return [];
        const end = dayNumber(endOf(item));
        return [{ item, start, end: end !== null && end >= start ? end : start }];
    });
    dated.sort((a, b) => a.start - b.start || a.end - b.end);
    const from = dated.length ? dated[0].start : 0;
    const to = dated.reduce((max, span) => Math.max(max, span.end), from);
    const total = to - from + 1;
    return {
        from,
        to,
        spans: dated.map((span) => ({
            ...span,
            left: ((span.start - from) / total) * 100,
            width: ((span.end - span.start + 1) / total) * 100,
        })),
    };
}

/** An address a gallery card can show as its cover. */
export function coverImage(values: unknown[]): string | null {
    const found = values.find(
        (value): value is string =>
            typeof value === 'string' && /^(https?:\/\/|\/(?!\/))\S+\.(png|jpe?g|gif|webp|avif)(\?\S*)?$/i.test(value),
    );
    return found ?? null;
}
