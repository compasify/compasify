import { Color, TextStyle } from '@tiptap/extension-text-style';
import Highlight from '@tiptap/extension-highlight';
import Image from '@tiptap/extension-image';
import Subscript from '@tiptap/extension-subscript';
import Superscript from '@tiptap/extension-superscript';
import { Table } from '@tiptap/extension-table';
import { TableCell } from '@tiptap/extension-table-cell';
import { TableHeader } from '@tiptap/extension-table-header';
import { TableRow } from '@tiptap/extension-table-row';
import TaskItem from '@tiptap/extension-task-item';
import TaskList from '@tiptap/extension-task-list';
import { EditorState, TextSelection } from '@tiptap/pm/state';
import { getSchema } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import { common, createLowlight } from 'lowlight';
import { describe, expect, it } from 'vite-plus/test';
import { AnchorNode, sanitizeAnchorSlug } from '@/components/editor/extensions/AnchorNode';
import { CalloutNode } from '@/components/editor/extensions/CalloutNode';
import { CodeBlockEnhancedNode } from '@/components/editor/extensions/CodeBlockEnhancedNode';
import { CommentHighlightMark } from '@/components/editor/extensions/CommentHighlightMark';
import { DateInlineNode } from '@/components/editor/extensions/DateInlineNode';
import {
    ContentByLabelNode,
    InlineTasksReportNode,
    PagePropertiesReportNode,
} from '@/components/editor/extensions/DynamicReportNodes';
import { ExcerptIncludeNode, ExcerptNode } from '@/components/editor/extensions/ExcerptNodes';
import { FootnoteDefinitionNode, FootnoteReferenceNode } from '@/components/editor/extensions/FootnoteNodes';
import { IssueEmbedNode } from '@/components/editor/extensions/IssueEmbedNode';
import { LayoutColumnNode, LayoutColumnsNode } from '@/components/editor/extensions/LayoutColumnsNode';
import { MathBlockNode, MathInlineNode } from '@/components/editor/extensions/MathNodes';
import { MediaEmbedNode } from '@/components/editor/extensions/MediaEmbedNode';
import { MermaidBlockNode } from '@/components/editor/extensions/MermaidBlockNode';
import { PageEmbedNode } from '@/components/editor/extensions/PageEmbedNode';
import { StatusBadgeNode } from '@/components/editor/extensions/StatusBadgeNode';
import { TabPanelNode, TabsBlockNode } from '@/components/editor/extensions/TabsBlockNode';
import { TocBlockNode } from '@/components/editor/extensions/TocBlockNode';
import { ToggleBlockNode } from '@/components/editor/extensions/ToggleBlockNode';
import { CustomMention, SmartLinkNode } from '@/components/editor/TipTapEditor';
import { isSafeAnchorId, isSafeCssColor, isValidIsoDate, markdownToTipTap } from '@/lib/markdownAst';

const lowlight = createLowlight(common);

function buildFullDocumentEditorSchema() {
    return getSchema([
        StarterKit.configure({ codeBlock: false }),
        TaskList,
        TaskItem.configure({ nested: true }),
        Table.configure({ resizable: true }),
        TableRow,
        TableHeader,
        TableCell,
        Image.configure({ inline: false, allowBase64: false }),
        CodeBlockEnhancedNode.configure({ lowlight }),
        MermaidBlockNode,
        LayoutColumnsNode,
        LayoutColumnNode,
        TabsBlockNode,
        TabPanelNode,
        SmartLinkNode,
        CalloutNode,
        ToggleBlockNode,
        TocBlockNode,
        IssueEmbedNode,
        PageEmbedNode,
        MediaEmbedNode,
        StatusBadgeNode,
        DateInlineNode,
        AnchorNode,
        ExcerptNode,
        ExcerptIncludeNode,
        ContentByLabelNode,
        PagePropertiesReportNode,
        InlineTasksReportNode,
        MathInlineNode,
        MathBlockNode,
        FootnoteReferenceNode,
        FootnoteDefinitionNode,
        TextStyle,
        Color,
        Highlight.configure({ multicolor: true }),
        Subscript,
        Superscript,
        CommentHighlightMark,
        CustomMention,
    ]);
}

describe('Full DocumentEditor Schema & Extension Boundary Probes', () => {
    it('validates all standalone technical, layout, and macro blocks emitted by markdownToTipTap against full DocumentEditor schema', () => {
        const schema = buildFullDocumentEditorSchema();
        const richMd = [
            '<!-- code:{"filename":"app.ts","show_line_numbers":true,"word_wrap":true} -->',
            '```ts',
            'export const x = 1;',
            '```',
            '',
            '```mermaid',
            'graph TD; A-->B;',
            '```',
            '',
            ':::columns{count=3}',
            ':::column',
            'Col 1',
            ':::',
            ':::column',
            'Col 2',
            ':::',
            ':::column',
            'Col 3',
            ':::',
            ':::',
            '',
            ':::tabs',
            ':::tab{title="Rust" language="rust"}',
            '```rust',
            'fn main() {}',
            '```',
            ':::',
            ':::tab{title="TypeScript" language="ts"}',
            'Plain tab',
            ':::',
            ':::',
            '',
            ':::excerpt{name="lead" hidden=false}',
            'Excerpt with <!-- date:2026-12-20 --> and <!-- anchor:top-1 --> and <span style="color:#0C66E4">blue</span> <mark data-color="#FFF0B3">hi</mark> <sub>2</sub> <sup>3</sup>.',
            ':::',
            '',
            '[[excerpt-include:42|lead]]',
            '',
            '<!-- macro:content-by-label {"labels":["rfc"],"scope":"space","limit":10,"show_excerpt":true} -->',
            '',
            '<!-- macro:page-properties-report {"labels":["rfc"],"columns":["owner"],"limit":15} -->',
            '',
            '<!-- macro:inline-tasks-report {"scope":"mine","status":"pending","limit":25} -->',
        ].join('\n');

        const docJson = markdownToTipTap(richMd);
        const pmDoc = schema.nodeFromJSON(docJson);
        expect(() => pmDoc.check()).not.toThrow();
    });

    it('reproduces schema violation when inline [[excerpt-include:42|lead]] inside a paragraph is parsed by markdownToTipTap', () => {
        const schema = buildFullDocumentEditorSchema();
        const inlineExcerptMd = 'Summary: [[excerpt-include:42|lead]]';
        const docJson = markdownToTipTap(inlineExcerptMd);
        const pmDoc = schema.nodeFromJSON(docJson);
        expect(() => pmDoc.check()).not.toThrow();
    });

    it('DateInlineNode // suggestion trigger ignores http://, https://, word//word, and codeBlock contexts', () => {
        const schema = buildFullDocumentEditorSchema();
        const addPlugins = DateInlineNode.config.addProseMirrorPlugins;
        expect(addPlugins).toBeDefined();
        const plugins = addPlugins!.call({
            name: 'dateInline',
            options: {},
            storage: {},
            parent: undefined,
            editor: { isEditable: true, view: { composing: false } } as never,
            type: schema.nodes.dateInline,
        });
        expect(plugins).toHaveLength(1);
        const datePlugin = plugins[0];

        const makeStateAtEnd = (docJson: Record<string, unknown>) => {
            const doc = schema.nodeFromJSON(docJson);
            const endPos = doc.content.size - 1;
            return EditorState.create({
                doc,
                selection: TextSelection.create(doc, endPos),
                plugins: [datePlugin],
            });
        };

        // Simulate plugin.props.handleTextInput / state evaluation via EditorState apply
        const runTrigger = (docJson: Record<string, unknown>, insertText?: string) => {
            let state = makeStateAtEnd(docJson);
            if (insertText) {
                state = state.apply(state.tr.insertText(insertText));
            }
            return datePlugin.getState(state) as { active?: boolean; query?: string } | undefined;
        };

        // Typing '/' after 'https:/' or 'http:/' must NOT activate suggestion
        expect(
            runTrigger(
                { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'https:/' }] }] },
                '/',
            )?.active,
        ).toBeFalsy();
        expect(
            runTrigger(
                { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'http:/' }] }] },
                '/',
            )?.active,
        ).toBeFalsy();
        // Typing '/' after 'foo/' must NOT activate suggestion
        expect(
            runTrigger(
                { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'foo/' }] }] },
                '/',
            )?.active,
        ).toBeFalsy();
        // Typing '/' inside codeBlock must NOT activate suggestion
        expect(
            runTrigger({ type: 'doc', content: [{ type: 'codeBlock', content: [{ type: 'text', text: '/' }] }] }, '/')
                ?.active,
        ).toBeFalsy();
        // Typing '/' after '/' at start of paragraph SHOULD activate suggestion
        expect(
            runTrigger({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: '/' }] }] }, '/')
                ?.active,
        ).toBe(true);
        // Typing '/' after 'due /' (preceded by whitespace) SHOULD activate suggestion
        expect(
            runTrigger(
                { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'due /' }] }] },
                '/',
            )?.active,
        ).toBe(true);
    });

    it('validates CSS colors, anchor slugs, and ISO date boundaries', () => {
        expect(isSafeCssColor('#0C66E4')).toBe(true);
        expect(isSafeCssColor('var(--accent-fg)')).toBe(true);
        expect(isSafeCssColor('expression(alert(1))')).toBe(false);
        expect(isSafeCssColor('url(javascript:alert(1))')).toBe(false);
        expect(isSafeCssColor('rgb(255,0,0)')).toBe(false);

        expect(isSafeAnchorId('sec_1-ok')).toBe(true);
        expect(isSafeAnchorId('../evil')).toBe(false);
        expect(isSafeAnchorId('a'.repeat(65))).toBe(false);
        expect(sanitizeAnchorSlug('  ../Bad Anchor!  ')).toBe('bad-anchor');
        expect(sanitizeAnchorSlug('!!!')).toBe('section');

        expect(isValidIsoDate('2026-12-20')).toBe(true);
        expect(isValidIsoDate('2026-13-01')).toBe(false);
        expect(isValidIsoDate('2026-00-10')).toBe(false);
    });
});
