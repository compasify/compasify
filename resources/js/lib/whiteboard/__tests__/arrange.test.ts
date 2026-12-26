import { describe, expect, it } from 'vite-plus/test';
import { arrange, countUnits, inReadingOrder, snap } from '../arrange';
import { connectorLine, copyElements, moved, type WhiteboardElement, withEnd, withGroups } from '../elements';

const box = (id: string, x: number, y: number, extra = {}): WhiteboardElement => ({
    id,
    type: 'sticky',
    x,
    y,
    w: 100,
    h: 100,
    ...extra,
});
const all = (...ids: string[]) => new Set(ids);

describe('arranging', () => {
    it('lines up and spaces out', () => {
        const elements = [box('a', 0, 0), box('b', 130, 40), box('c', 500, 90)];
        expect(arrange(elements, all('a', 'b', 'c'), 'left').map((el) => el.x)).toEqual([0, 0, 0]);
        expect(arrange(elements, all('a', 'b', 'c'), 'spreadX').map((el) => el.x)).toEqual([0, 250, 500]);
    });

    it('moves a group as one', () => {
        const elements = [box('a', 0, 0, { group: 'g' }), box('b', 150, 0, { group: 'g' }), box('c', 40, 300)];
        expect(countUnits(elements, all('a', 'b', 'c'))).toBe(2);
        const [a, b] = arrange(elements, all('a', 'b', 'c'), 'right');
        expect(b.x - a.x).toBe(150);
    });

    it('snaps to a nearby edge only', () => {
        const others = [box('o', 0, 0)];
        expect(snap({ x: 4, y: 300, w: 80, h: 80 }, others, 6)).toMatchObject({ dx: -4, dy: 0 });
        expect(snap({ x: 40, y: 300, w: 80, h: 80 }, others, 6)).toMatchObject({ dx: 0, dy: 0, guides: [] });
    });

    it('reads rows from left to right', () => {
        const order = inReadingOrder([box('c', 0, 400), box('b', 300, 0), box('a', 0, 10)]);
        expect(order.map((el) => el.id)).toEqual(['a', 'b', 'c']);
    });
});

describe('groups and free connectors', () => {
    it('selects and copies whole groups', () => {
        const elements = [box('a', 0, 0, { group: 'g' }), box('b', 0, 0, { group: 'g' }), box('c', 0, 0)];
        expect([...withGroups(elements, all('a'))].sort()).toEqual(['a', 'b']);
        const [a, b] = copyElements(elements.slice(0, 2), { x: 0, y: 0 });
        expect(a.group).toBe(b.group);
        expect(a.group).not.toBe('g');
    });

    it('moves free ends and lets them be joined', () => {
        const line: WhiteboardElement = {
            ...box('l', 0, 0),
            type: 'connector',
            w: 0,
            h: 0,
            start: { x: 0, y: 0 },
            end: { x: 50, y: 0 },
        };
        const next = moved(line, 10, 5);
        expect([next.start, next.end]).toEqual([
            { x: 10, y: 5 },
            { x: 60, y: 5 },
        ]);
        const joined = withEnd(line, 'end', 'a');
        expect(joined.to).toBe('a');
        expect(joined.end).toBeUndefined();
        const drawn = connectorLine(joined, new Map([['a', box('a', 200, 0)]]));
        expect(drawn?.end.x).toBe(200);
        expect(connectorLine(joined, new Map())).toBeNull();
    });
});
