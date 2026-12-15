import {
    DndContext,
    type DragEndEvent,
    type DragMoveEvent,
    PointerSensor,
    useDraggable,
    useDroppable,
    useSensor,
    useSensors,
} from '@dnd-kit/core';
import { Link, router } from '@inertiajs/react';
import { ChevronRight, EyeOff, FileText, Home, Lock, MoreHorizontal, Plus, Search, Star, Upload } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { isSupportedDocsImportFile, PageImportModal } from '@/components/docs/PageImportModal';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { docsIndexUrl, docsRequest } from '@/lib/docsApi';
import type { DocsIndexPayload, DocsSpace, PageTreeItem } from '@/types/docs';

type TreeNode = PageTreeItem & { children: TreeNode[] };
type TreeFilter = 'all' | 'public' | 'private' | 'favorites' | 'archived';
type DropMode = 'before' | 'after' | 'inside';

export function buildPageTree(items: PageTreeItem[]): TreeNode[] {
    const map = new Map<number, TreeNode>();
    for (const item of items) map.set(item.id, { ...item, children: [] });
    const roots: TreeNode[] = [];
    for (const item of items) {
        const node = map.get(item.id)!;
        const parent = item.parent_id ? map.get(item.parent_id) : undefined;
        if (parent && parent.id !== node.id) parent.children.push(node);
        else roots.push(node);
    }
    return roots;
}

export function ancestorsOf(items: PageTreeItem[], pageId: number): PageTreeItem[] {
    const byId = new Map(items.map((i) => [i.id, i]));
    const chain: PageTreeItem[] = [];
    const seen = new Set<number>();
    let current = byId.get(pageId);
    while (current?.parent_id && !seen.has(current.parent_id)) {
        seen.add(current.parent_id);
        const parent = byId.get(current.parent_id);
        if (!parent) break;
        chain.unshift(parent);
        current = parent;
    }
    return chain;
}

function descendantIds(items: PageTreeItem[], pageId: number): Set<number> {
    const out = new Set<number>();
    const stack = [pageId];
    while (stack.length > 0) {
        const id = stack.pop()!;
        for (const item of items) {
            if (item.parent_id === id && !out.has(item.id)) {
                out.add(item.id);
                stack.push(item.id);
            }
        }
    }
    return out;
}

function TreeRow({
    node,
    depth,
    activePageId,
    expanded,
    onToggle,
    canCreate,
    onCreateChild,
    onImportInto,
    dropTarget,
    draggingId,
}: {
    node: TreeNode;
    depth: number;
    activePageId: number | null;
    expanded: Set<number>;
    onToggle: (id: number) => void;
    canCreate: boolean;
    onCreateChild: (parentId: number) => void;
    onImportInto: (parentId: number) => void;
    dropTarget: { id: number; mode: DropMode } | null;
    draggingId: number | null;
}) {
    const { t } = useTranslation();
    const { attributes, listeners, setNodeRef: setDragRef } = useDraggable({ id: node.id, disabled: !node.can_move });
    const { setNodeRef: setDropRef } = useDroppable({ id: node.id });
    const isOpen = expanded.has(node.id);
    const active = node.id === activePageId;
    const indicator = dropTarget?.id === node.id ? dropTarget.mode : null;

    return (
        <li>
            <div
                ref={(el) => {
                    setDragRef(el);
                    setDropRef(el);
                }}
                {...attributes}
                {...listeners}
                data-testid={`page-tree-item-${node.id}`}
                className={`group relative flex items-center gap-1 rounded-md py-1 pr-1 text-[13px] transition-colors ${
                    active
                        ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                } ${indicator === 'inside' ? 'ring-2 ring-[var(--accent-primary)]' : ''} ${
                    draggingId === node.id ? 'opacity-40' : ''
                }`}
                style={{ paddingLeft: `${depth * 14 + 4}px` }}
            >
                {indicator === 'before' && (
                    <span className="pointer-events-none absolute inset-x-1 -top-px h-0.5 rounded bg-[var(--accent-primary)]" />
                )}
                {indicator === 'after' && (
                    <span className="pointer-events-none absolute inset-x-1 -bottom-px h-0.5 rounded bg-[var(--accent-primary)]" />
                )}
                <button
                    type="button"
                    aria-label={isOpen ? t('docs.editor.collapse') : t('docs.editor.expand')}
                    onClick={() => onToggle(node.id)}
                    className={`flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded hover:bg-[var(--bg-subtle)] ${
                        node.children.length === 0 ? 'invisible' : ''
                    }`}
                >
                    <ChevronRight className={`h-3.5 w-3.5 transition-transform ${isOpen ? 'rotate-90' : ''}`} />
                </button>
                <Link href={node.url} className="flex min-w-0 flex-1 items-center gap-1.5" preserveScroll>
                    {node.icon_emoji ? (
                        <span className="w-4 shrink-0 text-center text-sm leading-none">{node.icon_emoji}</span>
                    ) : (
                        <FileText className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                    )}
                    <span className={`truncate ${node.archived_at ? 'italic text-[var(--text-muted)]' : ''}`}>
                        {node.title || t('docs.untitled')}
                    </span>
                </Link>
                {node.access === 'private' && (
                    <EyeOff
                        className="h-3 w-3 shrink-0 text-[var(--text-muted)]"
                        aria-label={t('docs.access.private')}
                    />
                )}
                {node.is_locked && <Lock className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />}
                {canCreate && !node.archived_at && (
                    <div className="flex shrink-0 items-center opacity-0 focus-within:opacity-100 group-hover:opacity-100">
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <button
                                    type="button"
                                    aria-label={t('docs.tree.addSubPage')}
                                    data-testid={`page-tree-add-child-${node.id}`}
                                    onClick={() => onCreateChild(node.id)}
                                    className="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded hover:bg-[var(--bg-subtle)]"
                                >
                                    <Plus className="h-3.5 w-3.5" />
                                </button>
                            </TooltipTrigger>
                            <TooltipContent>{t('docs.tree.addSubPage')}</TooltipContent>
                        </Tooltip>
                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <button
                                    type="button"
                                    aria-label={t('docs.header.more')}
                                    data-testid={`page-tree-menu-${node.id}`}
                                    onClick={(e) => e.stopPropagation()}
                                    className="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded hover:bg-[var(--bg-subtle)]"
                                >
                                    <MoreHorizontal className="h-3.5 w-3.5" />
                                </button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end" className="w-44">
                                <DropdownMenuItem onSelect={() => onCreateChild(node.id)}>
                                    <Plus className="h-3.5 w-3.5" />
                                    {t('docs.tree.addSubPage')}
                                </DropdownMenuItem>
                                <DropdownMenuItem
                                    onSelect={() => onImportInto(node.id)}
                                    data-testid={`page-tree-import-into-${node.id}`}
                                >
                                    <Upload className="h-3.5 w-3.5" />
                                    {t('docs.tree.importIntoSection')}
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </div>
                )}
            </div>
            {isOpen && node.children.length > 0 && (
                <ul>
                    {node.children.map((child) => (
                        <TreeRow
                            key={child.id}
                            node={child}
                            depth={depth + 1}
                            activePageId={activePageId}
                            expanded={expanded}
                            onToggle={onToggle}
                            canCreate={canCreate}
                            onCreateChild={onCreateChild}
                            onImportInto={onImportInto}
                            dropTarget={dropTarget}
                            draggingId={draggingId}
                        />
                    ))}
                </ul>
            )}
        </li>
    );
}

function RootDropZone({ active }: { active: boolean }) {
    const { t } = useTranslation();
    const { setNodeRef, isOver } = useDroppable({ id: 'root' });
    if (!active) return null;
    return (
        <div
            ref={setNodeRef}
            className={`mt-1 rounded-md border border-dashed px-2 py-2 text-center text-[11px] ${
                isOver
                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                    : 'border-[var(--border-default)] text-[var(--text-muted)]'
            }`}
        >
            {t('docs.tree.dropToRoot')}
        </div>
    );
}

export function PageTreeSidebar({
    space,
    tree,
    activePageId = null,
    canCreate,
    onCreatePage,
}: {
    space: DocsSpace;
    tree: PageTreeItem[];
    activePageId?: number | null;
    canCreate: boolean;
    onCreatePage: (parentId: number | null) => void;
}) {
    const { t } = useTranslation();
    const indexUrl = docsIndexUrl(space.scope, space.project?.id ?? null);
    const [query, setQuery] = useState('');
    const [filter, setFilter] = useState<TreeFilter>('all');
    const [archived, setArchived] = useState<PageTreeItem[] | null>(null);
    const [draggingId, setDraggingId] = useState<number | null>(null);
    const [dropTarget, setDropTarget] = useState<{ id: number; mode: DropMode } | null>(null);
    const [fileDragOver, setFileDragOver] = useState(false);
    const [importState, setImportState] = useState<{
        open: boolean;
        parentId: number | null;
        file: File | null;
    }>({ open: false, parentId: null, file: null });
    const [expanded, setExpanded] = useState<Set<number>>(() => {
        const initial = new Set<number>();
        if (activePageId) {
            for (const a of ancestorsOf(tree, activePageId)) initial.add(a.id);
            initial.add(activePageId);
        }
        return initial;
    });

    useEffect(() => {
        if (!activePageId) return;
        setExpanded((prev) => {
            const next = new Set(prev);
            for (const a of ancestorsOf(tree, activePageId)) next.add(a.id);
            return next;
        });
    }, [activePageId, tree]);

    useEffect(() => {
        if (filter !== 'archived') return;
        let active = true;
        void docsRequest<DocsIndexPayload>('GET', `${indexUrl}?archived=true`).then((res) => {
            if (!active) return;
            if (res.ok && res.data) setArchived(res.data.tree.filter((p) => p.archived_at));
            else setArchived([]);
        });
        return () => {
            active = false;
        };
    }, [filter, indexUrl]);

    const roots = useMemo(() => buildPageTree(tree), [tree]);
    const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }));

    const flatResults = useMemo(() => {
        const q = query.trim().toLowerCase();
        if (filter === 'all' && !q) return null;
        const source = filter === 'archived' ? (archived ?? []) : tree;
        return source.filter((p) => {
            if (filter === 'public' && p.access !== 'public') return false;
            if (filter === 'private' && p.access !== 'private') return false;
            if (filter === 'favorites' && !p.is_favorite) return false;
            return !q || p.title.toLowerCase().includes(q);
        });
    }, [archived, filter, query, tree]);

    const toggle = (id: number) =>
        setExpanded((prev) => {
            const next = new Set(prev);
            if (next.has(id)) next.delete(id);
            else next.add(id);
            return next;
        });

    const computeDrop = (event: DragMoveEvent | DragEndEvent): { id: number; mode: DropMode } | 'root' | null => {
        const { over, active, delta, activatorEvent } = event;
        if (!over) return null;
        if (over.id === 'root') return 'root';
        const targetId = Number(over.id);
        if (targetId === Number(active.id)) return null;
        const startY = 'clientY' in activatorEvent ? (activatorEvent as PointerEvent).clientY : 0;
        const pointerY = startY + delta.y;
        const rel = (pointerY - over.rect.top) / Math.max(over.rect.height, 1);
        const mode: DropMode = rel < 0.3 ? 'before' : rel > 0.7 ? 'after' : 'inside';
        return { id: targetId, mode };
    };

    const handleDragMove = (event: DragMoveEvent) => {
        const drop = computeDrop(event);
        setDropTarget(drop && drop !== 'root' ? drop : null);
    };

    const handleDragEnd = async (event: DragEndEvent) => {
        const drop = computeDrop(event);
        const movingId = Number(event.active.id);
        setDraggingId(null);
        setDropTarget(null);
        if (!drop) return;

        const visibleIds = new Set(tree.map((p) => p.id));
        const effectiveParent = (item: PageTreeItem) =>
            item.parent_id && visibleIds.has(item.parent_id) ? item.parent_id : null;
        let body: Record<string, unknown>;
        if (drop === 'root') {
            const rootSiblings = tree.filter((p) => effectiveParent(p) === null && p.id !== movingId);
            const last = rootSiblings[rootSiblings.length - 1];
            body = { parent_id: null, ...(last ? { after_page_id: last.id } : {}) };
        } else {
            const target = tree.find((p) => p.id === drop.id);
            if (!target) return;
            if (descendantIds(tree, movingId).has(target.id)) {
                toast.error(t('docs.tree.cannotMoveIntoChild'));
                return;
            }
            if (drop.mode === 'inside') {
                const children = tree.filter((p) => p.parent_id === target.id && p.id !== movingId);
                const last = children[children.length - 1];
                body = { parent_id: target.id, ...(last ? { after_page_id: last.id } : {}) };
            } else {
                body = {
                    parent_id: effectiveParent(target),
                    [drop.mode === 'before' ? 'before_page_id' : 'after_page_id']: target.id,
                };
            }
        }

        const res = await docsRequest('PATCH', `/docs/${movingId}/move`, body);
        if (res.ok) {
            if (drop !== 'root' && drop.mode === 'inside') {
                setExpanded((prev) => new Set(prev).add(drop.id));
            }
            router.reload({ only: ['docs'] });
        } else {
            toast.error(res.message ?? t('docs.errors.moveFailed'));
        }
    };

    const filters: { key: TreeFilter; label: string }[] = [
        { key: 'all', label: t('docs.tree.filterAll') },
        { key: 'public', label: t('docs.tree.filterPublic') },
        { key: 'private', label: t('docs.tree.filterPrivate') },
        { key: 'favorites', label: t('docs.tree.filterFavorites') },
        { key: 'archived', label: t('docs.tree.filterArchived') },
    ];

    const hasFileDrag = (e: React.DragEvent) => canCreate && Array.from(e.dataTransfer?.types ?? []).includes('Files');

    return (
        <aside
            data-testid="page-tree-sidebar"
            data-print-hidden
            onDragEnter={(e) => {
                if (!hasFileDrag(e)) return;
                e.preventDefault();
                setFileDragOver(true);
            }}
            onDragOver={(e) => {
                if (!hasFileDrag(e)) return;
                e.preventDefault();
                e.dataTransfer.dropEffect = 'copy';
                if (!fileDragOver) setFileDragOver(true);
            }}
            onDragLeave={(e) => {
                if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                    setFileDragOver(false);
                }
            }}
            onDrop={(e) => {
                if (!hasFileDrag(e)) return;
                e.preventDefault();
                setFileDragOver(false);
                const dropped = e.dataTransfer.files?.[0];
                if (!dropped) return;
                if (!isSupportedDocsImportFile(dropped)) {
                    toast.error(t('docs.import.unsupportedType'));
                    return;
                }
                setImportState({ open: true, parentId: null, file: dropped });
            }}
            className={`relative flex max-h-[50dvh] w-full shrink-0 flex-col self-start border-b border-[var(--border-default)] bg-[var(--bg-surface)] md:sticky md:top-14 md:h-[calc(100dvh-3.5rem)] md:max-h-none md:w-64 md:border-r md:border-b-0 ${
                fileDragOver ? 'ring-2 ring-inset ring-[var(--accent-primary)]' : ''
            }`}
        >
            {fileDragOver && (
                <div
                    data-testid="page-tree-file-dropzone"
                    className="pointer-events-none absolute inset-2 z-20 flex flex-col items-center justify-center gap-2 rounded-lg border-2 border-dashed border-[var(--accent-primary)] bg-[var(--accent-subtle)]/90 px-3 text-center text-xs font-medium text-[var(--accent-fg)]"
                >
                    <Upload className="h-5 w-5" />
                    <span>{t('docs.tree.dropFilesHint')}</span>
                </div>
            )}
            <div className="space-y-2 border-b border-[var(--border-subtle)] p-3">
                <Link
                    href={indexUrl}
                    className="flex items-center gap-2 rounded-md px-1.5 py-1 text-sm font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                >
                    <Home className="h-4 w-4 text-[var(--accent-fg)]" />
                    <span className="truncate">
                        {space.scope === 'project' && space.project
                            ? t('docs.projectDocsOf', { name: space.project.name })
                            : t('docs.workspaceDocs')}
                    </span>
                </Link>
                <div className="relative">
                    <Search className="pointer-events-none absolute left-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                    <Input
                        value={query}
                        onChange={(e) => setQuery(e.target.value)}
                        placeholder={t('docs.tree.searchPlaceholder')}
                        aria-label={t('docs.tree.searchPlaceholder')}
                        data-testid="page-tree-search"
                        className="h-8 pl-7 text-xs"
                    />
                </div>
                <div className="flex flex-wrap gap-1" role="tablist" aria-label={t('docs.tree.filters')}>
                    {filters.map((f) => (
                        <button
                            key={f.key}
                            type="button"
                            role="tab"
                            aria-selected={filter === f.key}
                            data-testid={`page-tree-filter-${f.key}`}
                            onClick={() => setFilter(f.key)}
                            className={`cursor-pointer rounded-full px-2 py-0.5 text-[11px] font-medium transition-colors ${
                                filter === f.key
                                    ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'text-[var(--text-muted)] hover:bg-[var(--bg-hover)]'
                            }`}
                        >
                            {f.label}
                        </button>
                    ))}
                </div>
                {canCreate && (
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="w-full justify-start gap-1.5"
                        onClick={() => onCreatePage(null)}
                        data-testid="page-tree-new-page"
                    >
                        <Plus className="h-3.5 w-3.5" />
                        {t('docs.newPage')}
                    </Button>
                )}
            </div>

            <div className="flex-1 overflow-y-auto p-2">
                {flatResults ? (
                    flatResults.length === 0 ? (
                        <p className="px-2 py-4 text-center text-xs text-[var(--text-muted)]">
                            {filter === 'archived' && archived === null ? t('common.loading') : t('docs.tree.empty')}
                        </p>
                    ) : (
                        <ul className="space-y-0.5">
                            {flatResults.map((p) => (
                                <li key={p.id}>
                                    <Link
                                        href={p.url}
                                        className={`flex items-center gap-1.5 rounded-md px-2 py-1 text-[13px] ${
                                            p.id === activePageId
                                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                        }`}
                                    >
                                        <span className="w-4 shrink-0 text-center text-sm">{p.icon_emoji ?? '📄'}</span>
                                        <span className="truncate">{p.title || t('docs.untitled')}</span>
                                        {p.is_favorite && (
                                            <Star className="ml-auto h-3 w-3 shrink-0 fill-[#E2B203] text-[#E2B203]" />
                                        )}
                                    </Link>
                                </li>
                            ))}
                        </ul>
                    )
                ) : roots.length === 0 ? (
                    <p className="px-2 py-4 text-center text-xs text-[var(--text-muted)]">{t('docs.tree.empty')}</p>
                ) : (
                    <DndContext
                        sensors={sensors}
                        onDragStart={(e) => setDraggingId(Number(e.active.id))}
                        onDragMove={handleDragMove}
                        onDragCancel={() => {
                            setDraggingId(null);
                            setDropTarget(null);
                        }}
                        onDragEnd={(e) => void handleDragEnd(e)}
                    >
                        <ul className="space-y-0.5" data-testid="page-tree">
                            {roots.map((node) => (
                                <TreeRow
                                    key={node.id}
                                    node={node}
                                    depth={0}
                                    activePageId={activePageId}
                                    expanded={expanded}
                                    onToggle={toggle}
                                    canCreate={canCreate}
                                    onCreateChild={(parentId) => onCreatePage(parentId)}
                                    onImportInto={(parentId) => setImportState({ open: true, parentId, file: null })}
                                    dropTarget={dropTarget}
                                    draggingId={draggingId}
                                />
                            ))}
                        </ul>
                        <RootDropZone active={draggingId !== null} />
                    </DndContext>
                )}
            </div>

            {canCreate && (
                <PageImportModal
                    open={importState.open}
                    onOpenChange={(open) => setImportState((prev) => ({ ...prev, open }))}
                    space={space}
                    tree={tree}
                    initialParentId={importState.parentId}
                    initialFile={importState.file}
                />
            )}
        </aside>
    );
}
