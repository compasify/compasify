import {
    mergeAttributes,
    Node,
    NodeViewContent,
    type NodeViewProps,
    NodeViewWrapper,
    ReactNodeViewRenderer,
} from '@tiptap/react';
import { useTranslation } from '@/i18n';

export function FootnoteReferencePill({ id }: { id: string }) {
    return (
        <sup data-testid="doc-footnote-ref" className="mx-0.5 text-[11px] font-semibold text-[var(--accent-fg)]">
            <a href={`#fn-${id}`} className="no-underline hover:underline">
                [{id}]
            </a>
        </sup>
    );
}

function FootnoteReferenceView({ node }: NodeViewProps) {
    const id = String(node.attrs.id ?? '1');
    return (
        <NodeViewWrapper as="span" className="inline" contentEditable={false}>
            <FootnoteReferencePill id={id} />
        </NodeViewWrapper>
    );
}

function FootnoteDefinitionView({ node, updateAttributes, editor }: NodeViewProps) {
    const { t } = useTranslation();
    const id = String(node.attrs.id ?? '1');
    return (
        <NodeViewWrapper
            id={`fn-${id}`}
            data-testid="doc-footnote-def"
            className="my-1.5 flex items-start gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs"
        >
            <div contentEditable={false} className="mt-0.5 shrink-0">
                {editor.isEditable ? (
                    <input
                        type="text"
                        value={id}
                        maxLength={64}
                        aria-label={t('docs.editor.footnoteLabel')}
                        onChange={(e) => updateAttributes({ id: e.target.value.replace(/\s+/g, '-') })}
                        className="w-10 rounded border border-[var(--border-default)] bg-[var(--bg-canvas)] px-1 py-0.5 text-center font-mono text-[11px] font-semibold text-[var(--accent-fg)] outline-none focus:border-[var(--accent-primary)]"
                    />
                ) : (
                    <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--accent-fg)]">
                        [{id}]
                    </span>
                )}
            </div>
            <NodeViewContent className="min-w-0 flex-1" />
        </NodeViewWrapper>
    );
}

export const FootnoteReferenceNode = Node.create({
    name: 'footnoteReference',
    group: 'inline',
    inline: true,
    atom: true,
    selectable: true,
    addAttributes() {
        return {
            id: {
                default: '1',
                parseHTML: (element) =>
                    element.getAttribute('data-footnote-id') ??
                    element.textContent?.replace(/[[\]]/g, '').trim() ??
                    '1',
                renderHTML: (attributes) => ({ 'data-footnote-id': attributes.id }),
            },
        };
    },
    parseHTML() {
        return [{ tag: 'sup[data-footnote-ref]' }];
    },
    renderHTML({ HTMLAttributes, node }) {
        const id = String(node.attrs.id ?? '1');
        return [
            'sup',
            mergeAttributes({ 'data-footnote-ref': 'true', class: 'footnote-ref' }, HTMLAttributes),
            ['a', { href: `#fn-${id}` }, `[${id}]`],
        ];
    },
    renderText({ node }) {
        return `[^${String(node.attrs.id ?? '1')}]`;
    },
    addNodeView() {
        return ReactNodeViewRenderer(FootnoteReferenceView);
    },
});

export const FootnoteDefinitionNode = Node.create({
    name: 'footnoteDefinition',
    group: 'block',
    content: 'block+',
    defining: true,
    addAttributes() {
        return {
            id: {
                default: '1',
                parseHTML: (element) => element.getAttribute('data-footnote-id') ?? '1',
                renderHTML: (attributes) => ({ 'data-footnote-id': attributes.id }),
            },
        };
    },
    parseHTML() {
        return [{ tag: 'div[data-footnote-def]' }];
    },
    renderHTML({ HTMLAttributes, node }) {
        const id = String(node.attrs.id ?? '1');
        return [
            'div',
            mergeAttributes({ 'data-footnote-def': 'true', id: `fn-${id}`, class: 'footnote-def' }, HTMLAttributes),
            0,
        ];
    },
    addNodeView() {
        return ReactNodeViewRenderer(FootnoteDefinitionView);
    },
});
