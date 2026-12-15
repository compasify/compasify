import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { AlertTriangle, Check, Sigma, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';

type KatexModule = typeof import('katex');

let katexLoader: Promise<KatexModule> | null = null;

function loadKatex(): Promise<KatexModule> {
    if (!katexLoader) {
        katexLoader = Promise.all([import('katex'), import('katex/dist/katex.min.css')]).then(([mod]) => {
            return (mod as unknown as { default?: KatexModule }).default ?? mod;
        });
    }
    return katexLoader;
}

function useKatexHtml(latex: string, displayMode: boolean): { html: string | null; error: string | null } {
    const [state, setState] = useState<{ html: string | null; error: string | null }>({
        html: null,
        error: null,
    });

    useEffect(() => {
        const trimmed = latex.trim();
        if (!trimmed) {
            setState({ html: null, error: null });
            return;
        }

        let cancelled = false;
        void loadKatex()
            .then((katex) => {
                if (cancelled) return;
                const rendered = katex.renderToString(trimmed, {
                    displayMode,
                    trust: false,
                    throwOnError: false,
                    strict: 'warn',
                });
                setState({ html: rendered, error: null });
            })
            .catch((err: unknown) => {
                if (cancelled) return;
                const msg = err instanceof Error ? err.message : String(err);
                setState({ html: null, error: msg });
            });

        return () => {
            cancelled = true;
        };
    }, [latex, displayMode]);

    return state;
}

export function MathInlinePill({ latex }: { latex: string }) {
    const { html, error } = useKatexHtml(latex, false);

    if (!latex.trim()) {
        return (
            <code
                data-testid="doc-math-inline"
                className="inline-flex items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-xs text-[var(--text-muted)]"
            >
                <Sigma className="h-3 w-3 shrink-0 text-[var(--accent-fg)]" />
                <span>x</span>
            </code>
        );
    }

    if (error) {
        return (
            <code
                data-testid="doc-math-inline"
                title={error}
                className="inline-flex items-center gap-1 rounded border border-red-500/30 bg-[var(--danger-bg)] px-1.5 py-0.5 font-mono text-xs text-[var(--danger-fg)]"
            >
                <AlertTriangle className="h-3 w-3 shrink-0" />
                <span>{latex}</span>
            </code>
        );
    }

    if (html) {
        return (
            <span
                data-testid="doc-math-inline"
                className="inline-flex items-center rounded px-1 py-0.5 align-baseline text-[var(--text-primary)] hover:bg-[var(--bg-subtle)]"
                // Safe: rendered by KaTeX with trust: false (no raw HTML injection)
                dangerouslySetInnerHTML={{ __html: html }}
            />
        );
    }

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
    const { t } = useTranslation();
    const { html, error } = useKatexHtml(latex, true);

    if (!latex.trim()) {
        return (
            <div
                data-testid="doc-math-block"
                className="my-2 flex items-center justify-center gap-2 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-4 text-xs text-[var(--text-muted)]"
            >
                <Sigma className="h-4 w-4 text-[var(--accent-fg)]" />
                <span>{t('docs.editor.mathPlaceholder')}</span>
            </div>
        );
    }

    if (error) {
        return (
            <div
                data-testid="doc-math-block"
                className="my-2 flex items-start gap-2.5 rounded-lg border border-red-500/30 bg-[var(--danger-bg)] px-3.5 py-2.5 text-xs text-[var(--danger-fg)]"
            >
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
                <div className="min-w-0 flex-1">
                    <p className="font-semibold">{t('docs.editor.mathBlockLabel')}</p>
                    <p className="mt-0.5 font-mono text-[11px]">{error}</p>
                </div>
            </div>
        );
    }

    if (html) {
        return (
            <div
                data-testid="doc-math-block"
                className="my-2 overflow-x-auto rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3 text-center text-[var(--text-primary)]"
                // Safe: rendered by KaTeX with trust: false (no raw HTML injection)
                dangerouslySetInnerHTML={{ __html: html }}
            />
        );
    }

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

function MathInlineView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const latex = String(node.attrs.latex ?? '');
    const [open, setOpen] = useState(false);

    if (!editor.isEditable) {
        return (
            <NodeViewWrapper as="span" className="inline-block align-baseline" contentEditable={false}>
                <MathInlinePill latex={latex} />
            </NodeViewWrapper>
        );
    }

    return (
        <NodeViewWrapper as="span" className="inline-block align-baseline" contentEditable={false}>
            <Popover open={open} onOpenChange={setOpen}>
                <PopoverTrigger asChild>
                    <button
                        type="button"
                        className="cursor-pointer rounded focus:outline-none focus:ring-2 focus:ring-[var(--focus-ring)]"
                        title={t('docs.editor.mathInlineLabel')}
                        aria-label={t('docs.editor.mathInlineLabel')}
                    >
                        <MathInlinePill latex={latex} />
                    </button>
                </PopoverTrigger>
                <PopoverContent align="start" className="w-80 space-y-2.5 p-3">
                    <div className="flex items-center justify-between gap-2">
                        <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--text-secondary)]">
                            <Sigma className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                            {t('docs.editor.mathInlineLabel')}
                        </span>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-6 w-6 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                            onClick={() => {
                                setOpen(false);
                                deleteNode();
                            }}
                            aria-label={t('common.delete')}
                        >
                            <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                    </div>
                    <div className="flex items-center gap-1.5">
                        <Input
                            autoFocus
                            value={latex}
                            maxLength={4096}
                            placeholder={t('docs.editor.mathPlaceholder')}
                            onChange={(e) => updateAttributes({ latex: e.target.value })}
                            onKeyDown={(e) => {
                                if (e.key === 'Enter' || e.key === 'Escape') {
                                    e.preventDefault();
                                    setOpen(false);
                                }
                            }}
                            className="h-8 font-mono text-xs"
                        />
                        <Button
                            type="button"
                            variant="secondary"
                            size="icon"
                            className="h-8 w-8 shrink-0"
                            onClick={() => setOpen(false)}
                            aria-label={t('common.close')}
                        >
                            <Check className="h-3.5 w-3.5" />
                        </Button>
                    </div>
                    <div className="min-h-[2.25rem] rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-center">
                        <MathInlinePill latex={latex} />
                    </div>
                </PopoverContent>
            </Popover>
        </NodeViewWrapper>
    );
}

function MathBlockView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const latex = String(node.attrs.latex ?? '');
    const [editing, setEditing] = useState(!latex.trim());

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
                className="my-2.5 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
            >
                <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5">
                    <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
                        <Sigma className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                        <span>{t('docs.editor.mathBlockLabel')}</span>
                    </div>
                    <div className="flex items-center gap-1">
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-6 px-2 text-[11px]"
                            onClick={() => setEditing((v) => !v)}
                        >
                            {editing ? t('docs.editor.mermaidViewPreview') : t('common.edit')}
                        </Button>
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
                </div>

                {editing && (
                    <div className="border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5">
                        <textarea
                            value={latex}
                            rows={Math.max(2, Math.min(12, latex.split('\n').length))}
                            maxLength={16384}
                            spellCheck={false}
                            placeholder={t('docs.editor.mathPlaceholder')}
                            onChange={(e) => updateAttributes({ latex: e.target.value })}
                            className="w-full resize-y rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-primary)]"
                        />
                    </div>
                )}

                <div
                    className={editing ? 'px-3 py-1' : 'cursor-pointer px-3 py-1'}
                    onClick={() => {
                        if (!editing) setEditing(true);
                    }}
                >
                    <MathBlockCard latex={latex} />
                </div>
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
