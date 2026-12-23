import { describe, expect, it } from 'vitest';
import { formatDuration, parseEnteredDuration } from '../duration';

describe('parseEnteredDuration', () => {
    it.each([
        ['2', 120],
        ['1,5', 90],
        ['1.5h', 90],
        ['1,5h', 90],
        ['1h30', 90],
        ['1h 30m', 90],
        ['1:30', 90],
        ['1 h', 60],
        ['45m', 45],
        ['1d 2h', 600],
        ['1w', 2400],
        ['0', 0],
    ])('reads %s as %d minutes', (input, minutes) => {
        expect(parseEnteredDuration(input)).toBe(minutes);
    });

    it.each(['', ' ', 'abc', 'h', '-1h', '.5h', '1h75', '1:5', '1:75', '1:30:00', '1d 3', '5x', '1.5m', '1 2'])(
        'rejects %j',
        (input) => {
            expect(parseEnteredDuration(input)).toBeNull();
        },
    );
});

describe('formatDuration', () => {
    it.each([
        [120, '2h'],
        [90, '1h 30m'],
        [45, '45m'],
        [0, '0m'],
    ])('writes %d as %s', (minutes, text) => {
        expect(formatDuration(minutes)).toBe(text);
    });
});
