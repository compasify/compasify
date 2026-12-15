import CodeBlockLowlight from '@tiptap/extension-code-block-lowlight';
import Image from '@tiptap/extension-image';
import { Table } from '@tiptap/extension-table';
import { TableCell } from '@tiptap/extension-table-cell';
import { TableHeader } from '@tiptap/extension-table-header';
import { TableRow } from '@tiptap/extension-table-row';
import TaskItem from '@tiptap/extension-task-item';
import TaskList from '@tiptap/extension-task-list';
import { closeHistory, history, undo } from '@tiptap/pm/history';
import { EditorState } from '@tiptap/pm/state';
import { getSchema } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import { common, createLowlight } from 'lowlight';
import { describe, expect, it } from 'vite-plus/test';
import { CalloutNode } from '@/components/editor/extensions/CalloutNode';
import { CommentHighlightMark } from '@/components/editor/extensions/CommentHighlightMark';
import { FootnoteDefinitionNode, FootnoteReferenceNode } from '@/components/editor/extensions/FootnoteNodes';
import { IssueEmbedNode } from '@/components/editor/extensions/IssueEmbedNode';
import { MathBlockNode, MathInlineNode } from '@/components/editor/extensions/MathNodes';
import { MediaEmbedNode } from '@/components/editor/extensions/MediaEmbedNode';
import { PageEmbedNode } from '@/components/editor/extensions/PageEmbedNode';
import { StatusBadgeNode } from '@/components/editor/extensions/StatusBadgeNode';
import { TocBlockNode } from '@/components/editor/extensions/TocBlockNode';
import { ToggleBlockNode } from '@/components/editor/extensions/ToggleBlockNode';
import { CustomMention, SmartLinkNode } from '@/components/editor/TipTapEditor';
import {
    isSafeUrl,
    isValidIsoDate,
    looksLikeMarkdown,
    markdownToTipTap,
    tipTapToMarkdown,
    type TipTapNode,
} from '@/lib/markdownAst';

const lowlight = createLowlight(common);

function collectNodes(node: TipTapNode, predicate: (n: TipTapNode) => boolean, out: TipTapNode[] = []): TipTapNode[] {
    if (predicate(node)) out.push(node);
    for (const child of node.content ?? []) {
        collectNodes(child, predicate, out);
    }
    return out;
}

function buildDocumentEditorSchema() {
    return getSchema([
        StarterKit.configure({ codeBlock: false }),
        TaskList,
        TaskItem.configure({ nested: true }),
        Table.configure({ resizable: true }),
        TableRow,
        TableHeader,
        TableCell,
        Image.configure({ inline: false, allowBase64: false }),
        CodeBlockLowlight.configure({ lowlight }),
        SmartLinkNode,
        CalloutNode,
        ToggleBlockNode,
        TocBlockNode,
        IssueEmbedNode,
        PageEmbedNode,
        MediaEmbedNode,
        StatusBadgeNode,
        MathInlineNode,
        MathBlockNode,
        FootnoteReferenceNode,
        FootnoteDefinitionNode,
        CommentHighlightMark,
        CustomMention,
    ]);
}

describe('Adversarial markdownAst.ts boundary, XSS & stress probes', () => {
    it('handles unclosed <details>, :::toggle, [[, $$, fenced code, and inline marks without throwing', () => {
        const unclosedInputs = [
            '<details open>\n<summary>Unclosed toggle</summary>\n\nBody text without closing tag',
            ':::toggle{title="Unclosed colon"}\nInner paragraph',
            'Paragraph with [[unclosed wiki and [[issue:KEY-12 and [[page:42|Title',
            '$$\n\\frac{1}{2} + \\sqrt{x}',
            'Inline $unclosed math and **unclosed bold and ~~unclosed strike and `unclosed code',
            '```rust\nfn main() {\n    println!("unclosed fence");',
            '<!-- status:green|Unclosed comment',
            '<!-- smartlink:{broken json} -->',
        ];

        for (const md of unclosedInputs) {
            const rawDoc = markdownToTipTap(md);
            const doc = rawDoc as unknown as TipTapNode;
            expect(doc.type).toBe('doc');
            expect(Array.isArray(doc.content)).toBe(true);
            expect((doc.content ?? []).length).toBeGreaterThan(0);
            const roundTripped = tipTapToMarkdown(rawDoc);
            expect(typeof roundTripped).toBe('string');
        }
    });

    it('survives deeply nested lists and blockquotes (2500 levels) without stack overflow', () => {
        const deepListLines = Array.from({ length: 2500 }, (_, i) => `${'  '.repeat(i)}- Level ${i}`);
        const listDoc = markdownToTipTap(deepListLines.join('\n')) as unknown as TipTapNode;
        expect(listDoc.type).toBe('doc');
        expect((listDoc.content ?? []).length).toBeGreaterThan(0);

        const deepQuote = `${'> '.repeat(2500)}Deeply quoted text`;
        const quoteDoc = markdownToTipTap(deepQuote) as unknown as TipTapNode;
        expect(quoteDoc.type).toBe('doc');
        expect((quoteDoc.content ?? []).length).toBeGreaterThan(0);
    });

    it('rejects XSS URLs including mixed-case, control characters, entity-obfuscated, and data/vbscript schemes', () => {
        const adversarialUrls = [
            'javascript:alert(1)',
            'JaVaScRiPt:alert(1)',
            'data:text/html,<script>alert(1)</script>',
            'DATA:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==',
            'vbscript:msgbox(1)',
            'java\tscript:alert(1)',
            'java\nscript:alert(1)',
            'https://example.com/\x00evil',
            'https://example.com/\x1fevil',
            'https://example.com/\x7fevil',
            '&#106;avascript:alert(1)',
            'javascript&#58;alert(1)',
            '//evil.example/steal',
        ];

        for (const url of adversarialUrls) {
            expect(isSafeUrl(url), `isSafeUrl should reject: ${JSON.stringify(url)}`).toBe(false);

            const md = `[click](${url})\n\n![img](${url})\n\n<!-- smartlink:${JSON.stringify({ url, title: 'x' })} -->`;
            const doc = markdownToTipTap(md) as unknown as TipTapNode;
            const links = collectNodes(doc, (n) => (n.marks ?? []).some((m) => m.type === 'link'));
            const imgs = collectNodes(doc, (n) => n.type === 'image');
            const smartLinks = collectNodes(doc, (n) => n.type === 'smartLink');
            expect(links).toHaveLength(0);
            expect(imgs).toHaveLength(0);
            expect(smartLinks).toHaveLength(0);
        }
    });

    it('strips unsafe icon_url / image_url from smartlink comment directive', () => {
        const md = `<!-- smartlink:${JSON.stringify({
            url: 'https://example.com/ok',
            icon_url: 'javascript:alert(1)',
            image_url: 'data:text/html,<script>alert(1)</script>',
            title: 'Example',
        })} -->`;
        const doc = markdownToTipTap(md) as unknown as TipTapNode;
        const smartLinks = collectNodes(doc, (n) => n.type === 'smartLink');
        expect(smartLinks).toHaveLength(1);
        expect(smartLinks[0].attrs?.icon_url).not.toBe('javascript:alert(1)');
        expect(smartLinks[0].attrs?.image_url).not.toBe('data:text/html,<script>alert(1)</script>');
    });

    it('handles oversized 60x60 GFM tables and large 55KB Markdown paste payloads in < 100ms', () => {
        const cols = 60;
        const rows = 60;
        const header = `| ${Array.from({ length: cols }, (_, c) => `H${c}`).join(' | ')} |`;
        const sep = `| ${Array.from({ length: cols }, () => '---').join(' | ')} |`;
        const bodyRows = Array.from(
            { length: rows },
            (_, r) => `| ${Array.from({ length: cols }, (_, c) => `R${r}C${c}`).join(' | ')} |`,
        );
        const bigTableMd = [header, sep, ...bodyRows].join('\n');

        const blockUnit = [
            '## Section Heading',
            'Paragraph with **bold**, *italic*, `code`, [[issue:KEY-42]], <!-- status:blue|Active -->, and $a^2+b^2=c^2$.',
            '> [!WARNING]',
            '> Keep latency under 100ms.',
            '- [x] Task done',
            '  - [ ] Nested subtask',
            '```ts',
            'export const ok = true;',
            '```',
        ].join('\n\n');
        const largePayload = Array.from({ length: 220 }, () => blockUnit).join('\n\n');
        expect(largePayload.length).toBeGreaterThan(50_000);

        // Warm JIT
        markdownToTipTap(bigTableMd);
        markdownToTipTap(largePayload);

        const t0 = performance.now();
        const tableDoc = markdownToTipTap(bigTableMd);
        const tableOut = tipTapToMarkdown(tableDoc);
        const tableMs = performance.now() - t0;

        expect(tableOut).toContain('| H0 |');
        expect(tableMs).toBeLessThan(100);

        const t1 = performance.now();
        expect(looksLikeMarkdown(largePayload)).toBe(true);
        const bigDoc = markdownToTipTap(largePayload);
        const bigOut = tipTapToMarkdown(bigDoc);
        const bigMs = performance.now() - t1;

        expect(bigOut).toContain('## Section Heading');
        expect(bigMs).toBeLessThan(100);
    });

    it('preserves all mixed custom nodes (callout, toggleBlock, tocBlock, issueEmbed, pageEmbed, statusBadge, mathInline, footnoteReference) across 5 round-trips', () => {
        const md = [
            '[[toc]]',
            '',
            '> [!CAUTION]',
            '> Mixed **callout** with [[issue:OPS-9]] and <!-- status:red|Blocked --> and $x_1$ and[^fn1].',
            '',
            '<details open>',
            '<summary>Mixed Toggle</summary>',
            '',
            '[[page:77|Runbook]]',
            '',
            '</details>',
            '',
            '[^fn1]: Reference detail',
        ].join('\n');

        let doc = markdownToTipTap(md);
        for (let i = 0; i < 5; i++) {
            const serialized = tipTapToMarkdown(doc);
            doc = markdownToTipTap(serialized);
        }

        const root = doc as unknown as TipTapNode;
        expect(collectNodes(root, (n) => n.type === 'tocBlock')).toHaveLength(1);
        expect(collectNodes(root, (n) => n.type === 'callout')).toHaveLength(1);
        expect(collectNodes(root, (n) => n.type === 'toggleBlock')).toHaveLength(1);
        expect(collectNodes(root, (n) => n.type === 'issueEmbed')).toHaveLength(1);
        expect(collectNodes(root, (n) => n.type === 'pageEmbed')).toHaveLength(1);
        expect(collectNodes(root, (n) => n.type === 'statusBadge')).toHaveLength(1);
        expect(collectNodes(root, (n) => n.type === 'mathInline')).toHaveLength(1);
        expect(collectNodes(root, (n) => n.type === 'footnoteReference')).toHaveLength(1);
        expect(collectNodes(root, (n) => n.type === 'footnoteDefinition')).toHaveLength(1);
    });

    it('round-trips inline [[page:42|Title]] inside a paragraph without losing pageEmbed', () => {
        const md = 'See [[page:42|Architecture]] for details.';
        const doc = markdownToTipTap(md) as unknown as TipTapNode;
        expect(collectNodes(doc, (n) => n.type === 'pageEmbed')).toHaveLength(1);
    });

    it('rejects unsafe CSS colors, invalid dates/anchors, and handles unclosed container directives safely', () => {
        const md = [
            ':::columns{count=2}',
            ':::column',
            'Unclosed column',
            '',
            ':::tabs',
            ':::tab{title="A"}',
            'Unclosed tab',
            '',
            '<!-- code:{broken json} -->',
            '<!-- macro:content-by-label {broken json} -->',
            '<!-- date:9999-99-99 -->',
            '<!-- date:2026-02-31 -->',
            '<!-- date:2026-04-31 -->',
            '<!-- date:2025-02-29 -->',
            '<!-- anchor:../evil -->',
            '<span style="color:javascript:alert(1)">bad color</span>',
            '<mark data-color="expression(alert(1))">bad highlight</mark>',
        ].join('\n');

        const doc = markdownToTipTap(md) as unknown as TipTapNode;
        expect(doc.type).toBe('doc');
        expect(collectNodes(doc, (n) => n.type === 'dateInline')).toHaveLength(0);
        expect(isValidIsoDate('2026-02-31')).toBe(false);
        expect(isValidIsoDate('2026-04-31')).toBe(false);
        expect(isValidIsoDate('2025-02-29')).toBe(false);
        expect(isValidIsoDate('1900-02-29')).toBe(false);
        expect(isValidIsoDate('2024-02-29')).toBe(true);
        expect(isValidIsoDate('2000-02-29')).toBe(true);
        expect(collectNodes(doc, (n) => n.type === 'anchor')).toHaveLength(0);

        const inlineExcerptDoc = markdownToTipTap('Summary: [[excerpt-include:42|lead]]') as unknown as TipTapNode;
        expect(inlineExcerptDoc.content?.[0].type).toBe('paragraph');
        expect(inlineExcerptDoc.content?.[1].type).toBe('excerptInclude');
        const badColors = collectNodes(doc, (n) =>
            (n.marks ?? []).some(
                (m) =>
                    (m.type === 'textStyle' || m.type === 'highlight') &&
                    typeof m.attrs?.color === 'string' &&
                    (m.attrs.color.includes('javascript') || m.attrs.color.includes('expression')),
            ),
        );
        expect(badColors).toHaveLength(0);
    });
});

describe('DocumentEditor ProseMirror Schema & Smart Paste Undo Probes', () => {
    it('DocumentEditor TipTap schema validates every node emitted by markdownToTipTap via check()', () => {
        const schema = buildDocumentEditorSchema();
        const richMd = [
            '# Title',
            '[[toc]]',
            '> [!WARNING]',
            '> Watch out [[issue:ENG-1]] <!-- status:yellow|Beta --> $x^2$ [^a]',
            '<details open>',
            '<summary>Sec</summary>',
            'Body',
            '</details>',
            '[[page:12|Linked Page]]',
            '- [x] Task',
            '| A | B |',
            '| --- | --- |',
            '| 1 | 2 |',
            '$$',
            'y = mx + b',
            '$$',
            '[^a]: Footnote body',
        ].join('\n');

        const docJson = markdownToTipTap(richMd);
        const pmDoc = schema.nodeFromJSON(docJson);
        expect(() => pmDoc.check()).not.toThrow();
    });

    it('Smart Paste 2-step transaction (tr1 + closeHistory + tr2) reverts cleanly to plain text on single undo()', () => {
        const schema = buildDocumentEditorSchema();
        const initialDoc = schema.nodeFromJSON({ type: 'doc', content: [{ type: 'paragraph' }] });
        let state = EditorState.create({
            doc: initialDoc,
            schema,
            plugins: [history()],
        });

        const rawPlain = '# Pasted Heading\n\n- [x] Done';
        const lines = rawPlain.split(/\r?\n/);
        const paraType = schema.nodes.paragraph;
        const $from = state.doc.resolve(1);
        const replaceStart = $from.before($from.depth);
        const replaceEnd = $from.after($from.depth);

        const tr1 = state.tr.replaceWith(
            replaceStart,
            replaceEnd,
            lines.map((line) => paraType.create(null, line ? schema.text(line) : null)),
        );
        const insertedFrom = tr1.mapping.maps[0].map(replaceStart, -1);
        const insertedTo = tr1.mapping.maps[0].map(replaceEnd, 1);
        state = state.apply(tr1);
        state = state.apply(closeHistory(state.tr));

        const parsedDoc = markdownToTipTap(rawPlain) as unknown as TipTapNode;
        const pmNodes = (parsedDoc.content ?? []).map((n) => schema.nodeFromJSON(n));
        const tr2 = state.tr.replaceWith(insertedFrom, Math.min(insertedTo, state.doc.content.size), pmNodes);
        state = state.apply(tr2);

        expect(state.doc.child(0).type.name).toBe('heading');
        expect(state.doc.child(1).type.name).toBe('taskList');

        undo(state, (tr) => {
            state = state.apply(tr);
        });
        expect(state.doc.child(0).type.name).toBe('paragraph');
        expect(state.doc.child(0).textContent).toBe('# Pasted Heading');
        expect(state.doc.child(2).textContent).toBe('- [x] Done');
    });

    it('checks whether DocumentEditor schema check() passes for inline pageEmbed emitted by server tiptap::markdown_to_doc', () => {
        const schema = buildDocumentEditorSchema();
        // Server tiptap::markdown_to_doc produces inline pageEmbed inside paragraph for `See [[page:42|Runbook]]`
        const serverInlinePageEmbedDoc = {
            type: 'doc',
            content: [
                {
                    type: 'paragraph',
                    content: [
                        { type: 'text', text: 'See ' },
                        { type: 'pageEmbed', attrs: { page_id: 42, title: 'Runbook' } },
                    ],
                },
            ],
        };
        const pmDoc = schema.nodeFromJSON(serverInlinePageEmbedDoc);
        expect(() => pmDoc.check()).not.toThrow();
    });
});
