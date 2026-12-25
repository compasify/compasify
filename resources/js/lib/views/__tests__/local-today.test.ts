import { expect, it, vi } from 'vite-plus/test';
import { localToday } from '../calendarUtils';

it('uses the date where the user is, not the UTC date', () => {
    const at = (instant: string, offset: number) => {
        const now = new Date(instant);
        vi.spyOn(now, 'getTimezoneOffset').mockReturnValue(offset);
        return localToday(now);
    };
    expect(at('2026-12-25T17:08:00Z', -420)).toBe('2026-12-26');
    expect(at('2026-12-25T16:59:00Z', -420)).toBe('2026-12-25');
    expect(at('2027-01-01T03:00:00Z', 300)).toBe('2026-12-31');
});
