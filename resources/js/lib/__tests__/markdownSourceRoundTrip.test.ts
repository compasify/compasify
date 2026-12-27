import { describe, expect, it } from 'vite-plus/test';
import { markdownToTipTap, tipTapToMarkdown, type TipTapMark, type TipTapNode } from '@/lib/markdownAst';
import type { TipTapDoc } from '@/types/docs';

const text = (value: string, ...marks: TipTapMark[]): TipTapNode =>
    marks.length > 0 ? { type: 'text', text: value, marks } : { type: 'text', text: value };
const paragraph = (...content: TipTapNode[]): TipTapNode => ({ type: 'paragraph', content });
const doc = (...content: TipTapNode[]) => ({ type: 'doc', content }) as unknown as TipTapDoc;
const roundTrip = (input: TipTapDoc) => markdownToTipTap(tipTapToMarkdown(input));

const comment = (anchorId: string): TipTapMark => ({ type: 'commentHighlight', attrs: { anchorId } });

const database: TipTapNode = { type: 'inlineDatabase', attrs: { database_id: 4, view_id: null } };
const cql: TipTapNode = {
    type: 'cqlIssuesBlock',
    attrs: {
        cql: 'priority > High AND text ~ "a --> b | c"',
        saved_filter_id: null,
        saved_filter_name: null,
        view_mode: 'table',
        columns: ['key', 'summary'],
        limit: 20,
    },
};
const openApi: TipTapNode = {
    type: 'openApiBlock',
    attrs: {
        source_type: 'inline',
        spec_text: 'openapi: 3.0.0\ninfo:\n  title: "Demo --> API"\n',
        asset_id: null,
        spec_url: null,
        title: 'Demo',
    },
};
const synced = (...content: TipTapNode[]): TipTapNode => ({
    type: 'syncedBlock',
    attrs: { sync_group_id: 'sync-1', source_page_id: 7, restricted: false, can_edit: true },
    content,
});

describe('Markdown source round trip', () => {
    it('keeps database, CQL, OpenAPI and synced blocks', () => {
        const columns: TipTapNode = {
            type: 'layoutColumns',
            attrs: { columns: 2 },
            content: [
                { type: 'layoutColumn', content: [database] },
                { type: 'layoutColumn', content: [paragraph(text('Right'))] },
            ],
        };
        const input = doc(paragraph(text('Intro')), database, cql, openApi, synced(paragraph(text('Shared')), columns));

        expect(roundTrip(input)).toEqual(input);
    });

    it('keeps a block typed directly under a paragraph', () => {
        const directive = tipTapToMarkdown(doc(database));

        expect(markdownToTipTap(`Intro\n${directive}`)).toEqual(doc(paragraph(text('Intro')), database));
    });

    it('keeps comment and suggestion anchors, including overlapping ones', () => {
        const suggestion: TipTapMark = {
            type: 'suggestionInsert',
            attrs: {
                suggestion_id: 'sug-1',
                author_id: 5,
                author_name: 'An "A" <B> & C',
                created_at: '2026-12-16T00:00:00Z',
            },
        };
        const removal: TipTapMark = { ...suggestion, type: 'suggestionDelete' };
        const mention: TipTapNode = {
            type: 'mention',
            attrs: { id: '3', label: 'Linh', type: 'user' },
            marks: [comment('c-1')],
        };
        const input = doc(
            paragraph(
                text('See '),
                text('styled', { type: 'textStyle', attrs: { color: '#ff0000' } }, comment('c-1')),
                mention,
                text(' both', comment('c-1'), comment('c-2')),
                text(' old', removal),
                text(' new', { type: 'bold' }, suggestion),
                text(' end'),
            ),
        );

        expect(roundTrip(input)).toEqual(input);
    });

    it('keeps line breaks in paragraphs, lists and table cells', () => {
        const broken = (): TipTapNode => paragraph(text('One'), { type: 'hardBreak' }, text('- two'));
        const cell = (type: string): TipTapNode => ({
            type,
            attrs: { colspan: 1, rowspan: 1 },
            content: [broken()],
        });
        const input = doc(
            broken(),
            { type: 'bulletList', content: [{ type: 'listItem', content: [broken()] }] },
            {
                type: 'table',
                content: [
                    { type: 'tableRow', content: [cell('tableHeader')] },
                    { type: 'tableRow', content: [cell('tableCell')] },
                ],
            },
        );

        expect(roundTrip(input)).toEqual(input);
        expect(markdownToTipTap('One  \nTwo\nthree')).toEqual(
            doc(paragraph(text('One'), { type: 'hardBreak' }, text('Two three'))),
        );
    });

    it('keeps tables that Markdown cannot express', () => {
        const cell = (type: string, attrs: Record<string, unknown>, ...content: TipTapNode[]) => ({
            type,
            attrs: { colspan: 1, rowspan: 1, ...attrs },
            content,
        });
        const input = doc({
            type: 'table',
            content: [
                { type: 'tableRow', content: [cell('tableHeader', { colspan: 2 }, paragraph(text('Wide')))] },
                {
                    type: 'tableRow',
                    content: [
                        cell('tableCell', {}, paragraph(text('One')), paragraph(text('Two'))),
                        cell(
                            'tableCell',
                            {},
                            {
                                type: 'bulletList',
                                content: [{ type: 'listItem', content: [paragraph(text('Item'))] }],
                            },
                        ),
                    ],
                },
            ],
        });

        expect(roundTrip(input)).toEqual(input);
    });

    it('keeps draw.io diagrams and leaves other drawio fences as code', () => {
        const xml = '<mxfile>\n\n  <diagram name="A"><mxGraphModel/></diagram>\n</mxfile>';
        const input = doc(
            { type: 'drawioBlock', attrs: { title: 'Net map', xml } },
            { type: 'drawioBlock', attrs: { title: '', xml: '' } },
        );

        expect(roundTrip(input)).toEqual(input);
        expect(markdownToTipTap('```drawio\nhello\n```').content).toMatchObject([{ type: 'codeBlock' }]);
    });

    it('keeps copied Markdown free of editor-only syntax', () => {
        const input = doc(synced(paragraph(text('Shared', comment('c-1')))), database);

        expect(tipTapToMarkdown(input, { clean: true })).toBe('Shared');
    });

    it('treats directives with unknown nodes or unsafe links as text', () => {
        const table = (node: TipTapNode) =>
            `<!-- block:${JSON.stringify({ type: 'table', content: [{ type: 'tableRow', content: [node] }] })} -->`;
        const unsafe = [
            '<!-- block:{"type":"evilNode"} -->',
            '<!-- block:{"type":"openApiBlock","attrs":{"spec_url":"javascript:alert(1)"}} -->',
            '<!-- block:{broken} -->',
            table({ type: 'evilNode' }),
            table(paragraph(text('x', { type: 'link', attrs: { href: 'javascript:alert(1)' } }))),
        ];

        for (const line of unsafe) {
            expect((markdownToTipTap(line).content as TipTapNode[]).map((n) => n.type)).toEqual(['paragraph']);
        }
    });
});
