import { Fragment, Schema, Slice } from '@tiptap/pm/model';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { en } from '@/i18n/en';
import { vi as viDict } from '@/i18n/vi';
import type { TipTapDoc } from '@/types/docs';
import {
    htmlFragmentToMarkdown,
    isSafeUrl,
    looksLikeMarkdown,
    markdownToTipTap,
    tipTapSliceToMarkdown,
    tipTapToMarkdown,
    type TipTapNode,
} from '@/lib/markdownAst';

afterEach(() => {
    vi.unstubAllGlobals();
});

function collectNodes(node: TipTapNode, predicate: (n: TipTapNode) => boolean, out: TipTapNode[] = []): TipTapNode[] {
    if (predicate(node)) out.push(node);
    for (const child of node.content ?? []) {
        collectNodes(child, predicate, out);
    }
    return out;
}

function collectKeyPaths(obj: unknown, prefix = ''): string[] {
    if (typeof obj !== 'object' || obj === null) return prefix ? [prefix] : [];
    const paths: string[] = [];
    for (const [key, value] of Object.entries(obj as Record<string, unknown>)) {
        const next = prefix ? `${prefix}.${key}` : key;
        if (typeof value === 'object' && value !== null) {
            paths.push(...collectKeyPaths(value, next));
        } else {
            paths.push(next);
        }
    }
    return paths.sort();
}

function collectLeafValues(obj: unknown, prefix = ''): Array<{ path: string; value: unknown }> {
    if (typeof obj !== 'object' || obj === null) return [{ path: prefix, value: obj }];
    const entries: Array<{ path: string; value: unknown }> = [];
    for (const [key, value] of Object.entries(obj as Record<string, unknown>)) {
        const next = prefix ? `${prefix}.${key}` : key;
        if (typeof value === 'object' && value !== null) {
            entries.push(...collectLeafValues(value, next));
        } else {
            entries.push({ path: next, value });
        }
    }
    return entries;
}

const sliceSchema = new Schema({
    nodes: {
        doc: { content: 'block+' },
        paragraph: { group: 'block', content: 'inline*' },
        text: { group: 'inline' },
        issueEmbed: {
            group: 'inline',
            inline: true,
            atom: true,
            attrs: {
                issue_id: { default: null },
                issue_key: { default: '' },
            },
        },
        pageEmbed: {
            group: 'inline',
            inline: true,
            atom: true,
            attrs: {
                page_id: { default: null },
                title: { default: '' },
            },
        },
        tocBlock: { group: 'block', atom: true },
        mathBlock: {
            group: 'block',
            atom: true,
            attrs: { latex: { default: '' } },
        },
        smartLink: {
            group: 'block',
            atom: true,
            attrs: {
                url: { default: '' },
                kind: { default: 'generic' },
                title: { default: null },
            },
        },
        mediaEmbed: {
            group: 'block',
            atom: true,
            attrs: {
                src: { default: '' },
                kind: { default: 'file' },
                filename: { default: '' },
                asset_id: { default: null },
            },
        },
        horizontalRule: { group: 'block', atom: true },
        callout: {
            group: 'block',
            content: 'block+',
            attrs: {
                tone: { default: 'info' },
                icon: { default: '💡' },
            },
        },
        table: { group: 'block', content: 'tableRow+' },
        tableRow: { content: '(tableHeader | tableCell)+' },
        tableHeader: { content: 'block+', attrs: { colspan: { default: 1 }, rowspan: { default: 1 } } },
        tableCell: { content: 'block+', attrs: { colspan: { default: 1 }, rowspan: { default: 1 } } },
    },
});

interface MockDomElement {
    nodeType: 1;
    tagName: string;
    attrs: Record<string, string>;
    childNodes: MockDomNode[];
    children: MockDomElement[];
    textContent: string;
    hasAttribute: (name: string) => boolean;
    getAttribute: (name: string) => string | null;
    querySelector: (selector: string) => MockDomElement | null;
    querySelectorAll: (selector: string) => MockDomElement[];
}

interface MockDomText {
    nodeType: 3;
    textContent: string;
}

type MockDomNode = MockDomElement | MockDomText;

function mockText(text: string): MockDomText {
    return { nodeType: 3, textContent: text };
}

function mockEl(tagName: string, attrs: Record<string, string> = {}, childNodes: MockDomNode[] = []): MockDomElement {
    const children = childNodes.filter((c): c is MockDomElement => c.nodeType === 1);
    const matchesSelector = (el: MockDomElement, selector: string): boolean => {
        if (selector === 'input[type="checkbox"]') {
            return el.tagName.toLowerCase() === 'input' && el.attrs.type === 'checkbox';
        }
        return el.tagName.toLowerCase() === selector.toLowerCase();
    };
    const walk = (el: MockDomElement, selector: string, acc: MockDomElement[] = []): MockDomElement[] => {
        for (const child of el.children) {
            if (matchesSelector(child, selector)) acc.push(child);
            walk(child, selector, acc);
        }
        return acc;
    };
    const element: MockDomElement = {
        nodeType: 1,
        tagName: tagName.toUpperCase(),
        attrs,
        childNodes,
        children,
        get textContent() {
            return childNodes.map((c) => c.textContent).join('');
        },
        hasAttribute: (name: string) => Object.prototype.hasOwnProperty.call(attrs, name),
        getAttribute: (name: string) => (Object.prototype.hasOwnProperty.call(attrs, name) ? attrs[name] : null),
        querySelector: (selector: string) => walk(element, selector)[0] ?? null,
        querySelectorAll: (selector: string) => walk(element, selector),
    };
    return element;
}

describe('looksLikeMarkdown', () => {
    it.each([
        ['ATX H1 heading', '# Architecture Overview'],
        ['ATX H4 heading', '#### API Contract'],
        ['fenced code block (backticks)', '```rust\nfn main() {}\n```'],
        ['fenced code block (tildes)', '~~~mermaid\ngraph TD;\nA-->B;\n~~~'],
        ['GFM table', '| Key | Owner |\n| --- | --- |\n| KEY-12 | Alice |'],
        ['task list unchecked', '- [ ] Verify schema migration'],
        ['task list checked', '- [x] Ship phase 1'],
        ['callout directive', '> [!WARNING]\n> Breaking change ahead'],
        ['multi-line bullet list', '- First item\n- Second item'],
        ['multi-line ordered list', '1. Step one\n2. Step two'],
        ['inline bold', 'Deploy **production** build now'],
        ['inline strikethrough', 'Remove ~~deprecated~~ endpoint'],
        ['inline code', 'Run `npm run types:check` locally'],
        ['inline markdown link', 'See [the spec](https://example.com/spec) for details'],
    ])('detects %s as Markdown', (_label, input) => {
        expect(looksLikeMarkdown(input)).toBe(true);
    });

    it.each([
        ['plain prose sentence', 'Just a normal sentence describing the feature without markup.'],
        ['plain prose with numbers and punctuation', 'Version 2.1 ships on Friday, check with the team.'],
        ['single HTTPS URL', 'https://example.com/docs/42?tab=history#top'],
        ['single HTTP URL', 'http://localhost:8000/projects/KEY/issues'],
        ['empty string', ''],
        ['whitespace only', '   \n\t  '],
    ])('rejects %s', (_label, input) => {
        expect(looksLikeMarkdown(input)).toBe(false);
    });
});

describe('markdownToTipTap and tipTapToMarkdown round-trip', () => {
    const richMarkdownFixture = [
        '# Heading 1',
        '## Heading 2',
        '### Heading 3',
        '#### Heading 4',
        '##### Heading 5',
        '###### Heading 6',
        '',
        '[[toc]]',
        '',
        '- [ ] Parent task',
        '  - [x] Nested done task',
        '  - [ ] Nested open task',
        '',
        '| Col A | Col B | Col C |',
        '| --- | --- | --- |',
        '| R1C1 | R1C2 | R1C3 |',
        '| R2C1 | R2C2 | R2C3 |',
        '',
        '```rust',
        'fn round_trip(ok: bool) -> bool {',
        '    ok',
        '}',
        '```',
        '',
        '```mermaid',
        'graph TD;',
        '    A-->B;',
        '```',
        '',
        '> [!NOTE]',
        '> Note callout body',
        '',
        '> [!INFO]',
        '> Info callout body',
        '',
        '> [!TIP]',
        '> Tip callout body',
        '',
        '> [!WARNING]',
        '> Warning callout body',
        '',
        '> [!CAUTION]',
        '> Caution callout body',
        '',
        '> [!SUCCESS]',
        '> Success callout body',
        '',
        '<details open>',
        '<summary>Expanded section</summary>',
        '',
        'Inside open toggle',
        '',
        '</details>',
        '',
        '<details>',
        '<summary>Collapsed section</summary>',
        '',
        'Inside closed toggle',
        '',
        '</details>',
        '',
        'Track [[issue:KEY-12|Fix markdown parser]] with <!-- status:green|Shipped --> badge.',
        '',
        '[[page:42|Architecture]]',
        '',
        'Reference inline math $e^{i\\pi} + 1 = 0$ and footnote[^fn1].',
        '',
        '$$',
        '\\int_0^1 x^2 dx = \\frac{1}{3}',
        '$$',
        '',
        '---',
        '',
        '![System diagram](https://example.com/diagram.png "Architecture")',
        '',
        '[^fn1]: Footnote explanation text',
    ].join('\n');

    function assertAllNodesPresent(doc: TipTapNode) {
        const headings = collectNodes(doc, (n) => n.type === 'heading');
        expect(headings.map((h) => h.attrs?.level)).toEqual([1, 2, 3, 4, 5, 6]);

        const tocBlocks = collectNodes(doc, (n) => n.type === 'tocBlock');
        expect(tocBlocks).toHaveLength(1);

        const topTaskLists = (doc.content ?? []).filter((n) => n.type === 'taskList');
        expect(topTaskLists).toHaveLength(1);
        const parentItem = topTaskLists[0].content?.[0];
        expect(parentItem?.type).toBe('taskItem');
        expect(parentItem?.attrs?.checked).toBe(false);
        const nestedList = parentItem?.content?.find((c) => c.type === 'taskList');
        expect(nestedList?.content).toHaveLength(2);
        expect(nestedList?.content?.[0].attrs?.checked).toBe(true);
        expect(nestedList?.content?.[1].attrs?.checked).toBe(false);

        const tables = collectNodes(doc, (n) => n.type === 'table');
        expect(tables).toHaveLength(1);
        expect(tables[0].content).toHaveLength(3);
        expect(tables[0].content?.[0].content?.every((c) => c.type === 'tableHeader')).toBe(true);
        expect(tables[0].content?.[0].content).toHaveLength(3);
        expect(tables[0].content?.[1].content?.every((c) => c.type === 'tableCell')).toBe(true);
        expect(tables[0].content?.[1].content).toHaveLength(3);
        expect(tables[0].content?.[2].content).toHaveLength(3);

        const codeBlocks = collectNodes(doc, (n) => n.type === 'codeBlock');
        expect(codeBlocks.map((c) => c.attrs?.language)).toEqual(['rust']);
        expect(codeBlocks[0].content?.[0].text).toContain('fn round_trip');

        const mermaidBlocks = collectNodes(doc, (n) => n.type === 'mermaidBlock');
        expect(mermaidBlocks).toHaveLength(1);
        expect(mermaidBlocks[0].attrs?.code).toContain('graph TD;');

        const callouts = collectNodes(doc, (n) => n.type === 'callout');
        expect(callouts.map((c) => c.attrs?.tone)).toEqual(['info', 'info', 'success', 'warning', 'danger', 'success']);

        const toggles = collectNodes(doc, (n) => n.type === 'toggleBlock');
        expect(toggles).toHaveLength(2);
        expect(toggles[0].attrs).toEqual({ title: 'Expanded section', open: true });
        expect(toggles[1].attrs).toEqual({ title: 'Collapsed section', open: false });

        const issueEmbeds = collectNodes(doc, (n) => n.type === 'issueEmbed');
        expect(issueEmbeds).toHaveLength(1);
        expect(issueEmbeds[0].attrs?.issue_key).toBe('KEY-12');

        const pageEmbeds = collectNodes(doc, (n) => n.type === 'pageEmbed');
        expect(pageEmbeds).toHaveLength(1);
        expect(pageEmbeds[0].attrs).toEqual({ page_id: 42, title: 'Architecture' });

        const statusBadges = collectNodes(doc, (n) => n.type === 'statusBadge');
        expect(statusBadges).toHaveLength(1);
        expect(statusBadges[0].attrs).toEqual({ label: 'Shipped', color: 'green' });

        const fnRefs = collectNodes(doc, (n) => n.type === 'footnoteReference');
        expect(fnRefs).toHaveLength(1);
        expect(fnRefs[0].attrs).toEqual({ id: 'fn1' });

        const fnDefs = collectNodes(doc, (n) => n.type === 'footnoteDefinition');
        expect(fnDefs).toHaveLength(1);
        expect(fnDefs[0].attrs).toEqual({ id: 'fn1' });

        const mathInlines = collectNodes(doc, (n) => n.type === 'mathInline');
        expect(mathInlines).toHaveLength(1);
        expect(mathInlines[0].attrs?.latex).toBe('e^{i\\pi} + 1 = 0');

        const mathBlocks = collectNodes(doc, (n) => n.type === 'mathBlock');
        expect(mathBlocks).toHaveLength(1);
        expect(mathBlocks[0].attrs?.latex).toBe('\\int_0^1 x^2 dx = \\frac{1}{3}');

        const hrs = collectNodes(doc, (n) => n.type === 'horizontalRule');
        expect(hrs).toHaveLength(1);

        const images = collectNodes(doc, (n) => n.type === 'image');
        expect(images).toHaveLength(1);
        expect(images[0].attrs).toEqual({
            src: 'https://example.com/diagram.png',
            alt: 'System diagram',
            title: 'Architecture',
        });
    }

    it('survives 5 consecutive Rich -> Source -> Split -> Rich round-trip cycles without node loss', () => {
        let richDoc = markdownToTipTap(richMarkdownFixture);
        assertAllNodesPresent(richDoc as unknown as TipTapNode);

        let baselineSource: string | null = null;
        let baselineDoc: unknown = null;

        for (let cycle = 1; cycle <= 5; cycle++) {
            // Rich -> Source
            const sourceMarkdown = tipTapToMarkdown(richDoc);
            // Source -> Split (source parsed into live split preview AST)
            const splitPreviewDoc = markdownToTipTap(sourceMarkdown);
            assertAllNodesPresent(splitPreviewDoc as unknown as TipTapNode);
            // Split -> Rich (round-trip back through serialized Markdown)
            const splitMarkdown = tipTapToMarkdown(splitPreviewDoc);
            richDoc = markdownToTipTap(splitMarkdown);
            assertAllNodesPresent(richDoc as unknown as TipTapNode);

            if (cycle === 1) {
                baselineSource = sourceMarkdown;
                baselineDoc = richDoc;
            } else {
                expect(sourceMarkdown).toBe(baselineSource);
                expect(richDoc).toEqual(baselineDoc);
            }
        }
    });

    it('supports legacy codeBlock(language=mermaid) compatibility and round-trips layout/macro nodes & rich marks', () => {
        const legacyDoc: TipTapDoc = {
            type: 'doc',
            content: [
                {
                    type: 'codeBlock',
                    attrs: { language: 'mermaid' },
                    content: [{ type: 'text', text: 'graph LR; A-->B;' }],
                },
            ],
        };
        const legacyMd = tipTapToMarkdown(legacyDoc);
        expect(legacyMd).toContain('```mermaid\ngraph LR; A-->B;\n```');
        const reparsed = markdownToTipTap(legacyMd) as unknown as TipTapNode;
        expect(collectNodes(reparsed, (n) => n.type === 'mermaidBlock')).toHaveLength(1);

        const extendedMd = [
            '<!-- code:{"filename":"app.ts","show_line_numbers":true,"word_wrap":true} -->',
            '```ts',
            'export const ok = true;',
            '```',
            '',
            ':::columns{count=2}',
            ':::column',
            'Left column',
            ':::',
            ':::column',
            'Right column',
            ':::',
            ':::',
            '',
            ':::tabs',
            ':::tab{title="TypeScript" language="ts"}',
            '```ts',
            'const x = 1;',
            '```',
            ':::',
            ':::tab{title="Notes"}',
            'Plain tab body',
            ':::',
            ':::',
            '',
            ':::excerpt{name="intro" hidden=false}',
            'Excerpt with <!-- date:2026-12-25 --> and <!-- anchor:top_sec --> and <span style="color:#2563eb">blue</span> <mark data-color="#fef08a">hi</mark> <sub>2</sub> <sup>3</sup>.',
            ':::',
            '',
            '[[excerpt-include:42|intro]]',
            '',
            '<!-- macro:content-by-label {"labels":["spec"],"scope":"space","limit":10,"show_excerpt":true} -->',
            '',
            '<!-- macro:page-properties-report {"labels":["adr"],"columns":["owner"],"limit":15} -->',
            '',
            '<!-- macro:inline-tasks-report {"scope":"mine","status":"pending","limit":25} -->',
        ].join('\n');

        const doc1 = markdownToTipTap(extendedMd) as unknown as TipTapNode;
        const rt1 = tipTapToMarkdown(doc1 as unknown as TipTapDoc);
        const doc2 = markdownToTipTap(rt1) as unknown as TipTapNode;
        expect(doc2).toEqual(doc1);

        expect(collectNodes(doc1, (n) => n.type === 'codeBlock' && n.attrs?.filename === 'app.ts')).toHaveLength(1);
        expect(collectNodes(doc1, (n) => n.type === 'layoutColumns')).toHaveLength(1);
        expect(collectNodes(doc1, (n) => n.type === 'tabsBlock')).toHaveLength(1);
        expect(collectNodes(doc1, (n) => n.type === 'excerpt')).toHaveLength(1);
        expect(collectNodes(doc1, (n) => n.type === 'excerptInclude')).toHaveLength(1);
        expect(collectNodes(doc1, (n) => n.type === 'contentByLabel')).toHaveLength(1);
        expect(collectNodes(doc1, (n) => n.type === 'pagePropertiesReport')).toHaveLength(1);
        expect(collectNodes(doc1, (n) => n.type === 'inlineTasksReport')).toHaveLength(1);
        expect(collectNodes(doc1, (n) => n.type === 'dateInline')).toHaveLength(1);
        expect(collectNodes(doc1, (n) => n.type === 'anchor')).toHaveLength(1);
    });
});

describe('URL safety and XSS blocking', () => {
    it.each([
        'javascript:alert(1)',
        'JAVASCRIPT:alert(1)',
        '  javascript:alert(1)  ',
        'vbscript:msgbox(1)',
        'data:text/html,<script>alert(1)</script>',
        '//evil.com/phish',
        'https://evil.com/\nnewline',
        '',
    ])('isSafeUrl rejects unsafe URL %s', (unsafeUrl) => {
        expect(isSafeUrl(unsafeUrl)).toBe(false);
    });

    it.each(['https://example.com/docs', 'http://localhost:8000/page', '/docs/42', '#heading-1'])(
        'isSafeUrl allows safe URL %s',
        (safeUrl) => {
            expect(isSafeUrl(safeUrl)).toBe(true);
        },
    );

    it('markdownToTipTap blocks unsafe URLs in links, images, and directives', () => {
        const unsafeUrls = [
            'javascript:alert(1)',
            'vbscript:msgbox(1)',
            'data:text/html,<script>1</script>',
            '//evil.com',
        ];

        for (const url of unsafeUrls) {
            const md = [
                `[Click me](${url})`,
                '',
                `![Alt](${url})`,
                '',
                `<!-- smartlink:${JSON.stringify({ url, title: 'Bad' })} -->`,
                '',
                `<!-- media:${JSON.stringify({ src: url, filename: 'bad.mp4' })} -->`,
            ].join('\n');

            const doc = markdownToTipTap(md) as unknown as TipTapNode;
            const linkTexts = collectNodes(doc, (n) => (n.marks ?? []).some((m) => m.type === 'link'));
            const images = collectNodes(doc, (n) => n.type === 'image');
            const smartLinks = collectNodes(doc, (n) => n.type === 'smartLink');
            const mediaEmbeds = collectNodes(doc, (n) => n.type === 'mediaEmbed');

            expect(linkTexts).toHaveLength(0);
            expect(images).toHaveLength(0);
            expect(smartLinks).toHaveLength(0);
            expect(mediaEmbeds).toHaveLength(0);
        }
    });
});

describe('markdownToTipTap performance', () => {
    it('parses a complex Markdown block in well under 100ms', () => {
        const complexBlock = [
            '# System Design',
            '## Data Flow',
            '### Edge Cases',
            '',
            '| Service | Protocol | SLA |',
            '| --- | --- | --- |',
            '| Auth | gRPC | 99.99% |',
            '| Docs | HTTP/2 | 99.95% |',
            '',
            '```rust',
            'pub fn parse_fast(input: &str) -> usize {',
            '    input.lines().count()',
            '}',
            '```',
            '',
            '> [!WARNING]',
            '> Keep p95 parse latency under budget.',
            '',
            '- [ ] Benchmark parser',
            '- [x] Verify round-trip fidelity',
        ].join('\n');

        // Warm up JIT before timing
        markdownToTipTap(complexBlock);

        const start = performance.now();
        const doc = markdownToTipTap(complexBlock);
        const md = tipTapToMarkdown(doc);
        const elapsedMs = performance.now() - start;

        expect(md).toContain('# System Design');
        expect(elapsedMs).toBeLessThan(100);
    });
});

describe('tipTapSliceToMarkdown and htmlFragmentToMarkdown', () => {
    it('tipTapSliceToMarkdown produces clean GFM Markdown for callout + issueEmbed + table', () => {
        const calloutNode = sliceSchema.node(
            'callout',
            { tone: 'warning', icon: '⚠️' },
            sliceSchema.node('paragraph', null, sliceSchema.text('Check migration order')),
        );
        const issueParagraph = sliceSchema.node('paragraph', null, [
            sliceSchema.text('Related: '),
            sliceSchema.node('issueEmbed', { issue_id: 12, issue_key: 'KEY-12' }),
        ]);
        const tableNode = sliceSchema.node('table', null, [
            sliceSchema.node('tableRow', null, [
                sliceSchema.node('tableHeader', null, sliceSchema.node('paragraph', null, sliceSchema.text('Key'))),
                sliceSchema.node('tableHeader', null, sliceSchema.node('paragraph', null, sliceSchema.text('Owner'))),
            ]),
            sliceSchema.node('tableRow', null, [
                sliceSchema.node('tableCell', null, sliceSchema.node('paragraph', null, sliceSchema.text('KEY-12'))),
                sliceSchema.node('tableCell', null, sliceSchema.node('paragraph', null, sliceSchema.text('Alice'))),
            ]),
        ]);

        const slice = new Slice(Fragment.from([calloutNode, issueParagraph, tableNode]), 0, 0);
        const markdown = tipTapSliceToMarkdown(slice);

        expect(markdown).toBe(
            [
                '> [!WARNING]',
                '> Check migration order',
                '',
                'Related: KEY-12',
                '',
                '| Key | Owner |',
                '| --- | --- |',
                '| KEY-12 | Alice |',
            ].join('\n'),
        );
    });

    it.each([
        ['tocBlock', () => sliceSchema.node('tocBlock'), '[[toc]]'],
        ['mathBlock', () => sliceSchema.node('mathBlock', { latex: 'E = mc^2' }), '$$\nE = mc^2\n$$'],
        [
            'smartLink',
            () => sliceSchema.node('smartLink', { url: 'https://example.com/spec', title: 'Design Spec' }),
            '[Design Spec](https://example.com/spec)',
        ],
        [
            'mediaEmbed',
            () => sliceSchema.node('mediaEmbed', { src: '/files/demo.pdf', kind: 'file', filename: 'demo.pdf' }),
            '[demo.pdf](/files/demo.pdf)',
        ],
        ['horizontalRule', () => sliceSchema.node('horizontalRule'), '---'],
    ])(
        'tipTapSliceToMarkdown serializes standalone block-level leaf node %s into non-empty clean GFM Markdown',
        (_name, buildNode, expected) => {
            const slice = new Slice(Fragment.from([buildNode()]), 0, 0);
            const markdown = tipTapSliceToMarkdown(slice);

            expect(markdown).toBe(expected);
            expect(markdown.trim().length).toBeGreaterThan(0);
        },
    );

    it('tipTapSliceToMarkdown serializes inline pageEmbed both standalone and inside a paragraph', () => {
        const inlineSlice = new Slice(
            Fragment.from([sliceSchema.node('pageEmbed', { page_id: 42, title: 'Architecture' })]),
            0,
            0,
        );
        expect(tipTapSliceToMarkdown(inlineSlice)).toBe('[Architecture](/docs/42)');

        const paragraphSlice = new Slice(
            Fragment.from([
                sliceSchema.node('paragraph', null, [
                    sliceSchema.text('See '),
                    sliceSchema.node('pageEmbed', { page_id: 42, title: 'Architecture' }),
                ]),
            ]),
            0,
            0,
        );
        expect(tipTapSliceToMarkdown(paragraphSlice)).toBe('See [Architecture](/docs/42)');
    });

    it('htmlFragmentToMarkdown produces clean GFM Markdown for callout + issueEmbed + table', () => {
        const body = mockEl('body', {}, [
            mockEl('div', { 'data-callout': 'true', 'data-callout-tone': 'warning' }, [
                mockEl('p', {}, [mockText('Check migration order')]),
            ]),
            mockEl('p', {}, [
                mockText('Related: '),
                mockEl('span', { 'data-issue-embed': 'true', 'data-issue-key': 'KEY-12' }, [mockText('KEY-12')]),
            ]),
            mockEl('table', {}, [
                mockEl('tr', {}, [mockEl('th', {}, [mockText('Key')]), mockEl('th', {}, [mockText('Owner')])]),
                mockEl('tr', {}, [mockEl('td', {}, [mockText('KEY-12')]), mockEl('td', {}, [mockText('Alice')])]),
            ]),
        ]);

        class StubDOMParser {
            parseFromString(_html: string, _mimeType: string) {
                return { body };
            }
        }
        vi.stubGlobal('DOMParser', StubDOMParser);

        const markdown = htmlFragmentToMarkdown(
            '<div data-callout="true" data-callout-tone="warning"><p>Check migration order</p></div>' +
                '<p>Related: <span data-issue-embed="true" data-issue-key="KEY-12">KEY-12</span></p>' +
                '<table><tr><th>Key</th><th>Owner</th></tr><tr><td>KEY-12</td><td>Alice</td></tr></table>',
        );

        expect(markdown).toBe(
            [
                '> [!WARNING]',
                '> Check migration order',
                '',
                'Related: KEY-12',
                '',
                '| Key | Owner |',
                '| --- | --- |',
                '| KEY-12 | Alice |',
            ].join('\n'),
        );
        expect(htmlFragmentToMarkdown('   ')).toBe('');
    });
});

describe('i18n parity for docs, commandPalette, and shortcuts.groups.docs', () => {
    it('keeps identical key paths and non-empty strings across en.ts and vi.ts', () => {
        const sections: Array<{ name: string; enVal: unknown; viVal: unknown }> = [
            { name: 'docs', enVal: en.docs, viVal: viDict.docs },
            { name: 'trash', enVal: en.trash, viVal: viDict.trash },
            { name: 'commandPalette', enVal: en.commandPalette, viVal: viDict.commandPalette },
            { name: 'shortcuts.groups.docs', enVal: en.shortcuts.groups.docs, viVal: viDict.shortcuts.groups.docs },
            { name: 'shortcuts', enVal: en.shortcuts, viVal: viDict.shortcuts },
        ];

        for (const section of sections) {
            const enPaths = collectKeyPaths(section.enVal);
            const viPaths = collectKeyPaths(section.viVal);
            expect(viPaths, `${section.name} key parity`).toEqual(enPaths);

            for (const leaf of collectLeafValues(section.enVal)) {
                expect(typeof leaf.value, `en.${section.name}.${leaf.path}`).toBe('string');
                expect(
                    (leaf.value as string).trim().length,
                    `en.${section.name}.${leaf.path} non-empty`,
                ).toBeGreaterThan(0);
            }
            for (const leaf of collectLeafValues(section.viVal)) {
                expect(typeof leaf.value, `vi.${section.name}.${leaf.path}`).toBe('string');
                expect(
                    (leaf.value as string).trim().length,
                    `vi.${section.name}.${leaf.path} non-empty`,
                ).toBeGreaterThan(0);
            }
        }
    });
});
