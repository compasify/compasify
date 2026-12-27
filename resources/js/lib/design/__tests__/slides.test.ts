import { describe, expect, it } from 'vite-plus/test';
import type { DesignDocument } from '@/types/design';
import { clockText, layoutElements, looksOf, SLIDE_LAYOUTS } from '../slides';

const words = { title: 'T', subtitle: 'S', heading: 'H', point: 'P' };
const box = { x: 0, y: 0, w: 10, h: 10 };

function deck(elements: DesignDocument['pages'][number]['elements']): DesignDocument {
    return { width: 1280, height: 720, unit: 'px', pages: [{ id: 'p1', elements }] };
}

describe('slide layouts', () => {
    it('keeps every element on the slide', () => {
        const looks = looksOf(deck([]));
        for (const [w, h] of [
            [1280, 720],
            [960, 720],
        ]) {
            for (const layout of SLIDE_LAYOUTS) {
                for (const element of layoutElements(layout, { w, h }, words, looks)) {
                    expect(element.x! + element.w!).toBeLessThanOrEqual(w);
                    expect(element.y! + (element.h ?? 0)).toBeLessThanOrEqual(h);
                }
            }
        }
    });

    it('takes the fonts and colors of the slides that are there', () => {
        const looks = looksOf(
            deck([
                { id: 'a', type: 'text', ...box, text: 'Big', size: 60, font: 'Anton', color: '#111111' },
                { id: 'b', type: 'text', ...box, text: 'A longer line', size: 20, font: 'Inter', color: '#222222' },
            ]),
        );
        const [title, body] = layoutElements('content', { w: 1280, h: 720 }, words, looks);
        expect([title.font, title.color]).toEqual(['Anton', '#111111']);
        expect([body.font, body.color]).toEqual(['Inter', '#222222']);
    });

    it('writes the time of a talk', () => {
        expect(clockText(247)).toBe('4:07');
        expect(clockText(3729)).toBe('1:02:09');
    });
});
