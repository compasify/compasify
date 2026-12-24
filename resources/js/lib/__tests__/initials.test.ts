import { describe, expect, it } from 'vitest';
import { getInitials } from '@/lib/utils';

describe('getInitials', () => {
    it('ignores the office that a company directory adds to a name', () => {
        expect(getInitials('Nguyen Thi Vien (HN | Sales)')).toBe('NV');
        expect(getInitials('Bùi Thế Hiển')).toBe('BH');
        expect(getInitials('(HN)')).toBe('(H');
        expect(getInitials('')).toBe('?');
    });
});
