import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { dayFromDueAt, dueAtFromDay, stillAhead, today } from '@/components/approvals/due';

describe('approval due dates', () => {
    beforeEach(() => {
        vi.useFakeTimers();
        vi.setSystemTime(new Date(2026, 4, 10, 9, 0));
    });
    afterEach(() => vi.useRealTimers());

    it('counts the chosen day in full, today included', () => {
        expect(today()).toBe('2026-05-10');
        const due = dueAtFromDay(today());
        expect(dayFromDueAt(due)).toBe('2026-05-10');
        expect(stillAhead(due)).toBe(due);
    });

    it('drops a date that has passed when a request is sent again', () => {
        expect(stillAhead(dueAtFromDay('2026-05-09'))).toBeNull();
        expect(stillAhead(null)).toBeNull();
    });
});
