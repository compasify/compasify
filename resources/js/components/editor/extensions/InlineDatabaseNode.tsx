import { usePage } from '@inertiajs/react';
import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { Database, Plus, Settings2, Trash2 } from 'lucide-react';
import { lazy, Suspense, useCallback, useContext, useEffect, useState } from 'react';
import { toast } from 'sonner';
import type { PageDatabaseDto } from '@/components/docs/InlineDatabaseView';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { docsProjectName, docsRequest } from '@/lib/docsApi';
import type { PageSpaceDto } from '@/types/docs';
import { EditableContext, useDocEditorContext } from './DocEditorContext';

const LazyInlineDatabaseView = lazy(() =>
    import('@/components/docs/InlineDatabaseView').then((m) => ({ default: m.InlineDatabaseView })),
);

function InlineDatabaseNodeView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const { pageId } = useDocEditorContext();
    const editable = useContext(EditableContext) ?? editor.isEditable;
    const pageProps = usePage<{ docs?: { space?: { id?: number; key?: string; name?: string } } }>().props;
    const defaultSpaceKey = pageProps?.docs?.space?.key ?? '';

    const databaseId =
        typeof node.attrs.database_id === 'number' && node.attrs.database_id > 0 ? node.attrs.database_id : null;
    const viewId = typeof node.attrs.view_id === 'number' && node.attrs.view_id > 0 ? node.attrs.view_id : null;

    const [pickerOpen, setPickerOpen] = useState(!databaseId);
    const [spaces, setSpaces] = useState<PageSpaceDto[]>([]);
    const [selectedSpaceKey, setSelectedSpaceKey] = useState(defaultSpaceKey);
    const [existingDbs, setExistingDbs] = useState<PageDatabaseDto[]>([]);
    const [newTitle, setNewTitle] = useState('');
    const [creating, setCreating] = useState(false);

    useEffect(() => {
        if (!selectedSpaceKey && defaultSpaceKey) {
            setSelectedSpaceKey(defaultSpaceKey);
        }
    }, [defaultSpaceKey, selectedSpaceKey]);

    const loadSpacesAndDatabases = useCallback(async () => {
        if (!pickerOpen || !editable) return;
        let spaceKey = selectedSpaceKey || defaultSpaceKey;
        if (!spaceKey) {
            const spacesRes = await docsRequest<{ projects?: PageSpaceDto[] }>('GET', '/docs/projects');
            if (spacesRes.ok && spacesRes.data?.projects && spacesRes.data.projects.length > 0) {
                setSpaces(spacesRes.data.projects);
                spaceKey = spacesRes.data.projects[0].key;
                setSelectedSpaceKey(spaceKey);
            }
        } else if (spaces.length === 0) {
            const spacesRes = await docsRequest<{ projects?: PageSpaceDto[] }>('GET', '/docs/projects');
            if (spacesRes.ok && spacesRes.data?.projects) {
                setSpaces(spacesRes.data.projects);
            }
        }
        if (spaceKey) {
            const dbRes = await docsRequest<{ databases?: PageDatabaseDto[] }>(
                'GET',
                `/docs/projects/${encodeURIComponent(spaceKey)}/databases`,
            );
            if (dbRes.ok && dbRes.data?.databases) {
                setExistingDbs(dbRes.data.databases);
            }
        }
    }, [pickerOpen, editable, selectedSpaceKey, defaultSpaceKey, spaces.length]);

    useEffect(() => {
        void loadSpacesAndDatabases();
    }, [loadSpacesAndDatabases]);

    const handleCreateDatabase = async () => {
        const spaceKey = selectedSpaceKey || defaultSpaceKey || spaces[0]?.key;
        if (!spaceKey) {
            toast.error(t('docs.database.noSpace'));
            return;
        }
        const title = newTitle.trim() || t('docs.database.defaultTitle');
        setCreating(true);
        const res = await docsRequest<{ database?: PageDatabaseDto; view?: { id: number } }>(
            'POST',
            `/docs/projects/${encodeURIComponent(spaceKey)}/databases`,
            {
                title,
                source_page_id: pageId,
                // Without columns the table opens on its templates.
                columns_schema: [],
            },
        );
        setCreating(false);
        if (res.ok && res.data?.database) {
            updateAttributes({
                database_id: res.data.database.id,
                view_id: res.data.view?.id ?? null,
            });
            setNewTitle('');
            setPickerOpen(false);
            toast.success(t('docs.database.created'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const actions = editable ? (
        <div className="flex items-center gap-0.5">
            <Popover open={pickerOpen} onOpenChange={setPickerOpen}>
                <PopoverTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-7 w-7 text-[var(--text-secondary)]"
                        aria-label={t('docs.database.configure')}
                    >
                        <Settings2 className="h-3.5 w-3.5" />
                    </Button>
                </PopoverTrigger>
                <PopoverContent align="end" className="w-80 space-y-3 p-3">
                    <div className="text-xs font-semibold text-[var(--text-primary)]">
                        {t('docs.database.configure')}
                    </div>

                    {spaces.length > 1 && (
                        <Select value={selectedSpaceKey} onValueChange={setSelectedSpaceKey}>
                            <SelectTrigger className="h-7 text-xs">
                                <SelectValue placeholder={t('docs.projects.switcherLabel')} />
                            </SelectTrigger>
                            <SelectContent>
                                {spaces.map((s) => (
                                    <SelectItem key={s.id} value={s.key} className="text-xs">
                                        {docsProjectName(s, t)}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    )}

                    <div className="space-y-1.5">
                        <div className="text-[11px] font-semibold text-[var(--text-secondary)]">
                            {t('docs.database.createNew')}
                        </div>
                        <div className="flex items-center gap-1.5">
                            <Input
                                value={newTitle}
                                onChange={(e) => setNewTitle(e.target.value)}
                                placeholder={t('docs.database.titlePlaceholder')}
                                className="h-7 text-xs"
                            />
                            <Button
                                type="button"
                                size="sm"
                                className="h-7 shrink-0 gap-1 text-xs"
                                disabled={creating}
                                onClick={() => void handleCreateDatabase()}
                            >
                                <Plus className="h-3 w-3" />
                                <span>{t('common.create')}</span>
                            </Button>
                        </div>
                    </div>

                    {existingDbs.length > 0 && (
                        <div className="space-y-1">
                            <div className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                {t('docs.database.linkExisting')}
                            </div>
                            <div className="max-h-36 space-y-0.5 overflow-y-auto rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-1">
                                {existingDbs.map((db) => (
                                    <button
                                        key={db.id}
                                        type="button"
                                        onClick={() => {
                                            updateAttributes({ database_id: db.id, view_id: null });
                                            setPickerOpen(false);
                                        }}
                                        className={`flex w-full cursor-pointer items-center gap-2 rounded px-2 py-1 text-left text-xs ${
                                            db.id === databaseId
                                                ? 'bg-[var(--accent-subtle)] font-semibold text-[var(--accent-fg)]'
                                                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                                        }`}
                                    >
                                        <Database className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                        <span className="truncate">{db.title}</span>
                                    </button>
                                ))}
                            </div>
                        </div>
                    )}
                </PopoverContent>
            </Popover>

            <Button
                type="button"
                variant="ghost"
                size="icon"
                className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                onClick={deleteNode}
                aria-label={t('docs.editor.blockMenu.deleteBlock')}
            >
                <Trash2 className="h-3.5 w-3.5" />
            </Button>
        </div>
    ) : null;

    if (!databaseId) {
        return (
            <NodeViewWrapper contentEditable={false}>
                <div
                    data-testid="inline-database-placeholder"
                    className="my-3 flex items-center justify-between gap-2 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-3 text-xs text-[var(--text-secondary)]"
                >
                    <span className="inline-flex items-center gap-2">
                        <Database className="h-4 w-4 text-[var(--accent-fg)]" />
                        <span>{t('docs.database.selectOrCreate')}</span>
                    </span>
                    {actions}
                </div>
            </NodeViewWrapper>
        );
    }

    return (
        <NodeViewWrapper contentEditable={false} data-testid="doc-inline-database" data-database-id={databaseId}>
            <Suspense
                fallback={
                    <div className="my-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4 text-xs text-[var(--text-muted)]">
                        {t('common.loading')}
                    </div>
                }
            >
                <LazyInlineDatabaseView
                    databaseId={databaseId}
                    viewId={viewId}
                    isEditable={editable}
                    onViewChange={(nextViewId) => {
                        if (editable) {
                            updateAttributes({ view_id: nextViewId });
                        }
                    }}
                    headerActions={actions}
                />
            </Suspense>
        </NodeViewWrapper>
    );
}

export const InlineDatabaseNode = Node.create({
    name: 'inlineDatabase',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,

    addAttributes() {
        return {
            database_id: {
                default: null,
                parseHTML: (el) => {
                    const n = Number(el.getAttribute('data-database-id'));
                    return Number.isFinite(n) && n > 0 ? n : null;
                },
                renderHTML: (attrs) => (attrs.database_id ? { 'data-database-id': attrs.database_id } : {}),
            },
            view_id: {
                default: null,
                parseHTML: (el) => {
                    const n = Number(el.getAttribute('data-view-id'));
                    return Number.isFinite(n) && n > 0 ? n : null;
                },
                renderHTML: (attrs) => (attrs.view_id ? { 'data-view-id': attrs.view_id } : {}),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div[data-inline-database]' }, { tag: 'div.inline-database' }];
    },

    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-inline-database': 'true', class: 'inline-database' }, HTMLAttributes)];
    },

    addNodeView() {
        return ReactNodeViewRenderer(InlineDatabaseNodeView);
    },
});
