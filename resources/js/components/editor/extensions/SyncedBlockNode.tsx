import { echoIsConfigured, useEcho } from '@laravel/echo-react';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import {
    mergeAttributes,
    Node,
    NodeViewContent,
    type NodeViewProps,
    NodeViewWrapper,
    ReactNodeViewRenderer,
} from '@tiptap/react';
import { Check, Copy, Link2, Lock, RefreshCw, Trash2, Unlink } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import { useDocEditorContext } from './DocEditorContext';

interface SyncedBlockPayload {
    sync_group_id: string;
    restricted: boolean;
    can_edit: boolean;
    source_page_id?: number;
    content_version?: number;
    content_json: unknown[] | null;
}

function SyncedBlockEchoListener({
    pageId,
    syncGroupId,
    onRemoteUpdate,
}: {
    pageId: number;
    syncGroupId: string;
    onRemoteUpdate: (payload: { sync_group_id: string; content_json?: unknown[]; content_version?: number }) => void;
}) {
    useEcho<{ sync_group_id?: string; content_json?: unknown[]; content_version?: number }>(
        `pages.${pageId}`,
        'PageSyncedBlockUpdated',
        (event) => {
            if (event && event.sync_group_id === syncGroupId) {
                onRemoteUpdate({
                    sync_group_id: event.sync_group_id,
                    content_json: event.content_json,
                    content_version: event.content_version,
                });
            }
        },
        [syncGroupId, onRemoteUpdate],
    );
    return null;
}

function SyncedBlockView({ node, updateAttributes, editor, getPos, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const { pageId } = useDocEditorContext();
    const syncGroupId = typeof node.attrs.sync_group_id === 'string' ? node.attrs.sync_group_id.trim() : '';
    const restricted = Boolean(node.attrs.restricted);
    const canEditBlock = node.attrs.can_edit !== false && !restricted;
    const isInteractiveEdit = editor.isEditable && canEditBlock;

    const [copied, setCopied] = useState(false);
    const [linkOpen, setLinkOpen] = useState(false);
    const [linkIdDraft, setLinkIdDraft] = useState('');
    const [syncing, setSyncing] = useState(false);
    const suppressNextPushRef = useRef(false);
    const lastPushedJsonRef = useRef<string>('');

    const applyServerBlocks = useCallback(
        (blocks: unknown[], attrsPatch?: Record<string, unknown>) => {
            const pos = typeof getPos === 'function' ? getPos() : undefined;
            if (typeof pos !== 'number') return;

            const safeBlocks = Array.isArray(blocks) && blocks.length > 0 ? blocks : [{ type: 'paragraph' }];
            const serialized = JSON.stringify(safeBlocks);
            lastPushedJsonRef.current = serialized;
            suppressNextPushRef.current = true;

            try {
                const { state, view } = editor;
                const currentNode = state.doc.nodeAt(pos);
                if (!currentNode || currentNode.type.name !== 'syncedBlock') return;

                const parsedChildren = safeBlocks
                    .map((b) => {
                        try {
                            return state.schema.nodeFromJSON(b);
                        } catch {
                            return null;
                        }
                    })
                    .filter((n): n is NonNullable<typeof n> => n !== null);

                if (parsedChildren.length === 0) return;

                const tr = state.tr;
                if (attrsPatch) {
                    tr.setNodeMarkup(pos, undefined, { ...currentNode.attrs, ...attrsPatch });
                }
                tr.replaceWith(pos + 1, pos + currentNode.nodeSize - 1, parsedChildren);
                tr.setMeta('addToHistory', false);
                view.dispatch(tr);
            } finally {
                window.setTimeout(() => {
                    suppressNextPushRef.current = false;
                }, 50);
            }
        },
        [editor, getPos],
    );

    const fetchLatest = useCallback(
        async (targetId: string) => {
            if (!targetId) return;
            setSyncing(true);
            const res = await docsRequest<SyncedBlockPayload>(
                'GET',
                `/docs/synced-blocks/${encodeURIComponent(targetId)}`,
            );
            setSyncing(false);
            if (!res.ok || !res.data) return;
            if (res.data.restricted) {
                updateAttributes({
                    sync_group_id: targetId,
                    restricted: true,
                    can_edit: false,
                    source_page_id: null,
                });
                return;
            }
            if (Array.isArray(res.data.content_json)) {
                applyServerBlocks(res.data.content_json, {
                    sync_group_id: res.data.sync_group_id,
                    restricted: false,
                    can_edit: res.data.can_edit,
                    source_page_id: res.data.source_page_id ?? null,
                });
            }
        },
        [applyServerBlocks, updateAttributes],
    );

    // Debounced push when editing an authorized synced block
    const currentChildrenJson = JSON.stringify(node.content.toJSON());
    useEffect(() => {
        if (!isInteractiveEdit || !syncGroupId || restricted) return;
        if (suppressNextPushRef.current) return;
        if (!lastPushedJsonRef.current) {
            lastPushedJsonRef.current = currentChildrenJson;
            return;
        }
        if (currentChildrenJson === lastPushedJsonRef.current) return;

        const timer = window.setTimeout(() => {
            const payloadBlocks = node.content.toJSON() as unknown[];
            lastPushedJsonRef.current = currentChildrenJson;
            void docsRequest<SyncedBlockPayload>('PATCH', `/docs/synced-blocks/${encodeURIComponent(syncGroupId)}`, {
                content_json: payloadBlocks,
            }).then((res) => {
                if (res.status === 403 || res.status === 409) {
                    toast.error(res.message ?? t('docs.syncedBlock.editDenied'));
                    void fetchLatest(syncGroupId);
                }
            });
        }, 650);

        return () => window.clearTimeout(timer);
    }, [currentChildrenJson, isInteractiveEdit, syncGroupId, restricted, node.content, fetchLatest, t]);

    const handleCreateSyncedBlock = async () => {
        if (!pageId || !editor.isEditable) return;
        setSyncing(true);
        const contentBlocks = node.content.toJSON() as unknown[];
        const res = await docsRequest<{ synced_block?: SyncedBlockPayload }>('POST', `/docs/${pageId}/synced-blocks`, {
            content_json: contentBlocks,
        });
        setSyncing(false);
        if (res.ok && res.data?.synced_block) {
            const sb = res.data.synced_block;
            lastPushedJsonRef.current = JSON.stringify(sb.content_json ?? contentBlocks);
            updateAttributes({
                sync_group_id: sb.sync_group_id,
                source_page_id: sb.source_page_id ?? pageId,
                restricted: false,
                can_edit: true,
            });
            toast.success(t('docs.syncedBlock.created'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleLinkExisting = async () => {
        const clean = linkIdDraft.trim();
        if (!clean) return;
        setLinkOpen(false);
        setLinkIdDraft('');
        await fetchLatest(clean);
    };

    const handleCopySyncId = () => {
        if (!syncGroupId) return;
        void navigator.clipboard?.writeText(syncGroupId).then(() => {
            setCopied(true);
            toast.success(t('docs.syncedBlock.copiedId'));
            window.setTimeout(() => setCopied(false), 1500);
        });
    };

    const handleUnlink = () => {
        const pos = typeof getPos === 'function' ? getPos() : undefined;
        if (typeof pos !== 'number') return;
        const { state, view } = editor;
        const cur = state.doc.nodeAt(pos);
        if (!cur) return;
        const tr = state.tr.replaceWith(pos, pos + cur.nodeSize, cur.content);
        view.dispatch(tr);
    };

    if (restricted) {
        return (
            <NodeViewWrapper
                data-testid="doc-synced-block"
                data-sync-group-id={syncGroupId || undefined}
                data-restricted="true"
                contentEditable={false}
                className="my-3 flex items-center justify-between gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-subtle)] px-3.5 py-2.5 text-xs text-[var(--text-muted)]"
            >
                <span className="inline-flex items-center gap-2 font-medium">
                    <Lock className="h-3.5 w-3.5 shrink-0" />
                    <span>[Restricted Block]</span>
                </span>
                {editor.isEditable && (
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
                )}
            </NodeViewWrapper>
        );
    }

    const echoReady = typeof window !== 'undefined' && echoIsConfigured();

    return (
        <NodeViewWrapper
            data-testid="doc-synced-block"
            data-sync-group-id={syncGroupId || undefined}
            data-can-edit={canEditBlock ? 'true' : 'false'}
            className={`my-3 rounded-lg border px-3.5 py-2.5 ${
                syncGroupId
                    ? 'border-red-500/35 bg-[var(--bg-surface)]'
                    : 'border-dashed border-[var(--border-default)] bg-[var(--bg-surface)]'
            }`}
        >
            {echoReady && pageId && syncGroupId && (
                <SyncedBlockEchoListener
                    pageId={pageId}
                    syncGroupId={syncGroupId}
                    onRemoteUpdate={(evt) => {
                        if (Array.isArray(evt.content_json)) {
                            applyServerBlocks(evt.content_json);
                        }
                    }}
                />
            )}

            <div
                contentEditable={false}
                className="mb-2 flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-1.5"
            >
                <div className="flex items-center gap-1.5">
                    <Badge variant={syncGroupId ? 'danger' : 'default'} className="gap-1 text-[10px] uppercase">
                        <Link2 className="h-3 w-3" />
                        <span>{t('docs.syncedBlock.badge')}</span>
                    </Badge>
                    {syncGroupId && (
                        <span className="font-mono text-[10px] text-[var(--text-muted)]">{syncGroupId}</span>
                    )}
                    {!canEditBlock && (
                        <Badge variant="outline" className="gap-1 text-[10px]">
                            <Lock className="h-2.5 w-2.5" />
                            <span>{t('docs.syncedBlock.readOnly')}</span>
                        </Badge>
                    )}
                </div>

                <div className="flex items-center gap-1">
                    {!syncGroupId && editor.isEditable && (
                        <>
                            <Button
                                type="button"
                                size="sm"
                                className="h-6 px-2 text-[11px]"
                                disabled={syncing || !pageId}
                                onClick={() => void handleCreateSyncedBlock()}
                            >
                                {t('docs.syncedBlock.enableSync')}
                            </Button>
                            <Popover open={linkOpen} onOpenChange={setLinkOpen}>
                                <PopoverTrigger asChild>
                                    <Button type="button" variant="ghost" size="sm" className="h-6 px-2 text-[11px]">
                                        {t('docs.syncedBlock.linkExisting')}
                                    </Button>
                                </PopoverTrigger>
                                <PopoverContent align="end" className="w-64 space-y-2 p-2.5">
                                    <div className="text-xs font-semibold">{t('docs.syncedBlock.linkExisting')}</div>
                                    <Input
                                        value={linkIdDraft}
                                        onChange={(e) => setLinkIdDraft(e.target.value)}
                                        placeholder="sb_..."
                                        className="h-7 font-mono text-xs"
                                    />
                                    <Button
                                        type="button"
                                        size="sm"
                                        className="h-7 w-full text-xs"
                                        onClick={() => void handleLinkExisting()}
                                    >
                                        {t('docs.syncedBlock.linkButton')}
                                    </Button>
                                </PopoverContent>
                            </Popover>
                        </>
                    )}

                    {syncGroupId && (
                        <>
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="h-6 gap-1 px-2 text-[11px]"
                                onClick={handleCopySyncId}
                            >
                                {copied ? (
                                    <Check className="h-3 w-3 text-[var(--success-fg)]" />
                                ) : (
                                    <Copy className="h-3 w-3" />
                                )}
                                <span className="hidden sm:inline">{t('docs.syncedBlock.copyId')}</span>
                            </Button>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                className="h-6 w-6 text-[var(--text-muted)]"
                                onClick={() => void fetchLatest(syncGroupId)}
                                aria-label={t('common.actions')}
                            >
                                <RefreshCw className={`h-3 w-3 ${syncing ? 'animate-spin' : ''}`} />
                            </Button>
                        </>
                    )}

                    {editor.isEditable && (
                        <>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                className="h-6 w-6 text-[var(--text-muted)]"
                                onClick={handleUnlink}
                                aria-label={t('docs.syncedBlock.unlink')}
                                title={t('docs.syncedBlock.unlink')}
                            >
                                <Unlink className="h-3 w-3" />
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
                        </>
                    )}
                </div>
            </div>

            <div contentEditable={isInteractiveEdit}>
                <NodeViewContent className="min-w-0 [&>*:first-child]:mt-0 [&>*:last-child]:mb-0" />
            </div>
        </NodeViewWrapper>
    );
}

const preventNestedSyncedBlockKey = new PluginKey('preventNestedSyncedBlock');

export const SyncedBlockNode = Node.create({
    name: 'syncedBlock',
    group: 'block',
    content: 'block+',
    defining: true,
    draggable: true,

    addAttributes() {
        return {
            sync_group_id: {
                default: '',
                parseHTML: (el) => el.getAttribute('data-sync-group-id')?.trim() ?? '',
                renderHTML: (attrs) =>
                    attrs.sync_group_id ? { 'data-sync-group-id': String(attrs.sync_group_id).slice(0, 64) } : {},
            },
            source_page_id: {
                default: null,
                parseHTML: (el) => {
                    const n = Number(el.getAttribute('data-source-page-id'));
                    return Number.isFinite(n) && n > 0 ? n : null;
                },
                renderHTML: (attrs) => (attrs.source_page_id ? { 'data-source-page-id': attrs.source_page_id } : {}),
            },
            restricted: {
                default: false,
                parseHTML: (el) => el.getAttribute('data-restricted') === 'true',
                renderHTML: (attrs) => (attrs.restricted ? { 'data-restricted': 'true' } : {}),
            },
            can_edit: {
                default: true,
                parseHTML: (el) => el.getAttribute('data-can-edit') !== 'false',
                renderHTML: (attrs) => ({ 'data-can-edit': attrs.can_edit === false ? 'false' : 'true' }),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div[data-synced-block]' }, { tag: 'div.synced-block' }];
    },

    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-synced-block': 'true', class: 'synced-block' }, HTMLAttributes), 0];
    },

    addProseMirrorPlugins() {
        return [
            new Plugin({
                key: preventNestedSyncedBlockKey,
                filterTransaction(tr) {
                    if (!tr.docChanged) return true;
                    let hasNested = false;
                    tr.doc.descendants((node) => {
                        if (node.type.name === 'syncedBlock') {
                            node.descendants((child) => {
                                if (child.type.name === 'syncedBlock') {
                                    hasNested = true;
                                    return false;
                                }
                                return true;
                            });
                            if (hasNested) return false;
                        }
                        return true;
                    });
                    return !hasNested;
                },
            }),
        ];
    },

    addNodeView() {
        return ReactNodeViewRenderer(SyncedBlockView);
    },
});
