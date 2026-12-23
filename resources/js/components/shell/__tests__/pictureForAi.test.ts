import { describe, expect, it } from 'vitest';
import { fitWithin } from '../pictureForAi';

describe('fitWithin', () => {
    it('shrinks the longer side and keeps the shape', () => {
        expect(fitWithin(3200, 1800, 1600)).toEqual({ width: 1600, height: 900 });
        expect(fitWithin(1000, 4000, 1600)).toEqual({ width: 400, height: 1600 });
    });

    it('never enlarges and never reaches zero', () => {
        expect(fitWithin(300, 200, 1600)).toEqual({ width: 300, height: 200 });
        expect(fitWithin(10000, 1, 1600)).toEqual({ width: 1600, height: 1 });
    });
});
