import { describe, expect, it } from 'vite-plus/test';
import {
    applyChanges,
    connectorPath,
    copyElements,
    diffElements,
    fitView,
    readElements,
    toBoard,
    type WhiteboardElement,
    withoutElements,
    withSectionContents,
    zoomAt,
} from '../elements';
import { TEMPLATES, templateElements } from '../templates';

const el = (id: string, values: Partial<WhiteboardElement> = {}): WhiteboardElement => ({
    id,
    type: 'sticky',
    x: 0,
    y: 0,
    w: 100,
    h: 100,
    ...values,
});
const link = (id: string, from: string, to: string) => el(id, { type: 'connector', w: 0, h: 0, from, to });

describe('whiteboard elements', () => {
    it('gives notes from older boards a size and keeps their other fields', () => {
        const [note] = readElements([{ id: 'a', type: 'sticky', x: 40, y: 200, text: 'Old', linked_issue_id: 7 }]);
        expect(note).toMatchObject({ x: 40, y: 200, text: 'Old', linked_issue_id: 7 });
        expect(note.w).toBeGreaterThan(0);
        expect(readElements(null)).toEqual([]);
    });

    it('keeps edits by two people on different elements', () => {
        const base = [el('a', { text: 'A' }), el('b', { text: 'B' }), el('c')];
        const mine = [el('a', { text: 'mine' }), base[1], base[2], el('new')];
        const theirs = [el('a', { text: 'A' }), el('b', { text: 'theirs' })];
        const merged = applyChanges(theirs, diffElements(base, mine));
        expect(merged.map((e) => [e.id, e.text])).toEqual([
            ['a', 'mine'],
            ['b', 'theirs'],
            ['new', undefined],
        ]);
    });

    it('undoes only the elements a change touched', () => {
        const before = [el('a', { x: 0 }), el('b')];
        const after = [el('a', { x: 50 })];
        const changes = diffElements(before, after);
        const later = [el('a', { x: 50 }), el('other', { x: 9 })];
        const undone = applyChanges(later, changes, 'before');
        expect(undone.map((e) => [e.id, e.x])).toEqual([
            ['a', 0],
            ['other', 9],
            ['b', 0],
        ]);
    });

    it('keeps the issue made from a note when an earlier edit is undone', () => {
        const changes = diffElements([el('a', { text: 'Old' })], [el('a', { text: 'New' })]);
        const converted = [el('a', { text: 'New', linked_issue_id: 7, issue_key: 'PROJ-7' })];
        expect(applyChanges(converted, changes, 'before')[0]).toMatchObject({ text: 'Old', linked_issue_id: 7 });
    });

    it('removes connectors with the element they hang on', () => {
        const all = [el('a'), el('b'), el('c'), link('ab', 'a', 'b'), link('bc', 'b', 'c')];
        expect(withoutElements(all, new Set(['a'])).map((e) => e.id)).toEqual(['b', 'c', 'bc']);
    });

    it('copies connectors only when both ends are copied', () => {
        const copies = copyElements([el('a'), el('b'), link('ab', 'a', 'b'), link('bx', 'b', 'x')], { x: 10, y: 0 });
        expect(copies).toHaveLength(3);
        const connector = copies.find((e) => e.type === 'connector');
        expect([connector?.from, connector?.to]).toEqual([copies[0].id, copies[1].id]);
        expect(copies[0].id).not.toBe('a');
    });

    it('moves what lies inside a section with it', () => {
        const all = [
            el('s', { type: 'section', w: 300, h: 300 }),
            el('in', { x: 20, y: 20 }),
            el('edge', { x: 250, y: 20 }),
        ];
        expect([...withSectionContents(all, new Set(['s']))]).toEqual(['s', 'in']);
    });

    it('zooms around the pointer', () => {
        const view = { x: 30, y: -20, zoom: 1 };
        const at = { x: 200, y: 100 };
        const before = toBoard(at, view);
        const after = toBoard(at, zoomAt(view, at, 2));
        expect(after.x).toBeCloseTo(before.x);
        expect(after.y).toBeCloseTo(before.y);
    });

    it('fits the whole board without enlarging it', () => {
        expect(fitView({ x: 0, y: 0, w: 100, h: 100 }, 1000, 600).zoom).toBe(1);
        const view = fitView({ x: -500, y: 0, w: 4000, h: 400 }, 1000, 600);
        expect(-500 * view.zoom + view.x).toBeGreaterThanOrEqual(0);
        expect(3500 * view.zoom + view.x).toBeLessThanOrEqual(1000);
    });

    it('joins the facing sides of two elements', () => {
        const right = connectorPath(el('a'), el('b', { x: 300 })).d;
        expect(right.startsWith('M 100 50 ') && right.endsWith(' 300 50')).toBe(true);
        const below = connectorPath(el('a'), el('b', { y: 300 })).d;
        expect(below.startsWith('M 50 100 ') && below.endsWith(' 50 300')).toBe(true);
        // Diagonal neighbours: out of the bottom, into the side.
        const corner = connectorPath(el('a'), el('b', { x: -250, y: 300 })).d;
        expect(corner.startsWith('M 50 100 ') && corner.endsWith(' -150 350')).toBe(true);
    });

    it('starts templates with connectors that point at real elements', () => {
        const flow = templateElements('flow', 'en');
        const ids = new Set(flow.map((e) => e.id));
        const connectors = flow.filter((e) => e.type === 'connector');
        expect(connectors.length).toBeGreaterThan(0);
        expect(connectors.every((c) => ids.has(c.from ?? '') && ids.has(c.to ?? ''))).toBe(true);
    });

    it('moves, copies and removes stamps with what they were put on', () => {
        const board = [el('a'), el('mark', { type: 'stamp', on: 'a', x: 90 }), el('loose', { type: 'stamp', x: 500 })];
        expect([...withSectionContents(board, new Set(['a']))].sort()).toEqual(['a', 'mark']);
        expect(withoutElements(board, new Set(['a'])).map((e) => e.id)).toEqual(['loose']);
        const [note, mark] = copyElements(board.slice(0, 2), { x: 10, y: 0 });
        expect(mark.on).toBe(note.id);
        expect(copyElements([board[1]], { x: 0, y: 0 })[0].on).toBeUndefined();
    });

    it('leaves the author of a copy to whoever makes it', () => {
        const [copy] = copyElements([el('a', { by: 7, private: true })], { x: 0, y: 0 });
        expect(copy.by).toBeUndefined();
        expect(copy.private).toBeUndefined();
    });

    it('keeps other people away from what they cannot see', () => {
        expect(readElements([{ id: 'a', type: 'sticky', x: 0, y: 0, hidden: true }])[0].locked).toBe(true);
    });

    it.each(TEMPLATES.map((template) => template.id))('lays out the %s template', (id) => {
        for (const locale of ['vi', 'en']) {
            const made = templateElements(id, locale);
            const ids = new Set(made.map((e) => e.id));
            expect(made.length).toBeGreaterThan(0);
            expect(ids.size).toBe(made.length);
            for (const line of made.filter((e) => e.type === 'connector')) {
                expect(line.start || ids.has(line.from ?? '')).toBeTruthy();
                expect(line.end || ids.has(line.to ?? '')).toBeTruthy();
            }
        }
    });
});
