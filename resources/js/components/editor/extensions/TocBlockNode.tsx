import { Plugin, PluginKey } from '@tiptap/pm/state';
import { Decoration, DecorationSet } from '@tiptap/pm/view';
import {
    Extension,
    mergeAttributes,
    Node,
    type NodeViewProps,
    NodeViewWrapper,
    ReactNodeViewRenderer,
} from '@tiptap/react';
import { ListTree } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from '@/i18n';
import { type DocHeadingItem, extractHeadings, headingSlug } from '@/lib/docsApi';
import { keepIfEqual } from '@/lib/keepIfEqual';

export function scrollToHeading(id: string) {
    const el = document.getElementById(id);
    if (el) el.scrollIntoView({ behavior: 'smooth', block: 'start' });
}

function TocBlockView({ editor }: NodeViewProps) {
    const { t } = useTranslation();
    const [headings, setHeadings] = useState<DocHeadingItem[]>(() => extractHeadings(editor.getJSON()));

    useEffect(() => {
        const update = () => setHeadings((prev) => keepIfEqual(prev, extractHeadings(editor.getJSON())));
        editor.on('update', update);
        return () => {
            editor.off('update', update);
        };
    }, [editor]);

    return (
        <NodeViewWrapper className="doc-toc" data-testid="doc-toc-block">
            <div contentEditable={false}>
                <p className="doc-toc-title">
                    <ListTree className="h-3.5 w-3.5" />
                    {t('docs.editor.tableOfContents')}
                </p>
                {headings.length === 0 ? (
                    <p className="text-xs text-[var(--text-muted)]">{t('docs.outline.empty')}</p>
                ) : (
                    <ul className="space-y-0.5">
                        {headings.map((h) => (
                            <li key={h.id} style={{ paddingLeft: `${(h.level - 1) * 14}px` }}>
                                <button
                                    type="button"
                                    onClick={() => scrollToHeading(h.id)}
                                    className="cursor-pointer text-left text-sm text-[var(--accent-fg)] hover:underline"
                                >
                                    {h.text}
                                </button>
                            </li>
                        ))}
                    </ul>
                )}
            </div>
        </NodeViewWrapper>
    );
}

export const TocBlockNode = Node.create({
    name: 'tocBlock',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,
    parseHTML() {
        return [{ tag: 'div[data-toc-block]' }];
    },
    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-toc-block': 'true' }, HTMLAttributes)];
    },
    addNodeView() {
        return ReactNodeViewRenderer(TocBlockView);
    },
});

const headingIdsKey = new PluginKey('docHeadingIds');

export const HeadingIdsExtension = Extension.create({
    name: 'docHeadingIds',
    addProseMirrorPlugins() {
        return [
            new Plugin({
                key: headingIdsKey,
                props: {
                    decorations(state) {
                        const decorations: Decoration[] = [];
                        const used = new Map<string, number>();
                        state.doc.descendants((node, pos) => {
                            if (node.type.name !== 'heading') return true;
                            const level = Number(node.attrs.level ?? 1);
                            const text = node.textContent;
                            if (level >= 1 && level <= 3 && text.trim()) {
                                const base = headingSlug(text);
                                const count = (used.get(base) ?? 0) + 1;
                                used.set(base, count);
                                const id = count === 1 ? base : `${base}-${count}`;
                                decorations.push(
                                    Decoration.node(pos, pos + node.nodeSize, { id, 'data-heading-id': id }),
                                );
                            }
                            return false;
                        });
                        return DecorationSet.create(state.doc, decorations);
                    },
                },
            }),
        ];
    },
});
