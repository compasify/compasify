import { Link } from '@inertiajs/react';
import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { CheckSquare, Lock, Plus, RefreshCw, Settings2, TableProperties, Tags, Trash2, X } from 'lucide-react';
import { type ReactNode, useCallback, useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { ContentByLabelItem, InlineTaskItem, PagePropertiesReportRow } from '@/types/docs';
import { DateInlinePill } from './DateInlineNode';
import { useDocEditorContext } from './DocEditorContext';
import { DocPageIcon } from '@/components/icons/DocsIcons';

function sanitizeStringArray(raw: unknown, maxItems: number, maxLen: number): string[] {
    if (!Array.isArray(raw)) return [];
    const seen = new Set<string>();
    const out: string[] = [];
    for (const item of raw) {
        if (typeof item === 'string') {
            const clean = item.trim().slice(0, maxLen);
            if (clean && !seen.has(clean)) {
                seen.add(clean);
                out.push(clean);
                if (out.length >= maxItems) break;
            }
        }
    }
    return out;
}

function parseListAttr(raw: string | null, maxItems: number, maxLen: number): string[] {
    if (!raw) return [];
    try {
        const parsed = JSON.parse(raw) as unknown;
        return sanitizeStringArray(parsed, maxItems, maxLen);
    } catch {
        return sanitizeStringArray(raw.split(','), maxItems, maxLen);
    }
}

function TokenListEditor({
    items,
    placeholder,
    maxItems,
    maxLen,
    onChange,
}: {
    items: string[];
    placeholder: string;
    maxItems: number;
    maxLen: number;
    onChange: (next: string[]) => void;
}) {
    const { t } = useTranslation();
    const [draft, setDraft] = useState('');

    const addToken = () => {
        const parts = draft
            .split(',')
            .map((s) => s.trim().slice(0, maxLen))
            .filter(Boolean);
        if (parts.length === 0) return;
        const merged = sanitizeStringArray([...items, ...parts], maxItems, maxLen);
        onChange(merged);
        setDraft('');
    };

    return (
        <div className="space-y-1.5">
            <div className="flex items-center gap-1">
                <Input
                    value={draft}
                    placeholder={placeholder}
                    onChange={(e) => setDraft(e.target.value)}
                    onKeyDown={(e) => {
                        if (e.key === 'Enter' || e.key === ',') {
                            e.preventDefault();
                            addToken();
                        }
                    }}
                    className="h-7 text-xs"
                />
                <Button
                    type="button"
                    variant="secondary"
                    size="icon"
                    className="h-7 w-7 shrink-0"
                    onClick={addToken}
                    aria-label={t('docs.editor.addToken')}
                >
                    <Plus className="h-3.5 w-3.5" />
                </Button>
            </div>
            {items.length > 0 && (
                <div className="flex flex-wrap gap-1">
                    {items.map((item) => (
                        <Badge key={item} variant="default" className="gap-1 pr-1 text-[11px] font-medium">
                            <span>{item}</span>
                            <button
                                type="button"
                                onClick={() => onChange(items.filter((x) => x !== item))}
                                className="cursor-pointer rounded-full p-0.5 hover:bg-[var(--bg-hover)]"
                                aria-label={item}
                            >
                                <X className="h-2.5 w-2.5" />
                            </button>
                        </Badge>
                    ))}
                </div>
            )}
        </div>
    );
}

/* -------------------------------------------------------------------------- */
/* 1. ContentByLabel                                                          */
/* -------------------------------------------------------------------------- */

export type ContentByLabelScope = 'all' | 'space' | 'subtree';

export function ContentByLabelCard({
    labels,
    scope = 'space',
    parentPageId = null,
    limit = 20,
    showExcerpt = false,
    headerActions,
}: {
    labels: string[];
    scope?: ContentByLabelScope;
    parentPageId?: number | null;
    limit?: number;
    showExcerpt?: boolean;
    headerActions?: ReactNode;
}) {
    const { t } = useTranslation();
    const { pageId: currentPageId } = useDocEditorContext();
    const [loading, setLoading] = useState(false);
    const [pages, setPages] = useState<ContentByLabelItem[]>([]);
    const [revision, setRevision] = useState(0);

    const labelsKey = labels.join(',');

    const fetchPages = useCallback(async () => {
        setLoading(true);
        const qs = new URLSearchParams();
        if (labelsKey) qs.set('labels', labelsKey);
        qs.set('scope', scope);
        if (parentPageId) qs.set('parent_page_id', String(parentPageId));
        if (currentPageId) qs.set('current_page_id', String(currentPageId));
        qs.set('limit', String(limit));
        if (showExcerpt) qs.set('show_excerpt', 'true');

        const res = await docsRequest<{ pages?: ContentByLabelItem[] }>(
            'GET',
            `/docs/macros/content-by-label?${qs.toString()}`,
        );
        setLoading(false);
        if (res.ok && res.data && Array.isArray(res.data.pages)) {
            setPages(res.data.pages);
        } else {
            setPages([]);
        }
    }, [labelsKey, scope, parentPageId, currentPageId, limit, showExcerpt]);

    useEffect(() => {
        void fetchPages();
    }, [fetchPages, revision]);

    return (
        <div
            data-testid="doc-content-by-label"
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2">
                <div className="flex min-w-0 flex-wrap items-center gap-1.5 text-xs">
                    <Tags className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                    <span className="font-semibold text-[var(--text-primary)]">
                        {t('docs.editor.cmdContentByLabel')}
                    </span>
                    {labels.map((lbl) => (
                        <Badge key={lbl} variant="primary" className="text-[10px]">
                            {lbl}
                        </Badge>
                    ))}
                </div>

                <div className="flex items-center gap-0.5">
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

            <div className="divide-y divide-[var(--border-subtle)]">
                {loading && pages.length === 0 ? (
                    <div className="px-3.5 py-3 text-xs text-[var(--text-muted)]">{t('common.loading')}</div>
                ) : pages.length === 0 ? (
                    <div className="px-3.5 py-3 text-xs text-[var(--text-muted)]">
                        {t('docs.editor.macroNoResults')}
                    </div>
                ) : (
                    pages.map((item) => (
                        <div key={item.id} className="px-3.5 py-2 transition-colors hover:bg-[var(--bg-hover)]/50">
                            <div className="flex items-center justify-between gap-2">
                                <Link
                                    href={item.url}
                                    className="flex min-w-0 items-center gap-2 text-xs font-medium text-[var(--accent-fg)] hover:underline"
                                >
                                    {item.icon_emoji ? (
                                        <span className="w-4 shrink-0 text-center">{item.icon_emoji}</span>
                                    ) : (
                                        <DocPageIcon className="h-3.5 w-3.5 shrink-0" />
                                    )}
                                    <span className="truncate">{item.title || t('docs.untitled')}</span>
                                </Link>
                                <div className="flex shrink-0 items-center gap-1.5">
                                    {item.access === 'private' && <Lock className="h-3 w-3 text-[var(--text-muted)]" />}
                                    <span className="text-[10px] text-[var(--text-muted)]">
                                        {item.updated_at ? item.updated_at.slice(0, 10) : ''}
                                    </span>
                                </div>
                            </div>
                            {showExcerpt && item.excerpt_text && (
                                <p className="mt-1 line-clamp-2 pl-6 text-xs text-[var(--text-secondary)]">
                                    {item.excerpt_text}
                                </p>
                            )}
                        </div>
                    ))
                )}
            </div>
        </div>
    );
}

function ContentByLabelView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const { pageId: currentPageId } = useDocEditorContext();
    const labels = sanitizeStringArray(node.attrs.labels, 20, 80);
    const scope: ContentByLabelScope =
        node.attrs.scope === 'all' || node.attrs.scope === 'subtree' ? node.attrs.scope : 'space';
    const parentPageId =
        typeof node.attrs.parent_page_id === 'number' && node.attrs.parent_page_id > 0
            ? node.attrs.parent_page_id
            : null;
    const limit = Math.min(50, Math.max(1, Number(node.attrs.limit ?? 20) || 20));
    const showExcerpt = Boolean(node.attrs.show_excerpt);

    const actions = editor.isEditable ? (
        <div className="flex items-center gap-0.5">
            <Popover>
                <PopoverTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-[var(--text-secondary)]"
                        aria-label={t('docs.editor.cmdContentByLabel')}
                        data-testid="content-by-label-config"
                    >
                        <Settings2 className="h-3.5 w-3.5" />
                    </Button>
                </PopoverTrigger>
                <PopoverContent align="end" className="w-80 space-y-3 p-3">
                    <div className="text-xs font-semibold text-[var(--text-primary)]">
                        {t('docs.editor.cmdContentByLabel')}
                    </div>

                    <div className="space-y-1">
                        <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                            {t('docs.editor.macroLabels')}
                        </label>
                        <TokenListEditor
                            items={labels}
                            placeholder={t('docs.info.searchLabels')}
                            maxItems={20}
                            maxLen={80}
                            onChange={(next) => updateAttributes({ labels: next })}
                        />
                    </div>

                    <div className="grid grid-cols-2 gap-2">
                        <div className="space-y-1">
                            <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                {t('docs.editor.macroScope')}
                            </label>
                            <Select
                                value={scope}
                                onValueChange={(v) => {
                                    const nextScope = v as ContentByLabelScope;
                                    updateAttributes({
                                        scope: nextScope,
                                        ...(nextScope === 'subtree' && !parentPageId && currentPageId
                                            ? { parent_page_id: currentPageId }
                                            : {}),
                                    });
                                }}
                            >
                                <SelectTrigger className="h-7 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="space" className="text-xs">
                                        {t('docs.editor.macroScopeSpace')}
                                    </SelectItem>
                                    <SelectItem value="all" className="text-xs">
                                        {t('docs.editor.macroScopeAll')}
                                    </SelectItem>
                                    <SelectItem value="subtree" className="text-xs">
                                        {t('docs.editor.macroScopeSubtree')}
                                    </SelectItem>
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="space-y-1">
                            <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                {t('docs.editor.macroLimit')}
                            </label>
                            <Input
                                type="number"
                                min={1}
                                max={50}
                                value={limit}
                                onChange={(e) =>
                                    updateAttributes({
                                        limit: Math.min(50, Math.max(1, Number(e.target.value) || 20)),
                                    })
                                }
                                className="h-7 text-xs"
                            />
                        </div>
                    </div>

                    <div className="flex items-center justify-between">
                        <span className="text-xs text-[var(--text-secondary)]">
                            {t('docs.editor.macroShowExcerpt')}
                        </span>
                        <Switch
                            checked={showExcerpt}
                            onCheckedChange={(checked) => updateAttributes({ show_excerpt: checked })}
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
            <ContentByLabelCard
                labels={labels}
                scope={scope}
                parentPageId={parentPageId}
                limit={limit}
                showExcerpt={showExcerpt}
                headerActions={actions}
            />
        </NodeViewWrapper>
    );
}

export const ContentByLabelNode = Node.create({
    name: 'contentByLabel',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,

    addAttributes() {
        return {
            labels: {
                default: [],
                parseHTML: (el) => parseListAttr(el.getAttribute('data-labels'), 20, 80),
                renderHTML: (attrs) => ({ 'data-labels': JSON.stringify(sanitizeStringArray(attrs.labels, 20, 80)) }),
            },
            scope: {
                default: 'space',
                parseHTML: (el) => {
                    const s = el.getAttribute('data-scope');
                    return s === 'all' || s === 'subtree' ? s : 'space';
                },
                renderHTML: (attrs) => ({ 'data-scope': attrs.scope || 'space' }),
            },
            parent_page_id: {
                default: null,
                parseHTML: (el) => {
                    const n = Number(el.getAttribute('data-parent-page-id'));
                    return Number.isFinite(n) && n > 0 ? n : null;
                },
                renderHTML: (attrs) => (attrs.parent_page_id ? { 'data-parent-page-id': attrs.parent_page_id } : {}),
            },
            limit: {
                default: 20,
                parseHTML: (el) => Math.min(50, Math.max(1, Number(el.getAttribute('data-limit')) || 20)),
                renderHTML: (attrs) => ({ 'data-limit': Math.min(50, Math.max(1, Number(attrs.limit ?? 20) || 20)) }),
            },
            show_excerpt: {
                default: false,
                parseHTML: (el) => el.getAttribute('data-show-excerpt') === 'true',
                renderHTML: (attrs) => ({ 'data-show-excerpt': attrs.show_excerpt ? 'true' : 'false' }),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div[data-content-by-label]' }, { tag: 'div.macro-content-by-label' }];
    },

    renderHTML({ HTMLAttributes }) {
        return [
            'div',
            mergeAttributes({ 'data-content-by-label': 'true', class: 'macro-content-by-label' }, HTMLAttributes),
        ];
    },

    addNodeView() {
        return ReactNodeViewRenderer(ContentByLabelView);
    },
});

/* -------------------------------------------------------------------------- */
/* 2. PagePropertiesReport                                                    */
/* -------------------------------------------------------------------------- */

function getPropertyCellValue(row: PagePropertiesReportRow, col: string): string {
    const key = col.trim().toLowerCase();
    if (key === 'summary') return row.properties?.summary ?? '';
    if (key === 'owner') return row.properties?.owner ?? '';
    const custom = row.properties?.custom ?? {};
    if (Object.prototype.hasOwnProperty.call(custom, col)) return custom[col] ?? '';
    const matched = Object.entries(custom).find(([k]) => k.toLowerCase() === key);
    return matched ? matched[1] : '';
}

export function PagePropertiesReportCard({
    labels,
    parentPageId = null,
    columns,
    limit = 20,
    headerActions,
}: {
    labels: string[];
    parentPageId?: number | null;
    columns: string[];
    limit?: number;
    headerActions?: ReactNode;
}) {
    const { t } = useTranslation();
    const [loading, setLoading] = useState(false);
    const [rows, setRows] = useState<PagePropertiesReportRow[]>([]);
    const [revision, setRevision] = useState(0);

    const labelsKey = labels.join(',');
    const columnsKey = columns.join(',');

    const fetchRows = useCallback(async () => {
        setLoading(true);
        const qs = new URLSearchParams();
        if (labelsKey) qs.set('labels', labelsKey);
        if (parentPageId) qs.set('parent_page_id', String(parentPageId));
        if (columnsKey) qs.set('columns', columnsKey);
        qs.set('limit', String(limit));

        const res = await docsRequest<{ rows?: PagePropertiesReportRow[] }>(
            'GET',
            `/docs/macros/properties-report?${qs.toString()}`,
        );
        setLoading(false);
        if (res.ok && res.data && Array.isArray(res.data.rows)) {
            setRows(res.data.rows);
        } else {
            setRows([]);
        }
    }, [labelsKey, parentPageId, columnsKey, limit]);

    useEffect(() => {
        void fetchRows();
    }, [fetchRows, revision]);

    const displayColumns = useMemo(() => {
        if (columns.length > 0) return columns;
        const discovered = new Set<string>(['owner', 'summary']);
        for (const r of rows) {
            for (const k of Object.keys(r.properties?.custom ?? {})) {
                discovered.add(k);
                if (discovered.size >= 8) break;
            }
        }
        return Array.from(discovered);
    }, [columns, rows]);

    const columnLabel = (col: string) => {
        const lower = col.toLowerCase();
        if (lower === 'owner') return t('docs.info.owner');
        if (lower === 'summary') return t('docs.info.summary');
        return col;
    };

    return (
        <div
            data-testid="doc-properties-report"
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2">
                <div className="flex min-w-0 flex-wrap items-center gap-1.5 text-xs">
                    <TableProperties className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                    <span className="font-semibold text-[var(--text-primary)]">
                        {t('docs.editor.cmdPagePropertiesReport')}
                    </span>
                    {labels.map((lbl) => (
                        <Badge key={lbl} variant="primary" className="text-[10px]">
                            {lbl}
                        </Badge>
                    ))}
                </div>

                <div className="flex items-center gap-0.5">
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

            {loading && rows.length === 0 ? (
                <div className="px-3.5 py-3 text-xs text-[var(--text-muted)]">{t('common.loading')}</div>
            ) : rows.length === 0 ? (
                <div className="px-3.5 py-3 text-xs text-[var(--text-muted)]">{t('docs.editor.macroNoResults')}</div>
            ) : (
                <div className="overflow-x-auto">
                    <table className="w-full border-collapse text-xs">
                        <thead>
                            <tr className="border-b border-[var(--border-subtle)] bg-[var(--bg-subtle)]/50 text-left text-[11px] font-semibold text-[var(--text-secondary)]">
                                <th className="px-3 py-2">{t('docs.banner.titleLabel')}</th>
                                {displayColumns.map((col) => (
                                    <th key={col} className="px-3 py-2">
                                        {columnLabel(col)}
                                    </th>
                                ))}
                                <th className="px-3 py-2">{t('docs.info.updated')}</th>
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-[var(--border-subtle)]">
                            {rows.map((row) => (
                                <tr key={row.id} className="hover:bg-[var(--bg-hover)]/40">
                                    <td className="px-3 py-2 font-medium">
                                        <Link
                                            href={row.url}
                                            className="inline-flex items-center gap-1.5 text-[var(--accent-fg)] hover:underline"
                                        >
                                            <span>{row.icon_emoji ?? <DocPageIcon className="size-4" />}</span>
                                            <span>{row.title || t('docs.untitled')}</span>
                                        </Link>
                                    </td>
                                    {displayColumns.map((col) => {
                                        const val = getPropertyCellValue(row, col);
                                        return (
                                            <td
                                                key={col}
                                                className="max-w-[16rem] truncate px-3 py-2 text-[var(--text-secondary)]"
                                            >
                                                {val || '—'}
                                            </td>
                                        );
                                    })}
                                    <td className="whitespace-nowrap px-3 py-2 text-[11px] text-[var(--text-muted)]">
                                        {row.updated_at ? row.updated_at.slice(0, 10) : '—'}
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            )}
        </div>
    );
}

function PagePropertiesReportView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const labels = sanitizeStringArray(node.attrs.labels, 20, 80);
    const columns = sanitizeStringArray(node.attrs.columns, 20, 64);
    const parentPageId =
        typeof node.attrs.parent_page_id === 'number' && node.attrs.parent_page_id > 0
            ? node.attrs.parent_page_id
            : null;
    const limit = Math.min(50, Math.max(1, Number(node.attrs.limit ?? 20) || 20));

    const actions = editor.isEditable ? (
        <div className="flex items-center gap-0.5">
            <Popover>
                <PopoverTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-[var(--text-secondary)]"
                        aria-label={t('docs.editor.cmdPagePropertiesReport')}
                        data-testid="properties-report-config"
                    >
                        <Settings2 className="h-3.5 w-3.5" />
                    </Button>
                </PopoverTrigger>
                <PopoverContent align="end" className="w-80 space-y-3 p-3">
                    <div className="text-xs font-semibold text-[var(--text-primary)]">
                        {t('docs.editor.cmdPagePropertiesReport')}
                    </div>

                    <div className="space-y-1">
                        <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                            {t('docs.editor.macroLabels')}
                        </label>
                        <TokenListEditor
                            items={labels}
                            placeholder={t('docs.info.searchLabels')}
                            maxItems={20}
                            maxLen={80}
                            onChange={(next) => updateAttributes({ labels: next })}
                        />
                    </div>

                    <div className="space-y-1">
                        <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                            {t('docs.editor.macroColumns')}
                        </label>
                        <TokenListEditor
                            items={columns}
                            placeholder={t('docs.editor.macroColumnsPlaceholder')}
                            maxItems={20}
                            maxLen={64}
                            onChange={(next) => updateAttributes({ columns: next })}
                        />
                    </div>

                    <div className="space-y-1">
                        <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                            {t('docs.editor.macroLimit')}
                        </label>
                        <Input
                            type="number"
                            min={1}
                            max={50}
                            value={limit}
                            onChange={(e) =>
                                updateAttributes({
                                    limit: Math.min(50, Math.max(1, Number(e.target.value) || 20)),
                                })
                            }
                            className="h-7 text-xs"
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
            <PagePropertiesReportCard
                labels={labels}
                parentPageId={parentPageId}
                columns={columns}
                limit={limit}
                headerActions={actions}
            />
        </NodeViewWrapper>
    );
}

export const PagePropertiesReportNode = Node.create({
    name: 'pagePropertiesReport',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,

    addAttributes() {
        return {
            labels: {
                default: [],
                parseHTML: (el) => parseListAttr(el.getAttribute('data-labels'), 20, 80),
                renderHTML: (attrs) => ({ 'data-labels': JSON.stringify(sanitizeStringArray(attrs.labels, 20, 80)) }),
            },
            parent_page_id: {
                default: null,
                parseHTML: (el) => {
                    const n = Number(el.getAttribute('data-parent-page-id'));
                    return Number.isFinite(n) && n > 0 ? n : null;
                },
                renderHTML: (attrs) => (attrs.parent_page_id ? { 'data-parent-page-id': attrs.parent_page_id } : {}),
            },
            columns: {
                default: [],
                parseHTML: (el) => parseListAttr(el.getAttribute('data-columns'), 20, 64),
                renderHTML: (attrs) => ({
                    'data-columns': JSON.stringify(sanitizeStringArray(attrs.columns, 20, 64)),
                }),
            },
            limit: {
                default: 20,
                parseHTML: (el) => Math.min(50, Math.max(1, Number(el.getAttribute('data-limit')) || 20)),
                renderHTML: (attrs) => ({ 'data-limit': Math.min(50, Math.max(1, Number(attrs.limit ?? 20) || 20)) }),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div[data-page-properties-report]' }, { tag: 'div.macro-properties-report' }];
    },

    renderHTML({ HTMLAttributes }) {
        return [
            'div',
            mergeAttributes(
                { 'data-page-properties-report': 'true', class: 'macro-properties-report' },
                HTMLAttributes,
            ),
        ];
    },

    addNodeView() {
        return ReactNodeViewRenderer(PagePropertiesReportView);
    },
});

/* -------------------------------------------------------------------------- */
/* 3. InlineTasksReport                                                       */
/* -------------------------------------------------------------------------- */

export type InlineTaskScope = 'all' | 'space' | 'page' | 'mine';
export type InlineTaskStatus = 'pending' | 'completed' | 'all';

export function InlineTasksReportCard({
    scope = 'space',
    status = 'pending',
    assigneeId = null,
    limit = 50,
    headerActions,
}: {
    scope?: InlineTaskScope;
    status?: InlineTaskStatus;
    assigneeId?: number | null;
    limit?: number;
    headerActions?: ReactNode;
}) {
    const { t } = useTranslation();
    const { pageId } = useDocEditorContext();
    const [loading, setLoading] = useState(false);
    const [tasks, setTasks] = useState<InlineTaskItem[]>([]);
    const [togglingKey, setTogglingKey] = useState<string | null>(null);
    const [filterStatus, setFilterStatus] = useState<InlineTaskStatus>(status);
    const [revision, setRevision] = useState(0);

    useEffect(() => {
        setFilterStatus(status);
    }, [status]);

    const fetchTasks = useCallback(async () => {
        setLoading(true);
        const qs = new URLSearchParams();
        qs.set('scope', scope);
        qs.set('status', filterStatus);
        if (assigneeId) qs.set('assignee_id', String(assigneeId));
        if (pageId) qs.set('page_id', String(pageId));
        qs.set('limit', String(limit));

        const res = await docsRequest<{ tasks?: InlineTaskItem[] }>(
            'GET',
            `/docs/macros/inline-tasks?${qs.toString()}`,
        );
        setLoading(false);
        if (res.ok && res.data && Array.isArray(res.data.tasks)) {
            setTasks(res.data.tasks);
        } else {
            setTasks([]);
        }
    }, [scope, filterStatus, assigneeId, pageId, limit]);

    useEffect(() => {
        void fetchTasks();
    }, [fetchTasks, revision]);

    const handleToggle = async (task: InlineTaskItem) => {
        const nextChecked = !task.checked;
        const compositeKey = `${task.page_id}:${task.task_key}`;
        setTogglingKey(compositeKey);

        const prevTasks = tasks;
        setTasks((cur) => {
            const updated = cur.map((item) =>
                item.page_id === task.page_id && item.task_key === task.task_key
                    ? { ...item, checked: nextChecked }
                    : item,
            );
            if (filterStatus === 'pending' && nextChecked) {
                return updated.filter((item) => !(item.page_id === task.page_id && item.task_key === task.task_key));
            }
            if (filterStatus === 'completed' && !nextChecked) {
                return updated.filter((item) => !(item.page_id === task.page_id && item.task_key === task.task_key));
            }
            return updated;
        });

        const res = await docsRequest<unknown>(
            'POST',
            `/docs/${task.page_id}/inline-tasks/${encodeURIComponent(task.task_key)}/toggle`,
            { checked: nextChecked },
        );
        setTogglingKey(null);

        if (!res.ok) {
            setTasks(prevTasks);
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const statusOptions: { value: InlineTaskStatus; label: string }[] = [
        { value: 'pending', label: t('docs.editor.taskStatusPending') },
        { value: 'completed', label: t('docs.editor.taskStatusCompleted') },
        { value: 'all', label: t('docs.editor.taskStatusAll') },
    ];

    return (
        <div
            data-testid="doc-inline-tasks-report"
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2">
                <div className="flex items-center gap-1.5 text-xs">
                    <CheckSquare className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                    <span className="font-semibold text-[var(--text-primary)]">
                        {t('docs.editor.cmdInlineTasksReport')}
                    </span>
                </div>

                <div className="flex items-center gap-1.5">
                    <div className="inline-flex items-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-0.5">
                        {statusOptions.map((opt) => (
                            <button
                                key={opt.value}
                                type="button"
                                onClick={() => setFilterStatus(opt.value)}
                                className={`cursor-pointer rounded px-2 py-0.5 text-[11px] font-medium transition-colors ${
                                    filterStatus === opt.value
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                }`}
                            >
                                {opt.label}
                            </button>
                        ))}
                    </div>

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

            <div className="divide-y divide-[var(--border-subtle)]">
                {loading && tasks.length === 0 ? (
                    <div className="px-3.5 py-3 text-xs text-[var(--text-muted)]">{t('common.loading')}</div>
                ) : tasks.length === 0 ? (
                    <div className="px-3.5 py-3 text-xs text-[var(--text-muted)]">{t('docs.editor.noInlineTasks')}</div>
                ) : (
                    tasks.map((task) => {
                        const key = `${task.page_id}:${task.task_key}`;
                        const busy = togglingKey === key;
                        return (
                            <div
                                key={key}
                                data-testid={`inline-task-row-${task.task_key}`}
                                className="flex items-start gap-2.5 px-3.5 py-2 transition-colors hover:bg-[var(--bg-hover)]/40"
                            >
                                <Checkbox
                                    checked={task.checked}
                                    disabled={busy}
                                    onCheckedChange={() => void handleToggle(task)}
                                    className="mt-0.5"
                                    aria-label={task.body_text}
                                />
                                <div className="min-w-0 flex-1 space-y-1">
                                    <p
                                        className={`text-xs ${
                                            task.checked
                                                ? 'line-through text-[var(--text-muted)]'
                                                : 'text-[var(--text-primary)]'
                                        }`}
                                    >
                                        {task.body_text}
                                    </p>
                                    <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                                        <Link
                                            href={task.page_url}
                                            className="truncate font-medium text-[var(--accent-fg)] hover:underline"
                                        >
                                            {task.page_title || t('docs.untitled')}
                                        </Link>
                                        {task.assignee && (
                                            <span className="inline-flex items-center rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--accent-fg)]">
                                                @{task.assignee.name}
                                            </span>
                                        )}
                                        {task.due_date && <DateInlinePill date={task.due_date} />}
                                    </div>
                                </div>
                            </div>
                        );
                    })
                )}
            </div>
        </div>
    );
}

function InlineTasksReportView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const scope: InlineTaskScope =
        node.attrs.scope === 'all' || node.attrs.scope === 'page' || node.attrs.scope === 'mine'
            ? node.attrs.scope
            : 'space';
    const status: InlineTaskStatus =
        node.attrs.status === 'completed' || node.attrs.status === 'all' ? node.attrs.status : 'pending';
    const assigneeId =
        typeof node.attrs.assignee_id === 'number' && node.attrs.assignee_id > 0 ? node.attrs.assignee_id : null;
    const limit = Math.min(100, Math.max(1, Number(node.attrs.limit ?? 50) || 50));

    const actions = editor.isEditable ? (
        <div className="flex items-center gap-0.5">
            <Popover>
                <PopoverTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-[var(--text-secondary)]"
                        aria-label={t('docs.editor.cmdInlineTasksReport')}
                        data-testid="inline-tasks-report-config"
                    >
                        <Settings2 className="h-3.5 w-3.5" />
                    </Button>
                </PopoverTrigger>
                <PopoverContent align="end" className="w-72 space-y-3 p-3">
                    <div className="text-xs font-semibold text-[var(--text-primary)]">
                        {t('docs.editor.cmdInlineTasksReport')}
                    </div>

                    <div className="space-y-1">
                        <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                            {t('docs.editor.macroScope')}
                        </label>
                        <Select value={scope} onValueChange={(v) => updateAttributes({ scope: v as InlineTaskScope })}>
                            <SelectTrigger className="h-7 text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="space" className="text-xs">
                                    {t('docs.editor.taskScopeSpace')}
                                </SelectItem>
                                <SelectItem value="all" className="text-xs">
                                    {t('docs.editor.taskScopeAll')}
                                </SelectItem>
                                <SelectItem value="page" className="text-xs">
                                    {t('docs.editor.taskScopePage')}
                                </SelectItem>
                                <SelectItem value="mine" className="text-xs">
                                    {t('docs.editor.taskScopeMine')}
                                </SelectItem>
                            </SelectContent>
                        </Select>
                    </div>

                    <div className="grid grid-cols-2 gap-2">
                        <div className="space-y-1">
                            <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                {t('docs.editor.statusBadge')}
                            </label>
                            <Select
                                value={status}
                                onValueChange={(v) => updateAttributes({ status: v as InlineTaskStatus })}
                            >
                                <SelectTrigger className="h-7 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="pending" className="text-xs">
                                        {t('docs.editor.taskStatusPending')}
                                    </SelectItem>
                                    <SelectItem value="completed" className="text-xs">
                                        {t('docs.editor.taskStatusCompleted')}
                                    </SelectItem>
                                    <SelectItem value="all" className="text-xs">
                                        {t('docs.editor.taskStatusAll')}
                                    </SelectItem>
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="space-y-1">
                            <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                {t('docs.editor.macroLimit')}
                            </label>
                            <Input
                                type="number"
                                min={1}
                                max={100}
                                value={limit}
                                onChange={(e) =>
                                    updateAttributes({
                                        limit: Math.min(100, Math.max(1, Number(e.target.value) || 50)),
                                    })
                                }
                                className="h-7 text-xs"
                            />
                        </div>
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
            <InlineTasksReportCard
                scope={scope}
                status={status}
                assigneeId={assigneeId}
                limit={limit}
                headerActions={actions}
            />
        </NodeViewWrapper>
    );
}

export const InlineTasksReportNode = Node.create({
    name: 'inlineTasksReport',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,

    addAttributes() {
        return {
            scope: {
                default: 'space',
                parseHTML: (el) => {
                    const s = el.getAttribute('data-scope');
                    return s === 'all' || s === 'page' || s === 'mine' ? s : 'space';
                },
                renderHTML: (attrs) => ({ 'data-scope': attrs.scope || 'space' }),
            },
            status: {
                default: 'pending',
                parseHTML: (el) => {
                    const s = el.getAttribute('data-status');
                    return s === 'completed' || s === 'all' ? s : 'pending';
                },
                renderHTML: (attrs) => ({ 'data-status': attrs.status || 'pending' }),
            },
            assignee_id: {
                default: null,
                parseHTML: (el) => {
                    const n = Number(el.getAttribute('data-assignee-id'));
                    return Number.isFinite(n) && n > 0 ? n : null;
                },
                renderHTML: (attrs) => (attrs.assignee_id ? { 'data-assignee-id': attrs.assignee_id } : {}),
            },
            limit: {
                default: 50,
                parseHTML: (el) => Math.min(100, Math.max(1, Number(el.getAttribute('data-limit')) || 50)),
                renderHTML: (attrs) => ({ 'data-limit': Math.min(100, Math.max(1, Number(attrs.limit ?? 50) || 50)) }),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div[data-inline-tasks-report]' }, { tag: 'div.macro-inline-tasks-report' }];
    },

    renderHTML({ HTMLAttributes }) {
        return [
            'div',
            mergeAttributes({ 'data-inline-tasks-report': 'true', class: 'macro-inline-tasks-report' }, HTMLAttributes),
        ];
    },

    addNodeView() {
        return ReactNodeViewRenderer(InlineTasksReportView);
    },
});
