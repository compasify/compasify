import { describe, expect, it } from 'vite-plus/test';
import type { WhiteboardIssue } from '@/types/whiteboard';
import type { WhiteboardElement } from '../elements';
import { csvRows, fileName, outlineOf, wordFiles } from '../export';
import { crc32, pdfOf, zipOf } from '../files';
import { cleanElements, nearestColor, notesOf, parseTable, readBoardFile } from '../import';
import { boardPicture, wrapText } from '../render';

const measure = (text: string, { size }: { size: number }) => text.length * size * 0.5;
const sticky = (id: string, x: number, y: number, text: string, extra = {}): WhiteboardElement => ({
    id,
    type: 'sticky',
    x,
    y,
    w: 100,
    h: 100,
    text,
    ...extra,
});
const section: WhiteboardElement = { id: 's', type: 'section', x: 0, y: 0, w: 400, h: 300, text: 'Ideas' };
const issues = new Map([
    [7, { id: 7, key: 'HP-7', summary: 'Ship <it>', status: { name: 'Doing', category: 'in_progress' } }],
]) as unknown as Map<number, WhiteboardIssue>;
const picture = (elements: WhiteboardElement[]) => boardPicture(elements, { issues, images: new Map(), measure }).svg;

/** The tags left open, or closed in the wrong order, in a piece of XML. */
function unclosedTags(xml: string): string[] {
    const open: string[] = [];
    for (const [, close, name, self] of xml.matchAll(/<(\/?)([\w:]+)[^>]*?(\/?)>/g)) {
        if (self) continue;
        if (!close) open.push(name);
        else if (open.pop() !== name) return [`/${name}`];
    }
    return open;
}

describe('pictures', () => {
    it('wraps at spaces and splits only words that are too long', () => {
        expect(wrapText('aa bb cc', 30, { size: 10 }, measure)).toEqual(['aa bb', 'cc']);
        expect(wrapText('abcdefgh', 20, { size: 10 }, measure)).toEqual(['abcd', 'efgh']);
        expect(wrapText('a\n\nb', 50, { size: 10 }, measure)).toEqual(['a', '', 'b']);
    });

    it('is valid XML whatever people type', () => {
        const svg = picture([sticky('a', 0, 0, '<b> & "q" \u0001')]);
        expect(svg).toContain('&lt;b&gt; &amp; &quot;q&quot;');
        expect(svg).not.toContain('\u0001');
    });

    it('shows issues and lines', () => {
        const svg = picture([
            { id: 'i', type: 'issue', x: 0, y: 0, w: 240, h: 76, linked_issue_id: 7, issue_key: 'HP-7' },
            { id: 'c', type: 'connector', x: 0, y: 0, w: 0, h: 0, start: { x: 0, y: 0 }, end: { x: 50, y: 50 } },
        ]);
        expect(svg).toContain('HP-7');
        expect(svg).toContain('Doing');
        expect(svg).not.toContain('NaN');
    });
});

describe('exported text', () => {
    const elements = [
        section,
        sticky('b', 200, 20, 'second'),
        sticky('a', 20, 20, 'first'),
        sticky('c', 900, 0, 'outside', { linked_issue_id: 7, issue_key: 'HP-7' }),
    ];
    const source = { title: 'Plan & more', elements, issues };

    it('follows the sections in reading order', () => {
        expect(outlineOf(elements).map((part) => [part.section?.id, part.items.map((el) => el.id)])).toEqual([
            ['s', ['a', 'b']],
            [undefined, ['c']],
        ]);
        expect(csvRows(source).slice(1)).toEqual([
            ['Ideas', 'sticky', 'first', '', '', ''],
            ['Ideas', 'sticky', 'second', '', '', ''],
            ['', 'sticky', 'outside', 'HP-7', 'Doing', ''],
        ]);
    });

    it('writes well-formed Word parts with links to the issues', () => {
        const files = wordFiles(source, { png: new Uint8Array(4), width: 800, height: 600 }, 'Other', 'https://x.test');
        for (const [name, content] of Object.entries(files)) {
            if (typeof content === 'string') expect(unclosedTags(content), name).toEqual([]);
        }
        expect(files['word/document.xml']).toContain('Plan &amp; more');
        expect(files['word/_rels/document.xml.rels']).toContain('https://x.test/browse/HP-7');
    });

    it('makes safe file names', () => {
        expect(fileName('a/b: c?', 'png')).toBe('a b  c.png');
        expect(fileName('///', 'pdf')).toBe('whiteboard.pdf');
    });
});

describe('containers', () => {
    it('stores files in a ZIP archive', () => {
        expect(crc32(new TextEncoder().encode('123456789'))).toBe(0xcbf43926);
        const zip = zipOf({ 'a.txt': 'hello', 'b/ü.txt': 'x' });
        const view = new DataView(zip.buffer);
        expect(view.getUint32(0, true)).toBe(0x04034b50);
        const end = zip.length - 22;
        expect(view.getUint32(end, true)).toBe(0x06054b50);
        expect(view.getUint16(end + 10, true)).toBe(2);
        expect(view.getUint32(view.getUint32(end + 16, true), true)).toBe(0x02014b50);
    });

    it('points every PDF object at its place', () => {
        const page = { jpeg: new Uint8Array([255, 216, 0, 200]), pixels: { width: 2, height: 1 }, width: 2, height: 1 };
        const text = new TextDecoder('latin1').decode(pdfOf([page, page]));
        const table = Number(text.match(/startxref\n(\d+)/)?.[1]);
        expect(text.slice(table, table + 4)).toBe('xref');
        const offsets = [...text.slice(table).matchAll(/(\d{10}) 00000 n/g)].map((match) => Number(match[1]));
        expect(offsets).toHaveLength(8);
        offsets.forEach((at, i) => expect(text.slice(at)).toMatch(new RegExp(`^${i + 1} 0 obj`)));
    });
});

describe('imports', () => {
    const board = (extra: object) => JSON.stringify({ type: 'compasify-whiteboard', version: 1, ...extra });

    it('brings back an exported board and keeps issues only on the same site', () => {
        const elements = [
            sticky('a', 0, 0, 'hi', { linked_issue_id: 7, issue_key: 'HP-7' }),
            { id: 'i', type: 'issue', x: 0, y: 0, w: 240, h: 76, linked_issue_id: 7, issue_key: 'HP-7' },
        ];
        const file = board({ origin: 'https://here', elements });
        const same = readBoardFile('x.json', file, 'https://here')?.elements ?? [];
        expect(same.map((el) => el.linked_issue_id)).toEqual([7, 7]);
        expect(same[0].id).not.toBe('a');
        const other = readBoardFile('x.json', file, 'https://there')?.elements ?? [];
        expect(other.map((el) => [el.type, el.linked_issue_id, el.text])).toEqual([['sticky', undefined, 'hi']]);
    });

    it('drops what a board does not know', () => {
        const [el, ...rest] = cleanElements(
            [
                { ...sticky('a', 0, 0, 'x'), color: 'red; }', onclick: 'x', w: 'wide' },
                { id: 'b', type: 'script', x: 0, y: 0 },
                null,
            ],
            true,
        );
        expect(rest).toEqual([]);
        expect(el.color).toBeUndefined();
        expect(el).not.toHaveProperty('onclick');
        expect(Number.isFinite(el.w)).toBe(true);
    });

    it('rejects other files', () => {
        expect(readBoardFile('x.json', '{"a":1}', '')).toBeNull();
        expect(readBoardFile('x.json', 'null', '')).toBeNull();
        expect(readBoardFile('x.bin', 'zzz', '')).toBeNull();
    });

    it('reads tables with quotes and other separators', () => {
        expect(parseTable('\uFEFFa;"b;""c"""\r\n\r\n1;2\n')).toEqual([
            ['a', 'b;"c"'],
            ['1', '2'],
        ]);
        expect(notesOf(parseTable('one\ntwo, more')).map((el) => el.text)).toEqual(['one', 'two\nmore']);
        const notes = notesOf(parseTable('section,text,color\nA,hello,pink\nB,,blue'));
        expect(notes.map((el) => [el.text, el.color])).toEqual([['hello', 'pink']]);
    });

    it('turns Excalidraw drawings into elements', () => {
        const at = { x: 10, y: 20, width: 100, height: 50 };
        const data = {
            type: 'excalidraw',
            elements: [
                { id: 'r', type: 'rectangle', ...at, backgroundColor: '#a5d8ff' },
                { id: 't', type: 'text', ...at, containerId: 'r', text: 'Box', fontSize: 20 },
                { id: 'gone', type: 'ellipse', ...at, isDeleted: true },
                {
                    id: 'arrow',
                    type: 'arrow',
                    ...at,
                    points: [
                        [0, 0],
                        [100, 50],
                    ],
                    startBinding: { elementId: 'r' },
                    endBinding: { elementId: 'gone' },
                    endArrowhead: 'arrow',
                },
                {
                    id: 'f',
                    type: 'freedraw',
                    ...at,
                    points: [
                        [0, 0],
                        [-5, 5],
                    ],
                },
                { id: 'img', type: 'image', ...at, fileId: 'file1' },
            ],
            files: { file1: { dataURL: 'data:image/png;base64,AA==' } },
        };
        const read = readBoardFile('x.excalidraw', JSON.stringify(data), '');
        const [box, arrow, drawing, image] = read?.elements ?? [];
        expect(read?.elements).toHaveLength(4);
        expect(box).toMatchObject({ type: 'shape', shape: 'rect', text: 'Box', size: 'l', color: 'blue' });
        expect(arrow).toMatchObject({ type: 'connector', from: box.id, end: { x: 110, y: 70 }, arrows: 'end' });
        expect(arrow.to).toBeUndefined();
        expect(drawing).toMatchObject({
            type: 'draw',
            x: 5,
            points: [
                [5, 0],
                [0, 5],
            ],
        });
        expect(read?.files[image.src ?? '']).toMatch(/^data:image/);
    });

    it('finds the closest color', () => {
        expect(['#ffc9c9', '#a5d8ff', '#b2f2bb', '#ffec99', '#d0bfff', '#1e1e1e', 'red'].map(nearestColor)).toEqual([
            'pink',
            'blue',
            'green',
            'yellow',
            'purple',
            'gray',
            'gray',
        ]);
    });
});
