import type { Node as PmNode } from '@tiptap/pm/model';
import {
    mergeAttributes,
    Node,
    NodeViewContent,
    type NodeViewProps,
    NodeViewWrapper,
    ReactNodeViewRenderer,
} from '@tiptap/react';
import { Columns2, Columns3, Trash2 } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';

export function normalizeColumnsCount(raw: unknown): 2 | 3 {
    return Number(raw) === 3 ? 3 : 2;
}

export function layoutColumnsGridClass(columns: 2 | 3): string {
    return columns === 3 ? 'grid grid-cols-1 gap-3 md:grid-cols-3' : 'grid grid-cols-1 gap-3 md:grid-cols-2';
}

function LayoutColumnsView({ node, editor, getPos, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const columns = normalizeColumnsCount(node.attrs.columns);

    const setColumnCount = (targetCols: 2 | 3) => {
        if (!editor.isEditable || typeof getPos !== 'function') return;
        const pos = getPos();
        if (typeof pos !== 'number') return;

        const { state, view } = editor;
        const currentNode = state.doc.nodeAt(pos);
        if (!currentNode || currentNode.type.name !== 'layoutColumns') return;

        const columnType = state.schema.nodes.layoutColumn;
        const paraType = state.schema.nodes.paragraph;
        if (!columnType || !paraType) return;

        const children: PmNode[] = [];
        currentNode.forEach((child) => children.push(child));

        let nextChildren = [...children];
        if (targetCols === 3) {
            while (nextChildren.length < 3) {
                nextChildren.push(columnType.create(null, paraType.create()));
            }
            nextChildren = nextChildren.slice(0, 3);
        } else {
            if (nextChildren.length > 2) {
                const extraBlocks = nextChildren
                    .slice(2)
                    .flatMap((col) => {
                        const blocks: PmNode[] = [];
                        col.forEach((b) => blocks.push(b));
                        return blocks;
                    })
                    .filter((b) => !(b.type.name === 'paragraph' && b.content.size === 0));

                if (extraBlocks.length > 0) {
                    const col2 = nextChildren[1];
                    const col2Blocks: PmNode[] = [];
                    col2.forEach((b) => col2Blocks.push(b));
                    const merged =
                        col2Blocks.length === 1 &&
                        col2Blocks[0].type.name === 'paragraph' &&
                        col2Blocks[0].content.size === 0
                            ? extraBlocks
                            : [...col2Blocks, ...extraBlocks];
                    nextChildren[1] = columnType.create(col2.attrs, merged);
                }
            }
            while (nextChildren.length < 2) {
                nextChildren.push(columnType.create(null, paraType.create()));
            }
            nextChildren = nextChildren.slice(0, 2);
        }

        const updatedNode = currentNode.type.create({ ...currentNode.attrs, columns: targetCols }, nextChildren);
        const tr = state.tr.replaceWith(pos, pos + currentNode.nodeSize, updatedNode);
        view.dispatch(tr);
    };

    return (
        <NodeViewWrapper
            data-testid="doc-layout-columns"
            data-columns={columns}
            className="group/cols relative my-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/40 p-2.5"
        >
            {editor.isEditable && (
                <div
                    contentEditable={false}
                    className="mb-2 flex items-center justify-end gap-1 opacity-80 transition-opacity group-hover/cols:opacity-100"
                >
                    <div className="inline-flex items-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-0.5 shadow-2xs">
                        <Button
                            type="button"
                            variant={columns === 2 ? 'secondary' : 'ghost'}
                            size="sm"
                            className="h-6 gap-1 px-2 text-[11px]"
                            onClick={() => setColumnCount(2)}
                            title={t('docs.editor.cmdColumns2')}
                            data-testid="layout-cols-2"
                        >
                            <Columns2 className="h-3 w-3" />
                            <span>2</span>
                        </Button>
                        <Button
                            type="button"
                            variant={columns === 3 ? 'secondary' : 'ghost'}
                            size="sm"
                            className="h-6 gap-1 px-2 text-[11px]"
                            onClick={() => setColumnCount(3)}
                            title={t('docs.editor.cmdColumns3')}
                            data-testid="layout-cols-3"
                        >
                            <Columns3 className="h-3 w-3" />
                            <span>3</span>
                        </Button>
                    </div>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                        onClick={deleteNode}
                        aria-label={t('docs.editor.blockMenu.deleteBlock')}
                    >
                        <Trash2 className="h-3 w-3" />
                    </Button>
                </div>
            )}

            <NodeViewContent className={layoutColumnsGridClass(columns)} />
        </NodeViewWrapper>
    );
}

export const LayoutColumnNode = Node.create({
    name: 'layoutColumn',
    content: 'block+',
    isolating: true,
    defining: true,

    parseHTML() {
        return [{ tag: 'div.layout-column' }, { tag: 'div[data-layout-column]' }];
    },

    renderHTML({ HTMLAttributes }) {
        return [
            'div',
            mergeAttributes(
                {
                    'data-layout-column': 'true',
                    class: 'layout-column min-w-0 rounded-md border border-dashed border-[var(--border-subtle)] bg-[var(--bg-canvas)]/70 p-2.5',
                },
                HTMLAttributes,
            ),
            0,
        ];
    },
});

export const LayoutColumnsNode = Node.create({
    name: 'layoutColumns',
    group: 'block',
    content: 'layoutColumn{2,3}',
    defining: true,
    isolating: true,
    draggable: true,

    addAttributes() {
        return {
            columns: {
                default: 2,
                parseHTML: (element) => normalizeColumnsCount(element.getAttribute('data-columns')),
                renderHTML: (attributes) => ({ 'data-columns': normalizeColumnsCount(attributes.columns) }),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div.layout-columns' }, { tag: 'div[data-layout-columns]' }];
    },

    renderHTML({ HTMLAttributes, node }) {
        const cols = normalizeColumnsCount(node.attrs.columns);
        return [
            'div',
            mergeAttributes(
                {
                    'data-layout-columns': 'true',
                    'data-columns': cols,
                    class: `layout-columns ${layoutColumnsGridClass(cols)}`,
                },
                HTMLAttributes,
            ),
            0,
        ];
    },

    addNodeView() {
        return ReactNodeViewRenderer(LayoutColumnsView);
    },
});
