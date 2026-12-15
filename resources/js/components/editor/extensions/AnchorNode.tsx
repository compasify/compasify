import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { Anchor as AnchorIcon, Check, Copy, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { isSafeAnchorId } from '@/lib/markdownAst';

export function sanitizeAnchorSlug(raw: string): string {
    const clean = raw
        .trim()
        .toLowerCase()
        .replace(/[^a-z0-9_-]+/g, '-')
        .replace(/^-+|-+$/g, '')
        .slice(0, 64);
    return isSafeAnchorId(clean) ? clean : 'section';
}

function copyAnchorUrl(id: string, successMsg: string, failMsg: string) {
    if (typeof window === 'undefined') return;
    const base = window.location.href.split('#')[0];
    const url = `${base}#${id}`;
    if (navigator.clipboard?.writeText) {
        void navigator.clipboard.writeText(url).then(
            () => toast.success(successMsg),
            () => toast.error(failMsg),
        );
    }
}

export function AnchorBadge({ id, editableMode = false }: { id: string; editableMode?: boolean }) {
    const { t } = useTranslation();
    const safeId = isSafeAnchorId(id) ? id : sanitizeAnchorSlug(id);
    const [copied, setCopied] = useState(false);

    const handleCopy = (e: React.MouseEvent) => {
        e.preventDefault();
        e.stopPropagation();
        copyAnchorUrl(safeId, t('docs.editor.anchorLinkCopied'), t('docs.editor.copyFailed'));
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1400);
    };

    return (
        <span
            id={safeId}
            data-anchor-node={safeId}
            data-testid="doc-anchor-node"
            className="inline-flex scroll-mt-24 items-center gap-1 rounded border border-[var(--border-default)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-medium text-[var(--accent-fg)] align-baseline"
        >
            <AnchorIcon className="h-3 w-3 shrink-0" />
            <span>#{safeId}</span>
            {!editableMode && (
                <button
                    type="button"
                    onClick={handleCopy}
                    title={t('docs.editor.copyAnchorLink')}
                    aria-label={t('docs.editor.copyAnchorLink')}
                    className="ml-0.5 inline-flex cursor-pointer items-center justify-center rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                >
                    {copied ? (
                        <Check className="h-2.5 w-2.5 text-[var(--success-fg)]" />
                    ) : (
                        <Copy className="h-2.5 w-2.5" />
                    )}
                </button>
            )}
        </span>
    );
}

function AnchorView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const rawId = String(node.attrs.id ?? 'section');
    const id = isSafeAnchorId(rawId) ? rawId : sanitizeAnchorSlug(rawId);
    const [open, setOpen] = useState(false);
    const [draft, setDraft] = useState(id);
    const [copied, setCopied] = useState(false);

    if (!editor.isEditable) {
        return (
            <NodeViewWrapper as="span" className="inline-block" contentEditable={false}>
                <AnchorBadge id={id} />
            </NodeViewWrapper>
        );
    }

    const commitDraft = () => {
        const next = sanitizeAnchorSlug(draft);
        setDraft(next);
        updateAttributes({ id: next });
    };

    return (
        <NodeViewWrapper as="span" className="inline-block" contentEditable={false}>
            <Popover
                open={open}
                onOpenChange={(next) => {
                    setOpen(next);
                    if (next) setDraft(id);
                }}
            >
                <PopoverTrigger asChild>
                    <button
                        type="button"
                        className="cursor-pointer rounded focus:outline-none focus:ring-2 focus:ring-[var(--focus-ring)]"
                        aria-label={t('docs.editor.cmdAnchor')}
                    >
                        <AnchorBadge id={id} editableMode />
                    </button>
                </PopoverTrigger>
                <PopoverContent align="start" className="w-72 space-y-2.5 p-3">
                    <div className="flex items-center justify-between">
                        <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--text-secondary)]">
                            <AnchorIcon className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                            {t('docs.editor.cmdAnchor')}
                        </span>
                        <div className="flex items-center gap-1">
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="h-6 gap-1 px-2 text-[11px]"
                                onClick={() => {
                                    copyAnchorUrl(id, t('docs.editor.anchorLinkCopied'), t('docs.editor.copyFailed'));
                                    setCopied(true);
                                    window.setTimeout(() => setCopied(false), 1400);
                                }}
                                data-testid="anchor-copy-link-btn"
                            >
                                {copied ? (
                                    <Check className="h-3 w-3 text-[var(--success-fg)]" />
                                ) : (
                                    <Copy className="h-3 w-3" />
                                )}
                                <span>{t('docs.editor.copyAnchorLink')}</span>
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
                                <Trash2 className="h-3.5 w-3.5" />
                            </Button>
                        </div>
                    </div>

                    <div className="flex items-center gap-1.5">
                        <span className="font-mono text-xs text-[var(--text-muted)]">#</span>
                        <Input
                            autoFocus
                            value={draft}
                            maxLength={64}
                            placeholder={t('docs.editor.anchorPlaceholder')}
                            onChange={(e) => {
                                const val = e.target.value;
                                setDraft(val);
                                const safe = val
                                    .trim()
                                    .replace(/[^A-Za-z0-9_-]/g, '-')
                                    .slice(0, 64);
                                if (isSafeAnchorId(safe)) {
                                    updateAttributes({ id: safe });
                                }
                            }}
                            onBlur={commitDraft}
                            onKeyDown={(e) => {
                                if (e.key === 'Enter' || e.key === 'Escape') {
                                    e.preventDefault();
                                    commitDraft();
                                    setOpen(false);
                                }
                            }}
                            className="h-7 font-mono text-xs"
                        />
                    </div>
                </PopoverContent>
            </Popover>
        </NodeViewWrapper>
    );
}

export const AnchorNode = Node.create({
    name: 'anchor',
    group: 'inline',
    inline: true,
    atom: true,
    selectable: true,

    addAttributes() {
        return {
            id: {
                default: 'section',
                parseHTML: (element) => {
                    const raw = element.getAttribute('data-anchor-node') ?? element.getAttribute('id') ?? 'section';
                    return isSafeAnchorId(raw) ? raw.trim() : sanitizeAnchorSlug(raw);
                },
                renderHTML: (attributes) => {
                    const id = isSafeAnchorId(String(attributes.id ?? ''))
                        ? String(attributes.id).trim()
                        : sanitizeAnchorSlug(String(attributes.id ?? ''));
                    return { id, 'data-anchor-node': id };
                },
            },
        };
    },

    parseHTML() {
        return [{ tag: 'span[data-anchor-node]' }];
    },

    renderHTML({ HTMLAttributes, node }) {
        const id = isSafeAnchorId(String(node.attrs.id ?? ''))
            ? String(node.attrs.id).trim()
            : sanitizeAnchorSlug(String(node.attrs.id ?? ''));
        return ['span', mergeAttributes({ id, 'data-anchor-node': id, class: 'doc-anchor-node' }, HTMLAttributes)];
    },

    renderText() {
        return '';
    },

    addNodeView() {
        return ReactNodeViewRenderer(AnchorView);
    },
});
