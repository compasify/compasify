import { describe, expect, it } from 'vite-plus/test';
import { calculate, calculationsFor } from '../databaseCalculations';

describe('data table calculations', () => {
    it('works out figures from numbers and leaves out empty cells and text', () => {
        const values = [1000, '250.5', null, '', 'n/a', 10];
        expect(calculate('sum', values, 'en')).toBe('1,260.5');
        expect(calculate('average', values, 'en')).toBe('420.17');
        expect(calculate('median', values, 'en')).toBe('250.5');
        expect(calculate('median', [1, 2, 3, 10], 'en')).toBe('2.5');
        expect(calculate('min', values, 'en')).toBe('10');
        expect(calculate('max', values, 'en')).toBe('1,000');
        expect(calculate('sum', [null, 'n/a'], 'en')).toBeNull();
    });

    it('counts filled, empty and different values', () => {
        const values = ['a', 'a', 'b', null, []];
        expect(calculate('entries', values, 'en')).toBe('5');
        expect(calculate('filled', values, 'en')).toBe('3');
        expect(calculate('empty', values, 'en')).toBe('2');
        expect(calculate('unique', values, 'en')).toBe('2');
        expect(calculate('percent_filled', values, 'en')).toBe('60%');
        expect(calculate('percent_empty', values, 'en')).toBe('40%');
        expect(calculate('percent_filled', [], 'en')).toBeNull();
    });

    it('counts a box that was never touched as not checked', () => {
        const values = [true, false, null];
        expect(calculate('checked', values, 'en')).toBe('1');
        expect(calculate('unchecked', values, 'en')).toBe('2');
        expect(calculate('percent_checked', values, 'en')).toBe('33.3%');
    });

    it('finds the first and last day', () => {
        const values = ['2026-12-26', null, '2025-01-05'];
        expect(calculate('earliest', values, 'en-US')).toBe('1/5/2025');
        expect(calculate('latest', values, 'en-US')).toBe('12/26/2026');
    });

    it('offers sums for numbers only', () => {
        expect(calculationsFor('number')).toContain('sum');
        expect(calculationsFor('text')).not.toContain('sum');
        expect(calculationsFor('checkbox')).not.toContain('sum');
    });
});
