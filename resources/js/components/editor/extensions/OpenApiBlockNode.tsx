import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { AlertTriangle, FileCode2, RefreshCw, Settings2, Trash2 } from 'lucide-react';
import { lazy, Suspense, useCallback, useEffect, useState } from 'react';
import type { ParsedOpenApiSpecDto } from '@/components/docs/OpenApiInspector';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { PageAssetDto } from '@/types/docs';
import { useDocEditorContext } from './DocEditorContext';

const LazyOpenApiInspector = lazy(() =>
    import('@/components/docs/OpenApiInspector').then((m) => ({ default: m.OpenApiInspector })),
);

export type OpenApiSourceType = 'inline' | 'asset' | 'url';

function normalizeSourceType(raw: unknown): OpenApiSourceType {
    if (raw === 'asset' || raw === 'url' || raw === 'inline') return raw;
    return 'inline';
}

function OpenApiBlockView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const { pageId } = useDocEditorContext();

    const sourceType = normalizeSourceType(node.attrs.source_type);
    const specText = typeof node.attrs.spec_text === 'string' ? node.attrs.spec_text : '';
    const assetId = typeof node.attrs.asset_id === 'number' && node.attrs.asset_id > 0 ? node.attrs.asset_id : null;
    const specUrl = typeof node.attrs.spec_url === 'string' ? node.attrs.spec_url : '';
    const title = typeof node.attrs.title === 'string' ? node.attrs.title : '';

    const hasSource =
        (sourceType === 'inline' && specText.trim().length > 0) ||
        (sourceType === 'asset' && assetId !== null) ||
        (sourceType === 'url' && specUrl.trim().length > 0);

    const [configOpen, setConfigOpen] = useState(!hasSource);
    const [draftSourceType, setDraftSourceType] = useState<OpenApiSourceType>(sourceType);
    const [draftSpecText, setDraftSpecText] = useState(specText);
    const [draftAssetId, setDraftAssetId] = useState<string>(assetId ? String(assetId) : '');
    const [draftSpecUrl, setDraftSpecUrl] = useState(specUrl);
    const [draftTitle, setDraftTitle] = useState(title);

    const [assets, setAssets] = useState<PageAssetDto[]>([]);
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [parsed, setParsed] = useState<ParsedOpenApiSpecDto | null>(null);
    const [revision, setRevision] = useState(0);

    useEffect(() => {
        if (!configOpen || !pageId || !editor.isEditable) return;
        void docsRequest<{ assets?: PageAssetDto[] }>('GET', `/docs/${pageId}/assets`).then((res) => {
            if (res.ok && Array.isArray(res.data?.assets)) {
                setAssets(res.data.assets);
            }
        });
    }, [configOpen, pageId, editor.isEditable]);

    const inspectSpec = useCallback(async () => {
        if (!pageId || !hasSource) {
            setParsed(null);
            setError(null);
            return;
        }
        setLoading(true);
        setError(null);
        const res = await docsRequest<ParsedOpenApiSpecDto>('POST', `/docs/${pageId}/openapi/inspect`, {
            source_type: sourceType,
            ...(sourceType === 'inline' ? { spec_text: specText } : {}),
            ...(sourceType === 'asset' ? { asset_id: assetId } : {}),
            ...(sourceType === 'url' ? { spec_url: specUrl } : {}),
        });
        setLoading(false);
        if (res.ok && res.data) {
            setParsed(res.data);
            if (!title && res.data.info?.title && editor.isEditable) {
                updateAttributes({ title: res.data.info.title.slice(0, 160) });
            }
        } else {
            setParsed(null);
            setError(res.message ?? t('docs.openapi.inspectFailed'));
        }
    }, [pageId, hasSource, sourceType, specText, assetId, specUrl, title, editor.isEditable, updateAttributes, t]);

    useEffect(() => {
        void inspectSpec();
    }, [inspectSpec, revision]);

    const handleSaveConfig = () => {
        const parsedAsset = Number(draftAssetId);
        updateAttributes({
            source_type: draftSourceType,
            spec_text: draftSourceType === 'inline' ? draftSpecText.slice(0, 262_144) : null,
            asset_id:
                draftSourceType === 'asset' && Number.isFinite(parsedAsset) && parsedAsset > 0 ? parsedAsset : null,
            spec_url: draftSourceType === 'url' ? draftSpecUrl.trim().slice(0, 2000) : null,
            title: draftTitle.trim() ? draftTitle.trim().slice(0, 160) : null,
        });
        setConfigOpen(false);
        setRevision((r) => r + 1);
    };

    return (
        <NodeViewWrapper
            data-testid="doc-openapi-block"
            data-source-type={sourceType}
            contentEditable={false}
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5">
                <div className="flex min-w-0 items-center gap-2">
                    <FileCode2 className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                    <span className="truncate text-xs font-semibold text-[var(--text-primary)]">
                        {title || parsed?.info?.title || t('docs.openapi.badge')}
                    </span>
                    <Badge variant="outline" className="font-mono text-[10px] uppercase">
                        {sourceType}
                    </Badge>
                </div>

                <div className="flex items-center gap-1">
                    {hasSource && (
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
                    )}

                    {editor.isEditable && (
                        <>
                            <Popover open={configOpen} onOpenChange={setConfigOpen}>
                                <PopoverTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        className="h-6 w-6 text-[var(--text-secondary)]"
                                        aria-label={t('docs.openapi.configure')}
                                    >
                                        <Settings2 className="h-3.5 w-3.5" />
                                    </Button>
                                </PopoverTrigger>
                                <PopoverContent align="end" className="w-96 space-y-3 p-3">
                                    <div className="text-xs font-semibold text-[var(--text-primary)]">
                                        {t('docs.openapi.configure')}
                                    </div>

                                    <div className="space-y-1">
                                        <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                            {t('docs.openapi.titleLabel')}
                                        </label>
                                        <Input
                                            value={draftTitle}
                                            onChange={(e) => setDraftTitle(e.target.value)}
                                            placeholder={t('docs.openapi.titlePlaceholder')}
                                            className="h-7 text-xs"
                                        />
                                    </div>

                                    <div className="space-y-1">
                                        <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                            {t('docs.openapi.sourceType')}
                                        </label>
                                        <Select
                                            value={draftSourceType}
                                            onValueChange={(v) => setDraftSourceType(v as OpenApiSourceType)}
                                        >
                                            <SelectTrigger className="h-7 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="inline" className="text-xs">
                                                    {t('docs.openapi.sourceInline')}
                                                </SelectItem>
                                                <SelectItem value="asset" className="text-xs">
                                                    {t('docs.openapi.sourceAsset')}
                                                </SelectItem>
                                                <SelectItem value="url" className="text-xs">
                                                    {t('docs.openapi.sourceUrl')}
                                                </SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </div>

                                    {draftSourceType === 'inline' && (
                                        <div className="space-y-1">
                                            <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                                {t('docs.openapi.specTextLabel')}
                                            </label>
                                            <Textarea
                                                value={draftSpecText}
                                                onChange={(e) => setDraftSpecText(e.target.value)}
                                                rows={8}
                                                spellCheck={false}
                                                placeholder={t('docs.openapi.specTextPlaceholder')}
                                                className="font-mono text-[11px]"
                                            />
                                        </div>
                                    )}

                                    {draftSourceType === 'asset' && (
                                        <div className="space-y-1">
                                            <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                                {t('docs.openapi.assetLabel')}
                                            </label>
                                            <Select value={draftAssetId} onValueChange={setDraftAssetId}>
                                                <SelectTrigger className="h-7 text-xs">
                                                    <SelectValue placeholder={t('docs.openapi.selectAsset')} />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {assets.map((a) => (
                                                        <SelectItem key={a.id} value={String(a.id)} className="text-xs">
                                                            {a.filename}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    )}

                                    {draftSourceType === 'url' && (
                                        <div className="space-y-1">
                                            <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                                {t('docs.openapi.specUrlLabel')}
                                            </label>
                                            <Input
                                                value={draftSpecUrl}
                                                onChange={(e) => setDraftSpecUrl(e.target.value)}
                                                placeholder="https://example.com/openapi.yaml"
                                                className="h-7 font-mono text-xs"
                                            />
                                        </div>
                                    )}

                                    <Button
                                        type="button"
                                        size="sm"
                                        className="h-7 w-full text-xs"
                                        onClick={handleSaveConfig}
                                    >
                                        {t('docs.openapi.inspectButton')}
                                    </Button>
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
                        </>
                    )}
                </div>
            </div>

            {!hasSource ? (
                <div className="px-3.5 py-4 text-xs text-[var(--text-muted)]">{t('docs.openapi.emptyPrompt')}</div>
            ) : error ? (
                <div
                    role="alert"
                    data-testid="openapi-error"
                    className="m-3 flex items-start gap-2 rounded-md border border-red-500/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                >
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span>{error}</span>
                </div>
            ) : loading && !parsed ? (
                <div className="px-3.5 py-4 text-xs text-[var(--text-muted)]">{t('common.loading')}</div>
            ) : parsed ? (
                <Suspense
                    fallback={<div className="px-3.5 py-4 text-xs text-[var(--text-muted)]">{t('common.loading')}</div>}
                >
                    <LazyOpenApiInspector spec={parsed} />
                </Suspense>
            ) : null}
        </NodeViewWrapper>
    );
}

export const OpenApiBlockNode = Node.create({
    name: 'openApiBlock',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,

    addAttributes() {
        return {
            source_type: {
                default: 'inline',
                parseHTML: (el) => normalizeSourceType(el.getAttribute('data-source-type')),
                renderHTML: (attrs) => ({ 'data-source-type': normalizeSourceType(attrs.source_type) }),
            },
            spec_text: {
                default: null,
                parseHTML: (el) => el.getAttribute('data-spec-text') ?? null,
                renderHTML: () => ({}),
            },
            asset_id: {
                default: null,
                parseHTML: (el) => {
                    const n = Number(el.getAttribute('data-asset-id'));
                    return Number.isFinite(n) && n > 0 ? n : null;
                },
                renderHTML: (attrs) => (attrs.asset_id ? { 'data-asset-id': attrs.asset_id } : {}),
            },
            spec_url: {
                default: null,
                parseHTML: (el) => el.getAttribute('data-spec-url') ?? null,
                renderHTML: (attrs) => (attrs.spec_url ? { 'data-spec-url': attrs.spec_url } : {}),
            },
            title: {
                default: null,
                parseHTML: (el) => el.getAttribute('data-title') ?? null,
                renderHTML: (attrs) => (attrs.title ? { 'data-title': attrs.title } : {}),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div[data-openapi-block]' }, { tag: 'div.openapi-block' }];
    },

    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-openapi-block': 'true', class: 'openapi-block' }, HTMLAttributes)];
    },

    addNodeView() {
        return ReactNodeViewRenderer(OpenApiBlockView);
    },
});
