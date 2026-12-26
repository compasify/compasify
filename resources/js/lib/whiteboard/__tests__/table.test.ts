import { describe, expect, it } from 'vite-plus/test';
import type { WhiteboardElement } from '../elements';
import { resized } from '../elements';
import { linkElement, webAddress } from '../links';
import {
    tableFields,
    tableOf,
    textOf,
    withCell,
    withColumn,
    withColumnWidth,
    withoutColumn,
    withoutRow,
    withRow,
} from '../table';

const table = (cells: string[][]): WhiteboardElement => ({
    id: 't',
    type: 'table',
    x: 0,
    y: 0,
    ...tableFields(cells, 100, 40),
});

describe('whiteboard tables', () => {
    it('adds and removes rows and columns where asked, and stays as large as its cells', () => {
        const start = table([
            ['a', 'b'],
            ['c', 'd'],
        ]);
        const wider = withColumn(withRow(start, 1), 1);
        expect(wider.cells).toEqual([
            ['a', '', 'b'],
            ['', '', ''],
            ['c', '', 'd'],
        ]);
        expect([wider.w, wider.h]).toEqual([300, 120]);
        expect(withoutColumn(withoutRow(wider, 1), 1)).toEqual(start);
        expect(start.cells).toEqual([
            ['a', 'b'],
            ['c', 'd'],
        ]);
    });

    it('keeps the last row and column', () => {
        const one = table([['a']]);
        expect(withoutRow(one, 0)).toBe(one);
        expect(withoutColumn(one, 0)).toBe(one);
    });

    it('grows a row for long text but never shrinks it', () => {
        const long = withCell(table([['a']]), { row: 0, column: 0 }, 'much more', 90);
        expect(long.h).toBe(90);
        expect(withCell(long, { row: 0, column: 0 }, 'a', 20).h).toBe(90);
    });

    it('spreads a new size over its columns and rows', () => {
        const large = resized(withColumnWidth(table([['a', 'b']]), 0, 300), { x: 5, y: 5, w: 800, h: 80 });
        expect(tableOf(large).columns).toEqual([600, 200]);
        expect([large.x, large.w, large.h]).toEqual([5, 800, 80]);
    });

    it('fills up rows that are too short', () => {
        expect(tableOf(table([['a', 'b'], ['c']])).cells[1]).toEqual(['c', '']);
        expect(textOf(table([['a', 'b'], ['c']]))).toBe('a\tb\nc');
    });
});

describe('whiteboard links', () => {
    it('only takes web pages', () => {
        expect(webAddress('https://example.com/a b')).toBeNull();
        expect(webAddress('javascript:alert(1)')).toBeNull();
        expect(webAddress(' https://example.com/a ')).toBe('https://example.com/a');
    });

    it('names a link after its page when nobody does', () => {
        const at = { x: 0, y: 0 };
        expect(linkElement('https://www.example.com/docs/first-steps.html', '', at).text).toBe('first steps');
        expect(linkElement('https://www.example.com/', '', at).text).toBe('example.com');
        expect(linkElement('https://example.com/%E0%A4%A', '', at).text).toBe('%E0%A4%A');
    });
});
