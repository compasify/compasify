import {
    mergeAttributes,
    Node,
    NodeViewContent,
    type NodeViewProps,
    NodeViewWrapper,
    ReactNodeViewRenderer,
} from '@tiptap/react';
import { CornerUpLeft, Trash2 } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';

function sanitizeFootnoteId(raw: string): string {
    const clean = raw.replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 64);
    return clean || '1';
}

function jumpAndFlash(targetId: string) {
    if (typeof document === 'undefined') return;
    const el = document.getElementById(targetId);
    if (!el) return;
    el.scrollIntoView({ behavior: 'smooth', block: 'center' });
    el.classList.add('ring-2', 'ring-[var(--focus-ring)]', 'ring-offset-1', 'transition-shadow');
    window.setTimeout(() => {
        el.classList.remove('ring-2', 'ring-[var(--focus-ring)]', 'ring-offset-1');
    }, 1400);
}

export function FootnoteReferencePill({ id }: { id: string }) {
    return (
        <sup
            id={`fnref-${id}`}
            data-testid="doc-footnote-ref"
            className="mx-0.5 scroll-mt-24 rounded text-[11px] font-semibold text-[var(--accent-fg)]"
        >
            <a
                href={`#fn-${id}`}
                onClick={(e) => {
                    e.preventDefault();
                    jumpAndFlash(`fn-${id}`);
                }}
                className="no-underline hover:underline"
            >
                [{id}]
            </a>
        </sup>
    );
}

export function FootnoteDefinitionCard({ id, children }: { id: string; children: ReactNode }) {
    const { t } = useTranslation();
    return (
        <div
            id={`fn-${id}`}
            data-testid="doc-footnote-def"
            className="my-1.5 flex scroll-mt-24 items-start gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs transition-shadow"
        >
            <span className="mt-0.5 shrink-0 rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--accent-fg)]">
                [{id}]
            </span>
            <div className="min-w-0 flex-1">{children}</div>
            <button
                type="button"
                onClick={() => jumpAndFlash(`fnref-${id}`)}
                title={t('docs.editor.footnoteLabel')}
                aria-label={`${t('docs.editor.footnoteLabel')} ${id}`}
                className="mt-0.5 inline-flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--accent-fg)]"
            >
                <CornerUpLeft className="h-3 w-3" />
            </button>
        </div>
    );
}

function FootnoteReferenceView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const id = String(node.attrs.id ?? '1');
    const [open, setOpen] = useState(false);
    const [draftId, setDraftId] = useState(id);

    if (!editor.isEditable) {
        return (
            <NodeViewWrapper as="span" className="inline" contentEditable={false}>
                <FootnoteReferencePill id={id} />
            </NodeViewWrapper>
        );
    }

    return (
        <NodeViewWrapper as="span" className="inline" contentEditable={false}>
            <Popover
                open={open}
                onOpenChange={(next) => {
                    setOpen(next);
                    if (next) setDraftId(id);
                }}
            >
                <PopoverTrigger asChild>
                    <sup
                        id={`fnref-${id}`}
                        data-testid="doc-footnote-ref"
                        className="mx-0.5 scroll-mt-24 cursor-pointer rounded px-0.5 text-[11px] font-semibold text-[var(--accent-fg)] hover:bg-[var(--accent-subtle)]"
                        title={t('docs.editor.footnoteLabel')}
                    >
                        [{id}]
                    </sup>
                </PopoverTrigger>
                <PopoverContent align="start" className="w-60 space-y-2 p-2.5">
                    <div className="flex items-center justify-between">
                        <span className="text-xs font-semibold text-[var(--text-secondary)]">
                            {t('docs.editor.footnoteLabel')}
                        </span>
                        <div className="flex items-center gap-1">
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="h-6 px-1.5 text-[11px] text-[var(--accent-fg)]"
                                onClick={() => {
                                    setOpen(false);
                                    jumpAndFlash(`fn-${id}`);
                                }}
                            >
                                #fn-{id}
                            </Button>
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
                                <Trash2 className="h-3 w-3" />
                            </Button>
                        </div>
                    </div>
                    <Input
                        autoFocus
                        value={draftId}
                        maxLength={64}
                        onChange={(e) => {
                            const next = e.target.value;
                            setDraftId(next);
                            const sanitized = next.replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 64);
                            if (sanitized) updateAttributes({ id: sanitized });
                        }}
                        onBlur={() => {
                            const clean = sanitizeFootnoteId(draftId);
                            setDraftId(clean);
                            updateAttributes({ id: clean });
                        }}
                        onKeyDown={(e) => {
                            if (e.key === 'Enter' || e.key === 'Escape') {
                                e.preventDefault();
                                const clean = sanitizeFootnoteId(draftId);
                                updateAttributes({ id: clean });
                                setOpen(false);
                            }
                        }}
                        className="h-7 font-mono text-xs"
                    />
                </PopoverContent>
            </Popover>
        </NodeViewWrapper>
    );
}

function FootnoteDefinitionView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const id = String(node.attrs.id ?? '1');
    return (
        <NodeViewWrapper
            id={`fn-${id}`}
            data-testid="doc-footnote-def"
            className="my-1.5 flex scroll-mt-24 items-start gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs transition-shadow"
        >
            <div contentEditable={false} className="mt-0.5 flex shrink-0 items-center gap-1">
                {editor.isEditable ? (
                    <input
                        type="text"
                        value={id}
                        maxLength={64}
                        aria-label={t('docs.editor.footnoteLabel')}
                        onChange={(e) => {
                            const clean = e.target.value.replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 64);
                            updateAttributes({ id: clean || '1' });
                        }}
                        className="w-12 rounded border border-[var(--border-default)] bg-[var(--bg-canvas)] px-1 py-0.5 text-center font-mono text-[11px] font-semibold text-[var(--accent-fg)] outline-none focus:border-[var(--accent-primary)]"
                    />
                ) : (
                    <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--accent-fg)]">
                        [{id}]
                    </span>
                )}
            </div>
            <NodeViewContent className="min-w-0 flex-1 [&>p]:m-0" />
            <div contentEditable={false} className="mt-0.5 flex shrink-0 items-center gap-0.5">
                <button
                    type="button"
                    onClick={() => jumpAndFlash(`fnref-${id}`)}
                    title={t('docs.editor.footnoteLabel')}
                    aria-label={`${t('docs.editor.footnoteLabel')} ${id}`}
                    className="inline-flex h-5 w-5 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--accent-fg)]"
                >
                    <CornerUpLeft className="h-3 w-3" />
                </button>
                {editor.isEditable && (
                    <button
                        type="button"
                        onClick={deleteNode}
                        aria-label={t('common.delete')}
                        className="inline-flex h-5 w-5 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger-fg)]"
                    >
                        <Trash2 className="h-3 w-3" />
                    </button>
                )}
            </div>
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
            mergeAttributes({ 'data-footnote-ref': 'true', id: `fnref-${id}`, class: 'footnote-ref' }, HTMLAttributes),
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
