import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { Sigma } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from '@/i18n';

export function MathInlinePill({ latex }: { latex: string }) {
    return (
        <code
            data-testid="doc-math-inline"
            className="inline-flex items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-xs text-[var(--text-primary)]"
        >
            <Sigma className="h-3 w-3 shrink-0 text-[var(--accent-fg)]" />
            <span>{latex}</span>
        </code>
    );
}

export function MathBlockCard({ latex }: { latex: string }) {
    return (
        <div
            data-testid="doc-math-block"
            className="my-2 flex items-start gap-2.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-2.5 font-mono text-xs text-[var(--text-primary)]"
        >
            <Sigma className="mt-0.5 h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
            <pre className="m-0 flex-1 overflow-x-auto whitespace-pre-wrap bg-transparent p-0 font-mono text-xs">
                {latex}
            </pre>
        </div>
    );
}

function MathInlineView({ node, updateAttributes, editor }: NodeViewProps) {
    const { t } = useTranslation();
    const latex = String(node.attrs.latex ?? '');
    const [editing, setEditing] = useState(false);

    if (!editor.isEditable) {
        return (
            <NodeViewWrapper as="span" className="inline-block" contentEditable={false}>
                <MathInlinePill latex={latex} />
            </NodeViewWrapper>
        );
    }

    return (
        <NodeViewWrapper as="span" className="inline-block" contentEditable={false}>
            {editing ? (
                <input
                    autoFocus
                    type="text"
                    value={latex}
                    placeholder={t('docs.editor.mathPlaceholder')}
                    onChange={(e) => updateAttributes({ latex: e.target.value })}
                    onBlur={() => setEditing(false)}
                    onKeyDown={(e) => {
                        if (e.key === 'Enter' || e.key === 'Escape') {
                            e.preventDefault();
                            setEditing(false);
                        }
                    }}
                    className="w-40 rounded border border-[var(--accent-primary)] bg-[var(--bg-canvas)] px-1.5 py-0.5 font-mono text-xs text-[var(--text-primary)] outline-none"
                />
            ) : (
                <button
                    type="button"
                    onClick={() => setEditing(true)}
                    className="cursor-pointer rounded focus:outline-none focus:ring-2 focus:ring-[var(--focus-ring)]"
                    title={t('docs.editor.mathInlineLabel')}
                >
                    <MathInlinePill latex={latex || 'x'} />
                </button>
            )}
        </NodeViewWrapper>
    );
}

function MathBlockView({ node, updateAttributes, editor }: NodeViewProps) {
    const { t } = useTranslation();
    const latex = String(node.attrs.latex ?? '');

    if (!editor.isEditable) {
        return (
            <NodeViewWrapper contentEditable={false}>
                <MathBlockCard latex={latex} />
            </NodeViewWrapper>
        );
    }

    return (
        <NodeViewWrapper contentEditable={false}>
            <div
                data-testid="doc-math-block"
                className="my-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-2.5"
            >
                <div className="mb-1 flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    <Sigma className="h-3 w-3 text-[var(--accent-fg)]" />
                    <span>{t('docs.editor.mathBlockLabel')}</span>
                </div>
                <textarea
                    value={latex}
                    rows={Math.max(2, latex.split('\n').length)}
                    placeholder={t('docs.editor.mathPlaceholder')}
                    onChange={(e) => updateAttributes({ latex: e.target.value })}
                    className="w-full resize-y rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 font-mono text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-primary)]"
                />
            </div>
        </NodeViewWrapper>
    );
}

export const MathInlineNode = Node.create({
    name: 'mathInline',
    group: 'inline',
    inline: true,
    atom: true,
    selectable: true,
    addAttributes() {
        return {
            latex: {
                default: '',
                parseHTML: (element) => element.getAttribute('data-latex') ?? element.textContent ?? '',
                renderHTML: (attributes) => ({ 'data-latex': attributes.latex }),
            },
        };
    },
    parseHTML() {
        return [{ tag: 'code[data-math-inline]' }];
    },
    renderHTML({ HTMLAttributes, node }) {
        return [
            'code',
            mergeAttributes({ 'data-math-inline': 'true', class: 'math-inline' }, HTMLAttributes),
            String(node.attrs.latex ?? ''),
        ];
    },
    renderText({ node }) {
        return `$${String(node.attrs.latex ?? '')}$`;
    },
    addNodeView() {
        return ReactNodeViewRenderer(MathInlineView);
    },
});

export const MathBlockNode = Node.create({
    name: 'mathBlock',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,
    addAttributes() {
        return {
            latex: {
                default: '',
                parseHTML: (element) => element.getAttribute('data-latex') ?? element.textContent ?? '',
                renderHTML: (attributes) => ({ 'data-latex': attributes.latex }),
            },
        };
    },
    parseHTML() {
        return [{ tag: 'pre[data-math-block]' }];
    },
    renderHTML({ HTMLAttributes, node }) {
        return [
            'pre',
            mergeAttributes({ 'data-math-block': 'true', class: 'math-block' }, HTMLAttributes),
            ['code', {}, String(node.attrs.latex ?? '')],
        ];
    },
    renderText({ node }) {
        return String(node.attrs.latex ?? '');
    },
    addNodeView() {
        return ReactNodeViewRenderer(MathBlockView);
    },
});
