import { Extension, InputRule } from '@tiptap/react';
import { TextSelection } from '@tiptap/pm/state';
import { CALLOUT_DEFAULT_ICONS, type CalloutTone } from './CalloutNode';

function mapDirectiveToTone(directive: string): CalloutTone {
    switch (directive.toUpperCase()) {
        case 'WARNING':
            return 'warning';
        case 'TIP':
        case 'SUCCESS':
            return 'success';
        case 'CAUTION':
        case 'DANGER':
            return 'danger';
        case 'NEUTRAL':
            return 'neutral';
        default:
            return 'info';
    }
}

function splitMarkdownTableCells(line: string): string[] {
    const trimmed = line.trim();
    const inner = trimmed.slice(1, trimmed.endsWith('|') ? -1 : trimmed.length);
    return inner.split('|').map((cell) => cell.trim());
}

export const MarkdownInputRules = Extension.create({
    name: 'markdownInputRules',

    addInputRules() {
        return [
            // > [!NOTE]  at start of paragraph
            new InputRule({
                find: /^>\s*\[!(NOTE|INFO|TIP|WARNING|CAUTION|DANGER|SUCCESS|NEUTRAL)\]\s$/i,
                handler: ({ state, range, match }) => {
                    const calloutType = state.schema.nodes.callout;
                    const paraType = state.schema.nodes.paragraph;
                    if (!calloutType || !paraType) return;
                    const $from = state.doc.resolve(range.from);
                    if ($from.parent.type.name !== 'paragraph') return;
                    const tone = mapDirectiveToTone(match[1]);
                    const node = calloutType.create({ tone, icon: CALLOUT_DEFAULT_ICONS[tone] }, paraType.create());
                    const blockStart = $from.before($from.depth);
                    const blockEnd = $from.after($from.depth);
                    state.tr.replaceWith(blockStart, blockEnd, node);
                    state.tr.setSelection(TextSelection.create(state.tr.doc, blockStart + 2));
                },
            }),

            // [!NOTE]  inside a blockquote already created by `> `
            new InputRule({
                find: /^\[!(NOTE|INFO|TIP|WARNING|CAUTION|DANGER|SUCCESS|NEUTRAL)\]\s$/i,
                handler: ({ state, range, match }) => {
                    const calloutType = state.schema.nodes.callout;
                    const paraType = state.schema.nodes.paragraph;
                    if (!calloutType || !paraType) return;
                    const $from = state.doc.resolve(range.from);
                    if ($from.depth < 2 || $from.node(-1).type.name !== 'blockquote') return;
                    const tone = mapDirectiveToTone(match[1]);
                    const node = calloutType.create({ tone, icon: CALLOUT_DEFAULT_ICONS[tone] }, paraType.create());
                    const quoteStart = $from.before($from.depth - 1);
                    const quoteEnd = $from.after($from.depth - 1);
                    state.tr.replaceWith(quoteStart, quoteEnd, node);
                    state.tr.setSelection(TextSelection.create(state.tr.doc, quoteStart + 2));
                },
            }),

            // >>>  toggle block
            new InputRule({
                find: /^>>>\s$/,
                handler: ({ state, range }) => {
                    const toggleType = state.schema.nodes.toggleBlock;
                    const paraType = state.schema.nodes.paragraph;
                    if (!toggleType || !paraType) return;
                    const $from = state.doc.resolve(range.from);
                    if ($from.parent.type.name !== 'paragraph') return;
                    const node = toggleType.create({ title: '', open: true }, paraType.create());
                    const blockStart = $from.before($from.depth);
                    const blockEnd = $from.after($from.depth);
                    state.tr.replaceWith(blockStart, blockEnd, node);
                    state.tr.setSelection(TextSelection.create(state.tr.doc, blockStart + 2));
                },
            }),

            // [[toc]]
            new InputRule({
                find: /^\[\[toc\]\]$/i,
                handler: ({ state, range }) => {
                    const tocType = state.schema.nodes.tocBlock;
                    const paraType = state.schema.nodes.paragraph;
                    if (!tocType || !paraType) return;
                    const $from = state.doc.resolve(range.from);
                    if ($from.parent.type.name !== 'paragraph') return;
                    const blockStart = $from.before($from.depth);
                    const blockEnd = $from.after($from.depth);
                    state.tr.replaceWith(blockStart, blockEnd, [tocType.create(), paraType.create()]);
                    state.tr.setSelection(TextSelection.create(state.tr.doc, blockStart + 2));
                },
            }),

            // $$  block math
            new InputRule({
                find: /^\$\$\s$/,
                handler: ({ state, range }) => {
                    const mathBlockType = state.schema.nodes.mathBlock;
                    if (!mathBlockType) return;
                    const $from = state.doc.resolve(range.from);
                    if ($from.parent.type.name !== 'paragraph') return;
                    const blockStart = $from.before($from.depth);
                    const blockEnd = $from.after($from.depth);
                    state.tr.replaceWith(blockStart, blockEnd, mathBlockType.create({ latex: '' }));
                },
            }),

            // Inline math $...$
            new InputRule({
                find: /(?:^|\s)(\$([^$\s][^$\n]*?)\$)$/,
                handler: ({ state, range, match }) => {
                    const mathInlineType = state.schema.nodes.mathInline;
                    if (!mathInlineType) return;
                    const $from = state.doc.resolve(range.from);
                    if ($from.parent.type.name === 'codeBlock') return;
                    const full = match[1];
                    const latex = match[2].trim();
                    if (!latex) return;
                    const start = range.to - full.length;
                    state.tr.replaceWith(start, range.to, mathInlineType.create({ latex }));
                },
            }),

            // ```mermaid  mermaid diagram block
            new InputRule({
                find: /^```mermaid\s$/i,
                handler: ({ state, range }) => {
                    const $from = state.doc.resolve(range.from);
                    if ($from.parent.type.name !== 'paragraph') return;
                    const blockStart = $from.before($from.depth);
                    const blockEnd = $from.after($from.depth);
                    const mermaidType = state.schema.nodes.mermaidBlock;
                    if (mermaidType) {
                        state.tr.replaceWith(
                            blockStart,
                            blockEnd,
                            mermaidType.create({ code: '', view_mode: 'split' }),
                        );
                        return;
                    }
                    const codeBlockType = state.schema.nodes.codeBlock;
                    if (!codeBlockType) return;
                    state.tr.replaceWith(blockStart, blockEnd, codeBlockType.create({ language: 'mermaid' }));
                    state.tr.setSelection(TextSelection.create(state.tr.doc, blockStart + 1));
                },
            }),
        ];
    },

    addKeyboardShortcuts() {
        return {
            Enter: () => {
                const { state, view } = this.editor;
                const { selection } = state;
                if (!selection.empty) return false;
                const $from = selection.$from;
                const parent = $from.parent;
                if (parent.type.name !== 'paragraph') return false;
                const line = parent.textContent.trim();

                // ```mermaid + Enter
                if (/^```mermaid$/i.test(line)) {
                    const start = $from.before($from.depth);
                    const end = $from.after($from.depth);
                    const mermaidType = state.schema.nodes.mermaidBlock;
                    if (mermaidType) {
                        const tr = state.tr.replaceWith(
                            start,
                            end,
                            mermaidType.create({ code: '', view_mode: 'split' }),
                        );
                        view.dispatch(tr);
                        return true;
                    }
                    const codeBlockType = state.schema.nodes.codeBlock;
                    if (!codeBlockType) return false;
                    const tr = state.tr.replaceWith(start, end, codeBlockType.create({ language: 'mermaid' }));
                    tr.setSelection(TextSelection.create(tr.doc, start + 1));
                    view.dispatch(tr);
                    return true;
                }

                // | col1 | col2 | + Enter -> table
                if (/^\|.+\|$/.test(line) && !/^\|[\s:-]+\|$/.test(line)) {
                    const { table, tableRow, tableHeader, tableCell, paragraph } = state.schema.nodes;
                    if (!table || !tableRow || !tableHeader || !tableCell || !paragraph) return false;
                    const cells = splitMarkdownTableCells(line);
                    if (cells.length === 0) return false;

                    const headerRow = tableRow.create(
                        null,
                        cells.map((text) =>
                            tableHeader.create(null, paragraph.create(null, text ? state.schema.text(text) : null)),
                        ),
                    );
                    const bodyRow = tableRow.create(
                        null,
                        cells.map(() => tableCell.create(null, paragraph.create())),
                    );
                    const tableNode = table.create(null, [headerRow, bodyRow]);
                    const start = $from.before($from.depth);
                    const end = $from.after($from.depth);
                    const tr = state.tr.replaceWith(start, end, tableNode);
                    // Place cursor inside first body cell
                    const firstBodyCellPos = start + 1 + headerRow.nodeSize + 2;
                    tr.setSelection(TextSelection.create(tr.doc, Math.min(firstBodyCellPos, tr.doc.content.size - 1)));
                    view.dispatch(tr);
                    return true;
                }

                return false;
            },
        };
    },
});
