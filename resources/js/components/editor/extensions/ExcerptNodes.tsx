import { Link } from '@inertiajs/react';
import {
    mergeAttributes,
    Node,
    NodeViewContent,
    type NodeViewProps,
    NodeViewWrapper,
    ReactNodeViewRenderer,
} from '@tiptap/react';
import { BookOpenCheck, Eye, EyeOff, Lock, RefreshCw, Settings2, Trash2 } from 'lucide-react';
import { type ReactNode, useCallback, useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import { isSafeAnchorId, isSafeCssColor, isSafeUrl, type TipTapNode } from '@/lib/markdownAst';
import type { ExcerptPayload, PageSearchItem } from '@/types/docs';
import { AnchorBadge } from './AnchorNode';
import { CALLOUT_DEFAULT_ICONS, normalizeTone } from './CalloutNode';
import { DateInlinePill } from './DateInlineNode';
import { FootnoteDefinitionCard, FootnoteReferencePill } from './FootnoteNodes';
import { layoutColumnsGridClass, normalizeColumnsCount } from './LayoutColumnsNode';
import { MathBlockCard, MathInlinePill } from './MathNodes';
import { MediaEmbedBlock } from './MediaEmbedNode';
import { RenderedDrawioBlock } from '@/components/docs/DrawioDiagram';
import { MermaidDiagramView } from './MermaidBlockNode';
import { normalizeBadgeColor, StatusBadgePill } from './StatusBadgeNode';
import { DocPageIcon } from '@/components/icons/DocsIcons';

function ExcerptTabsCard({
    panels,
    initialActive,
}: {
    panels: { title: string; language: string | null; content: ReactNode }[];
    initialActive: number;
}) {
    const [active, setActive] = useState(() => Math.max(0, Math.min(Math.max(0, panels.length - 1), initialActive)));
    if (panels.length === 0) return null;
    const current = panels[active] ?? panels[0];
    return (
        <div className="my-2 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)]">
            <div className="flex flex-wrap items-center gap-1 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 pt-1.5">
                {panels.map((panel, i) => (
                    <button
                        key={i}
                        type="button"
                        onClick={() => setActive(i)}
                        className={`inline-flex cursor-pointer items-center gap-1.5 rounded-t-md border-b-2 px-2.5 py-1 text-xs font-medium ${
                            i === active
                                ? 'border-[var(--accent-primary)] bg-[var(--bg-canvas)] text-[var(--accent-fg)]'
                                : 'border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        <span>{panel.title}</span>
                        {panel.language && (
                            <span className="rounded bg-[var(--bg-subtle)] px-1 font-mono text-[10px] text-[var(--text-muted)]">
                                {panel.language}
                            </span>
                        )}
                    </button>
                ))}
            </div>
            <div className="p-3 [&>*:first-child]:mt-0 [&>*:last-child]:mb-0">{current.content}</div>
        </div>
    );
}

function renderExcerptAst(node: TipTapNode, idx: number): ReactNode {
    const children = (node.content ?? []).map((child, i) => renderExcerptAst(child, i));

    switch (node.type) {
        case 'doc':
            return <div className="space-y-1.5 text-sm leading-relaxed">{children}</div>;
        case 'paragraph':
            return <p key={idx}>{children.length > 0 ? children : <br />}</p>;
        case 'heading': {
            const level = Math.min(6, Math.max(1, Number(node.attrs?.level ?? 2)));
            if (level === 1)
                return (
                    <h1 key={idx} className="text-base font-bold">
                        {children}
                    </h1>
                );
            if (level === 2)
                return (
                    <h2 key={idx} className="text-sm font-bold">
                        {children}
                    </h2>
                );
            return (
                <h3 key={idx} className="text-sm font-semibold">
                    {children}
                </h3>
            );
        }
        case 'bulletList':
            return (
                <ul key={idx} className="list-disc space-y-0.5 pl-5">
                    {children}
                </ul>
            );
        case 'orderedList':
            return (
                <ol key={idx} className="list-decimal space-y-0.5 pl-5">
                    {children}
                </ol>
            );
        case 'listItem':
            return <li key={idx}>{children}</li>;
        case 'taskList':
            return (
                <ul key={idx} className="space-y-1">
                    {children}
                </ul>
            );
        case 'taskItem': {
            const checked = Boolean(node.attrs?.checked);
            return (
                <li key={idx} className="flex items-start gap-2">
                    <input type="checkbox" checked={checked} readOnly className="mt-1 accent-[var(--accent-primary)]" />
                    <div className={checked ? 'line-through text-[var(--text-muted)]' : ''}>{children}</div>
                </li>
            );
        }
        case 'blockquote':
            return (
                <blockquote
                    key={idx}
                    className="border-l-2 border-[var(--border-strong)] pl-3 italic text-[var(--text-secondary)]"
                >
                    {children}
                </blockquote>
            );
        case 'codeBlock': {
            const lang = typeof node.attrs?.language === 'string' ? node.attrs.language : '';
            if (lang.toLowerCase() === 'mermaid') {
                const codeText = (node.content ?? []).map((c) => c.text ?? '').join('');
                return <MermaidDiagramView key={idx} code={codeText} />;
            }
            return (
                <pre key={idx} className="overflow-x-auto rounded bg-[var(--bg-subtle)] p-2.5 font-mono text-xs">
                    <code>{children}</code>
                </pre>
            );
        }
        case 'drawioBlock':
            return <RenderedDrawioBlock key={idx} attrs={node.attrs} />;
        case 'mermaidBlock': {
            const code = typeof node.attrs?.code === 'string' ? node.attrs.code : '';
            return <MermaidDiagramView key={idx} code={code} />;
        }
        case 'mathInline': {
            const latex = typeof node.attrs?.latex === 'string' ? node.attrs.latex : '';
            return <MathInlinePill key={idx} latex={latex} />;
        }
        case 'mathBlock': {
            const latex = typeof node.attrs?.latex === 'string' ? node.attrs.latex : '';
            return <MathBlockCard key={idx} latex={latex} />;
        }
        case 'callout': {
            const tone = normalizeTone(node.attrs?.tone);
            const icon =
                typeof node.attrs?.icon === 'string' && node.attrs.icon ? node.attrs.icon : CALLOUT_DEFAULT_ICONS[tone];
            return (
                <div key={idx} className={`doc-callout doc-callout-${tone}`} data-callout-tone={tone}>
                    <div className="doc-callout-icon">
                        <span className="flex h-7 w-7 items-center justify-center text-base">{icon}</span>
                    </div>
                    <div className="doc-callout-body">{children}</div>
                </div>
            );
        }
        case 'toggleBlock': {
            const title = typeof node.attrs?.title === 'string' ? node.attrs.title : '';
            return (
                <details key={idx} className="doc-toggle" open={node.attrs?.open !== false}>
                    <summary className="doc-toggle-header cursor-pointer text-sm font-semibold">{title}</summary>
                    <div className="doc-toggle-body">{children}</div>
                </details>
            );
        }
        case 'layoutColumns': {
            const cols = normalizeColumnsCount(node.attrs?.columns);
            return (
                <div key={idx} className={layoutColumnsGridClass(cols)}>
                    {children}
                </div>
            );
        }
        case 'layoutColumn':
            return (
                <div key={idx} className="min-w-0 space-y-1.5">
                    {children}
                </div>
            );
        case 'tabsBlock': {
            const initialActive = Math.max(0, Number(node.attrs?.active_tab ?? 0) || 0);
            const panels = (node.content ?? [])
                .filter((c) => c.type === 'tabPanel')
                .map((panel, pIdx) => ({
                    title:
                        typeof panel.attrs?.title === 'string' && panel.attrs.title.trim() ? panel.attrs.title : 'Tab',
                    language:
                        typeof panel.attrs?.language === 'string' && panel.attrs.language ? panel.attrs.language : null,
                    content: (panel.content ?? []).map((child, cIdx) => renderExcerptAst(child, pIdx * 1000 + cIdx)),
                }));
            return <ExcerptTabsCard key={idx} panels={panels} initialActive={initialActive} />;
        }
        case 'tabPanel':
            return (
                <div key={idx} className="min-w-0 space-y-1.5">
                    {children}
                </div>
            );
        case 'image': {
            const src = typeof node.attrs?.src === 'string' ? node.attrs.src : '';
            if (!isSafeUrl(src)) return null;
            const alt = typeof node.attrs?.alt === 'string' ? node.attrs.alt : '';
            const title = typeof node.attrs?.title === 'string' ? node.attrs.title : undefined;
            return (
                <img
                    key={idx}
                    src={src}
                    alt={alt}
                    title={title}
                    className="max-h-80 rounded-md border border-[var(--border-default)]"
                />
            );
        }
        case 'mediaEmbed': {
            const src = typeof node.attrs?.src === 'string' ? node.attrs.src : '';
            if (!isSafeUrl(src)) return null;
            const kind = typeof node.attrs?.kind === 'string' ? node.attrs.kind : 'file';
            const filename = typeof node.attrs?.filename === 'string' ? node.attrs.filename : '';
            return <MediaEmbedBlock key={idx} src={src} kind={kind} filename={filename} />;
        }
        case 'anchor': {
            const id = typeof node.attrs?.id === 'string' ? node.attrs.id : '';
            return id && isSafeAnchorId(id) ? <AnchorBadge key={idx} id={id} /> : null;
        }
        case 'footnoteReference': {
            const id = typeof node.attrs?.id === 'string' ? node.attrs.id : '1';
            return <FootnoteReferencePill key={idx} id={id} />;
        }
        case 'footnoteDefinition': {
            const id = typeof node.attrs?.id === 'string' ? node.attrs.id : '1';
            return (
                <FootnoteDefinitionCard key={idx} id={id}>
                    {children}
                </FootnoteDefinitionCard>
            );
        }
        case 'horizontalRule':
            return <hr key={idx} className="my-2 border-[var(--border-default)]" />;
        case 'table':
            return (
                <div key={idx} className="overflow-x-auto">
                    <table className="w-full border-collapse border border-[var(--border-default)] text-xs">
                        <tbody>{children}</tbody>
                    </table>
                </div>
            );
        case 'tableRow':
            return <tr key={idx}>{children}</tr>;
        case 'tableHeader':
            return (
                <th
                    key={idx}
                    className="border border-[var(--border-default)] bg-[var(--bg-surface)] px-2 py-1 text-left font-semibold"
                >
                    {children}
                </th>
            );
        case 'tableCell':
            return (
                <td key={idx} className="border border-[var(--border-default)] px-2 py-1">
                    {children}
                </td>
            );
        case 'statusBadge':
            return (
                <StatusBadgePill
                    key={idx}
                    label={typeof node.attrs?.label === 'string' ? node.attrs.label : ''}
                    color={normalizeBadgeColor(node.attrs?.color)}
                />
            );
        case 'dateInline': {
            const date = typeof node.attrs?.date === 'string' ? node.attrs.date : '';
            return date ? <DateInlinePill key={idx} date={date} /> : null;
        }
        case 'mention': {
            const label =
                typeof node.attrs?.label === 'string'
                    ? node.attrs.label
                    : typeof node.attrs?.id === 'string' || typeof node.attrs?.id === 'number'
                      ? String(node.attrs.id)
                      : '';
            return (
                <span
                    key={idx}
                    className="inline-flex items-center rounded bg-[var(--accent-subtle)] px-1 py-0.5 text-xs font-medium text-[var(--accent-fg)]"
                >
                    @{label}
                </span>
            );
        }
        case 'hardBreak':
            return <br key={idx} />;
        case 'excerptInclude':
            return null;
        case 'text': {
            let content: ReactNode = node.text ?? '';
            for (const mark of node.marks ?? []) {
                if (mark.type === 'bold') content = <strong>{content}</strong>;
                else if (mark.type === 'italic') content = <em>{content}</em>;
                else if (mark.type === 'strike') content = <s>{content}</s>;
                else if (mark.type === 'underline') content = <u>{content}</u>;
                else if (mark.type === 'subscript') content = <sub>{content}</sub>;
                else if (mark.type === 'superscript') content = <sup>{content}</sup>;
                else if (mark.type === 'code') {
                    content = (
                        <code className="rounded bg-[var(--bg-subtle)] px-1 py-0.5 font-mono text-xs">{content}</code>
                    );
                } else if (mark.type === 'highlight') {
                    const c =
                        typeof mark.attrs?.color === 'string' && isSafeCssColor(mark.attrs.color)
                            ? mark.attrs.color.trim()
                            : undefined;
                    content = (
                        <mark className="rounded px-0.5" style={c ? { backgroundColor: c } : undefined}>
                            {content}
                        </mark>
                    );
                } else if (mark.type === 'textStyle') {
                    const c =
                        typeof mark.attrs?.color === 'string' && isSafeCssColor(mark.attrs.color)
                            ? mark.attrs.color.trim()
                            : undefined;
                    if (c) content = <span style={{ color: c }}>{content}</span>;
                } else if (mark.type === 'link') {
                    const href = typeof mark.attrs?.href === 'string' ? mark.attrs.href : '';
                    if (isSafeUrl(href)) {
                        content = (
                            <a
                                href={href}
                                target="_blank"
                                rel="noreferrer"
                                className="text-[var(--accent-fg)] underline"
                            >
                                {content}
                            </a>
                        );
                    }
                }
            }
            return <span key={idx}>{content}</span>;
        }
        default:
            return <div key={idx}>{children}</div>;
    }
}

function ExcerptView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const name = typeof node.attrs.name === 'string' ? node.attrs.name : '';
    const hidden = Boolean(node.attrs.hidden);

    if (!editor.isEditable && hidden) {
        return (
            <NodeViewWrapper data-testid="doc-excerpt" data-hidden="true" className="hidden">
                <NodeViewContent />
            </NodeViewWrapper>
        );
    }

    return (
        <NodeViewWrapper
            data-testid="doc-excerpt"
            data-name={name || undefined}
            data-hidden={hidden ? 'true' : 'false'}
            className={`my-3 rounded-lg border px-3.5 py-2.5 ${
                hidden
                    ? 'border-dashed border-[var(--border-default)] bg-[var(--bg-surface)]/50 opacity-80'
                    : 'border-[var(--accent-primary)]/35 bg-[var(--accent-subtle)]/20'
            }`}
        >
            {editor.isEditable && (
                <div
                    contentEditable={false}
                    className="mb-2 flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-1.5"
                >
                    <div className="flex items-center gap-2">
                        <span className="inline-flex items-center gap-1 rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-[var(--accent-fg)]">
                            <BookOpenCheck className="h-3 w-3" />
                            {t('docs.editor.cmdExcerpt')}
                        </span>
                        <input
                            type="text"
                            value={name}
                            maxLength={80}
                            aria-label={t('docs.editor.excerptName')}
                            placeholder={`${t('docs.editor.excerptName')} (${t('common.optional')})`}
                            onChange={(e) =>
                                updateAttributes({ name: e.target.value ? e.target.value.slice(0, 80) : null })
                            }
                            className="w-40 rounded border border-transparent bg-transparent px-1.5 py-0.5 text-xs text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)] hover:border-[var(--border-subtle)] focus:border-[var(--accent-primary)] focus:bg-[var(--bg-canvas)]"
                        />
                    </div>

                    <div className="flex items-center gap-1.5">
                        <button
                            type="button"
                            onClick={() => updateAttributes({ hidden: !hidden })}
                            className="inline-flex cursor-pointer items-center gap-1 rounded px-2 py-0.5 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                            data-testid="excerpt-hidden-toggle"
                        >
                            {hidden ? <EyeOff className="h-3 w-3" /> : <Eye className="h-3 w-3" />}
                            <span>{hidden ? t('docs.editor.excerptHidden') : t('docs.editor.excerptVisible')}</span>
                        </button>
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
            )}

            {!editor.isEditable && name && (
                <div contentEditable={false} className="mb-1.5 text-[11px] font-semibold text-[var(--accent-fg)]">
                    {name}
                </div>
            )}

            <NodeViewContent className="min-w-0 [&>*:first-child]:mt-0 [&>*:last-child]:mb-0" />
        </NodeViewWrapper>
    );
}

export function ExcerptIncludeCard({
    pageId,
    excerptName,
    showPanel = true,
    headerActions,
}: {
    pageId: number | null;
    excerptName?: string | null;
    showPanel?: boolean;
    headerActions?: ReactNode;
}) {
    const { t } = useTranslation();
    const [loading, setLoading] = useState(false);
    const [payload, setPayload] = useState<ExcerptPayload | null>(null);
    const [revision, setRevision] = useState(0);

    const loadExcerpt = useCallback(async () => {
        if (!pageId) {
            setPayload(null);
            return;
        }
        setLoading(true);
        const qs = new URLSearchParams({ page_id: String(pageId) });
        if (excerptName?.trim()) qs.set('name', excerptName.trim());
        const res = await docsRequest<ExcerptPayload>('GET', `/docs/macros/excerpt?${qs.toString()}`);
        setLoading(false);
        if (res.ok && res.data) {
            setPayload(res.data);
        } else {
            setPayload({ restricted: true });
        }
    }, [pageId, excerptName]);

    useEffect(() => {
        void loadExcerpt();
    }, [loadExcerpt, revision]);

    if (!pageId) {
        return (
            <div
                data-testid="doc-excerpt-include"
                className="my-3 flex items-center justify-between gap-2 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-xs text-[var(--text-muted)]"
            >
                <span className="inline-flex items-center gap-1.5">
                    <DocPageIcon className="h-3.5 w-3.5" />
                    <span>{t('docs.editor.selectSourcePage')}</span>
                </span>
                {headerActions}
            </div>
        );
    }

    if (loading && !payload) {
        return (
            <div
                data-testid="doc-excerpt-include"
                className="my-3 flex items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-xs text-[var(--text-muted)]"
            >
                <span>{t('common.loading')}</span>
                {headerActions}
            </div>
        );
    }

    if (payload?.restricted) {
        return (
            <div
                data-testid="doc-excerpt-include"
                data-restricted="true"
                className="my-3 flex items-center justify-between gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-subtle)] px-3.5 py-2 text-xs text-[var(--text-muted)]"
            >
                <span className="inline-flex items-center gap-1.5 font-medium">
                    <Lock className="h-3.5 w-3.5 shrink-0" />
                    <span>[{t('docs.editor.excerptRestricted')}]</span>
                </span>
                {headerActions}
            </div>
        );
    }

    const containerClass = showPanel
        ? 'my-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5'
        : 'my-3';

    return (
        <div data-testid="doc-excerpt-include" data-page-id={pageId} className={containerClass}>
            {(showPanel || headerActions) && (
                <div className="mb-2 flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-1.5 text-xs">
                    <div className="flex min-w-0 items-center gap-1.5">
                        <DocPageIcon className="h-3.5 w-3.5 shrink-0" />
                        {payload?.page_url ? (
                            <Link
                                href={payload.page_url}
                                className="truncate font-semibold text-[var(--accent-fg)] hover:underline"
                            >
                                {payload.page_title || t('docs.untitled')}
                            </Link>
                        ) : (
                            <span className="truncate font-semibold text-[var(--text-primary)]">
                                {payload?.page_title || `#${pageId}`}
                            </span>
                        )}
                        {excerptName && (
                            <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                                {excerptName}
                            </span>
                        )}
                    </div>
                    <div className="flex items-center gap-1">
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-6 w-6 text-[var(--text-muted)]"
                            onClick={() => setRevision((r) => r + 1)}
                            aria-label={t('common.actions')}
                        >
                            <RefreshCw className={`h-3 w-3 ${loading ? 'animate-spin' : ''}`} />
                        </Button>
                        {headerActions}
                    </div>
                </div>
            )}

            {payload?.content_json ? (
                renderExcerptAst(payload.content_json as unknown as TipTapNode, 0)
            ) : (
                <p className="text-xs text-[var(--text-muted)]">{t('docs.editor.excerptEmpty')}</p>
            )}
        </div>
    );
}

function ExcerptIncludeView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const pageId = typeof node.attrs.page_id === 'number' && node.attrs.page_id > 0 ? node.attrs.page_id : null;
    const excerptName = typeof node.attrs.excerpt_name === 'string' ? node.attrs.excerpt_name : '';
    const showPanel = node.attrs.show_panel !== false;
    const [open, setOpen] = useState(!pageId);
    const [query, setQuery] = useState('');
    const [results, setResults] = useState<PageSearchItem[]>([]);
    const [searching, setSearching] = useState(false);

    useEffect(() => {
        if (!open || !editor.isEditable) return;
        let cancelled = false;
        setSearching(true);
        const timer = window.setTimeout(() => {
            void fetch(`/docs/page-search?q=${encodeURIComponent(query.trim())}`, {
                headers: { Accept: 'application/json' },
            })
                .then(async (res) => {
                    if (!res.ok) return [];
                    const data = (await res.json()) as { pages?: PageSearchItem[] } | PageSearchItem[];
                    return Array.isArray(data) ? data : (data.pages ?? []);
                })
                .then((list) => {
                    if (!cancelled) setResults(list.slice(0, 12));
                })
                .catch(() => {
                    if (!cancelled) setResults([]);
                })
                .finally(() => {
                    if (!cancelled) setSearching(false);
                });
        }, 120);

        return () => {
            cancelled = true;
            window.clearTimeout(timer);
        };
    }, [open, query, editor.isEditable]);

    const actions = editor.isEditable ? (
        <div className="flex items-center gap-0.5">
            <Popover open={open} onOpenChange={setOpen}>
                <PopoverTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-[var(--text-secondary)]"
                        aria-label={t('docs.editor.cmdExcerptInclude')}
                        data-testid="excerpt-include-config"
                    >
                        <Settings2 className="h-3.5 w-3.5" />
                    </Button>
                </PopoverTrigger>
                <PopoverContent align="end" className="w-80 space-y-3 p-3">
                    <div className="text-xs font-semibold text-[var(--text-primary)]">
                        {t('docs.editor.cmdExcerptInclude')}
                    </div>

                    <div className="space-y-1.5">
                        <Input
                            value={query}
                            onChange={(e) => setQuery(e.target.value)}
                            placeholder={t('docs.tree.searchPlaceholder')}
                            className="h-8 text-xs"
                        />
                        <div className="max-h-40 space-y-0.5 overflow-y-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-1">
                            {searching ? (
                                <div className="px-2 py-1.5 text-xs text-[var(--text-muted)]">
                                    {t('common.loading')}
                                </div>
                            ) : results.length === 0 ? (
                                <div className="px-2 py-1.5 text-xs text-[var(--text-muted)]">
                                    {t('common.noResults')}
                                </div>
                            ) : (
                                results.map((p) => (
                                    <button
                                        key={p.id}
                                        type="button"
                                        onClick={() => {
                                            updateAttributes({ page_id: p.id });
                                            setOpen(false);
                                        }}
                                        className={`flex w-full cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-left text-xs ${
                                            p.id === pageId
                                                ? 'bg-[var(--accent-subtle)] font-semibold text-[var(--accent-fg)]'
                                                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                                        }`}
                                    >
                                        <span className="w-4 shrink-0 text-center">
                                            {p.icon_emoji ?? <DocPageIcon className="size-4" />}
                                        </span>
                                        <span className="min-w-0 flex-1 truncate">{p.title || t('docs.untitled')}</span>
                                    </button>
                                ))
                            )}
                        </div>
                    </div>

                    <div className="space-y-1">
                        <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                            {t('docs.editor.excerptName')} ({t('common.optional')})
                        </label>
                        <Input
                            value={excerptName}
                            maxLength={80}
                            onChange={(e) =>
                                updateAttributes({
                                    excerpt_name: e.target.value ? e.target.value.slice(0, 80) : null,
                                })
                            }
                            placeholder={t('docs.editor.excerptName')}
                            className="h-7 text-xs"
                        />
                    </div>

                    <div className="flex items-center justify-between">
                        <span className="text-xs text-[var(--text-secondary)]">{t('docs.info.details')}</span>
                        <Switch
                            checked={showPanel}
                            onCheckedChange={(checked) => updateAttributes({ show_panel: checked })}
                            aria-label={t('docs.info.details')}
                        />
                    </div>
                </PopoverContent>
            </Popover>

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
    ) : null;

    return (
        <NodeViewWrapper contentEditable={false}>
            <ExcerptIncludeCard
                pageId={pageId}
                excerptName={excerptName || null}
                showPanel={showPanel}
                headerActions={actions}
            />
        </NodeViewWrapper>
    );
}

export const ExcerptNode = Node.create({
    name: 'excerpt',
    group: 'block',
    content: 'block+',
    defining: true,
    draggable: true,

    addAttributes() {
        return {
            name: {
                default: null,
                parseHTML: (element) => element.getAttribute('data-name')?.trim() || null,
                renderHTML: (attributes) =>
                    attributes.name ? { 'data-name': String(attributes.name).slice(0, 80) } : {},
            },
            hidden: {
                default: false,
                parseHTML: (element) => element.getAttribute('data-hidden') === 'true',
                renderHTML: (attributes) => ({ 'data-hidden': attributes.hidden ? 'true' : 'false' }),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div[data-excerpt]' }, { tag: 'div.doc-excerpt' }];
    },

    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-excerpt': 'true', class: 'doc-excerpt' }, HTMLAttributes), 0];
    },

    addNodeView() {
        return ReactNodeViewRenderer(ExcerptView);
    },
});

export const ExcerptIncludeNode = Node.create({
    name: 'excerptInclude',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,

    addAttributes() {
        return {
            page_id: {
                default: null,
                parseHTML: (element) => {
                    const n = Number(element.getAttribute('data-page-id'));
                    return Number.isFinite(n) && n > 0 ? n : null;
                },
                renderHTML: (attributes) => (attributes.page_id ? { 'data-page-id': attributes.page_id } : {}),
            },
            excerpt_name: {
                default: null,
                parseHTML: (element) => element.getAttribute('data-excerpt-name')?.trim() || null,
                renderHTML: (attributes) =>
                    attributes.excerpt_name
                        ? { 'data-excerpt-name': String(attributes.excerpt_name).slice(0, 80) }
                        : {},
            },
            show_panel: {
                default: true,
                parseHTML: (element) => element.getAttribute('data-show-panel') !== 'false',
                renderHTML: (attributes) => ({ 'data-show-panel': attributes.show_panel === false ? 'false' : 'true' }),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div[data-excerpt-include]' }, { tag: 'div.excerpt-include' }];
    },

    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-excerpt-include': 'true', class: 'excerpt-include' }, HTMLAttributes)];
    },

    addNodeView() {
        return ReactNodeViewRenderer(ExcerptIncludeView);
    },
});
