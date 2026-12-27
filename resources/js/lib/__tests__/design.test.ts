import { describe, expect, it } from 'vite-plus/test';
import { keepEqualParts } from '@/lib/design/engine';
import { hits, resizeBox, snapMove, turn } from '@/lib/design/geometry';
import { replaceRange, styleAll, styleRange } from '@/lib/design/runs';
import type { DesignElement } from '@/types/design';

describe('resizing', () => {
    it('keeps the opposite corner in place on a rotated element', () => {
        const start = { x: 100, y: 100, w: 80, h: 40, rotation: 30 };
        const corner = (box: typeof start) => {
            const [x, y] = turn(-box.w / 2, -box.h / 2, box.rotation);
            return [box.x + box.w / 2 + x, box.y + box.h / 2 + y];
        };
        const after = resizeBox(start, 'se', 25, 60) as typeof start;
        expect(after.w).not.toBeCloseTo(start.w);
        corner(after).forEach((value, index) => expect(value).toBeCloseTo(corner(start)[index]));
    });

    it('keeps the ratio when asked to', () => {
        expect(resizeBox({ x: 0, y: 0, w: 100, h: 50 }, 'se', 100, 0, { keepRatio: true })).toMatchObject({
            w: 200,
            h: 100,
        });
    });
});

it('finds a thin line within reach of the pointer', () => {
    const line = { x: 0, y: 50, w: 100, h: 0 };
    expect(hits(line, 50, 54, 6)).toBe(true);
    expect(hits(line, 50, 60, 6)).toBe(false);
});

it('snaps to the middle of the page and shows where', () => {
    const snap = snapMove({ x: 47, y: 10, w: 100, h: 20 }, [], { w: 200, h: 400 }, 5);
    expect(snap.dx).toBe(3);
    expect(snap.guides).toMatchObject([{ axis: 'x', at: 100 }]);
});

describe('text with several looks', () => {
    it('styles a part and joins equal neighbours again', () => {
        const bold = styleRange([{ text: 'Xin chào bạn' }], 4, 8, { weight: 700 });
        expect(bold).toEqual([{ text: 'Xin ' }, { text: 'chào', weight: 700 }, { text: ' bạn' }]);
        expect(styleRange(bold, 0, 12, { weight: undefined })).toEqual([{ text: 'Xin chào bạn' }]);
    });

    it('types in the look of the text before the cursor', () => {
        const runs = [{ text: 'a', color: '#ff0000' }, { text: 'b' }];
        expect(replaceRange(runs, 1, 1, '\n')).toEqual([{ text: 'a\n', color: '#ff0000' }, { text: 'b' }]);
        expect(replaceRange([{ text: 'ab', size: 9 }], 0, 2, '')).toEqual([{ text: '', size: 9 }]);
    });

    it('lets one look win over the looks of parts', () => {
        const element = { type: 'text', runs: [{ text: 'a', color: '#ff0000' }, { text: 'b' }] } as DesignElement;
        expect(styleAll(element, { color: '#000000' })).toEqual({ color: '#000000', runs: [{ text: 'ab' }] });
    });
});

it('reuses what stayed the same, also when its place changed', () => {
    const before = {
        pages: [
            {
                id: 'p',
                elements: [
                    { id: 'a', x: 1 },
                    { id: 'b', x: 2 },
                ],
            },
        ],
    };
    const after = structuredClone(before);
    after.pages[0].elements.reverse();
    after.pages[0].elements[0].x = 9;
    const kept = keepEqualParts(before, after);
    expect(kept).toEqual(after);
    expect(kept.pages[0].elements[1]).toBe(before.pages[0].elements[0]);
    expect(keepEqualParts(before, structuredClone(before))).toBe(before);
});
