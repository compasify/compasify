import { DataTableMenuLabel } from '@/components/docs/DataTableMenuLabel';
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
import { Link, router, usePage } from '@inertiajs/react';
import {
    PenTool,
    Archive,
    ArrowUpDown,
    BadgeCheck,
    BarChart2,
    CheckSquare,
    ChevronDown,
    ChevronRight,
    CopyPlus,
    Database,
    ExternalLink,
    EyeOff,
    Folder,
    FolderInput,
    Home,
    PanelLeftClose,
    Link2,
    Lock,
    MoreHorizontal,
    Newspaper,
    Plus,
    Search,
    Settings,
    ShieldAlert,
    Star,
    Tag,
    Trash2,
    Upload,
    X,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { isSupportedDocsImportFile, PageImportModal } from '@/components/docs/PageImportModal';
import { PageTypeIcon } from '@/components/docs/PageTypeIcon';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { useConfirmedMove } from '@/components/docs/useConfirmedMove';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Combobox } from '@/components/ui/combobox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { docsAnalyticsUrl, docsIndexUrl, docsRequest, docsSpaceUrl, isGuestUser, isUntitled } from '@/lib/docsApi';
import type { SharedPageProps } from '@/types/auth';
import type { DocsIndexPayload, DocsSpace, PageContentType, PageDto, PageSpaceDto, PageTreeItem } from '@/types/docs';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

export type SidebarCreateOptions = {
    contentType?: PageContentType;
    title?: string;
    externalUrl?: string;
};

function canHaveChildren(node: PageTreeItem): boolean {
    return (
        node.content_type !== 'database' &&
        node.content_type !== 'whiteboard' &&
        node.content_type !== 'smart_link' &&
        node.content_type !== 'blog_post'
    );
}

type TreeNode = PageTreeItem & { children: TreeNode[] };
type TreeFilter = 'all' | 'public' | 'private' | 'favorites' | 'archived';
type TreeSort = 'manual' | 'title_asc' | 'updated_desc';
type DropMode = 'before' | 'after' | 'inside';

const WORKSPACE = 'workspace';
const ROOT = 'root';

function sortTreeNodes(nodes: TreeNode[], sort: TreeSort): TreeNode[] {
    if (sort === 'manual') return nodes;
    const compare = (a: TreeNode, b: TreeNode): number => {
        if (sort === 'title_asc') {
            return (a.title || '').localeCompare(b.title || '', undefined, { sensitivity: 'base' });
        }
        return (b.updated_at || '').localeCompare(a.updated_at || '');
    };
    return [...nodes].sort(compare).map((node) => ({
        ...node,
        children: sortTreeNodes(node.children, sort),
    }));
}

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
    bulkMode,
    selectedIds,
    onToggleSelect,
    onCreateChild,
    onOpenSmartLink,
    onImportInto,
    onDuplicate,
    dropTarget,
    draggingId,
    dndEnabled,
}: {
    node: TreeNode;
    depth: number;
    activePageId: number | null;
    expanded: Set<number>;
    onToggle: (id: number) => void;
    canCreate: boolean;
    bulkMode: boolean;
    selectedIds: Set<number>;
    onToggleSelect: (id: number) => void;
    onCreateChild: (parentId: number, options?: SidebarCreateOptions) => void;
    onOpenSmartLink: (parentId: number | null) => void;
    onImportInto: (parentId: number) => void;
    onDuplicate: (item: PageTreeItem) => void;
    dropTarget: { id: number; mode: DropMode } | null;
    draggingId: number | null;
    dndEnabled: boolean;
}) {
    const { t } = useTranslation();
    const {
        attributes,
        listeners,
        setNodeRef: setDragRef,
    } = useDraggable({
        id: node.id,
        disabled: !dndEnabled || !node.can_move,
    });
    const { setNodeRef: setDropRef } = useDroppable({ id: node.id, disabled: !dndEnabled });
    const isOpen = expanded.has(node.id);
    const active = node.id === activePageId;
    const indicator = dropTarget?.id === node.id ? dropTarget.mode : null;
    const checked = selectedIds.has(node.id);

    return (
        <li>
            <div
                ref={(el) => {
                    setDragRef(el);
                    setDropRef(el);
                }}
                {...(dndEnabled ? attributes : {})}
                {...(dndEnabled ? listeners : {})}
                data-testid={`page-tree-item-${node.id}`}
                className={`group relative flex items-center gap-1.5 rounded-md py-1.5 pr-1 text-[13px] transition-colors ${
                    active
                        ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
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
                    className={`flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded hover:bg-[var(--bg-subtle)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] ${
                        node.children.length === 0 ? 'invisible' : ''
                    }`}
                >
                    <ChevronRight className={`h-3.5 w-3.5 transition-transform ${isOpen ? 'rotate-90' : ''}`} />
                </button>
                {bulkMode && (
                    <Checkbox
                        checked={checked}
                        onCheckedChange={() => onToggleSelect(node.id)}
                        onClick={(e) => e.stopPropagation()}
                        aria-label={isUntitled(node.title) ? t('docs.untitled') : node.title}
                        data-testid={`page-tree-checkbox-${node.id}`}
                        className="mr-0.5 shrink-0"
                    />
                )}
                <Link href={node.url} className="flex min-w-0 flex-1 items-center gap-1.5" preserveScroll>
                    <PageTypeIcon iconEmoji={node.icon_emoji} contentType={node.content_type} isOpen={isOpen} />
                    <span className={`truncate ${node.archived_at ? 'italic text-[var(--text-muted)]' : ''}`}>
                        {isUntitled(node.title) ? t('docs.untitled') : node.title}
                    </span>
                </Link>
                {node.access === 'private' && (
                    <EyeOff
                        className="h-3 w-3 shrink-0 text-[var(--text-muted)]"
                        aria-label={t('docs.access.private')}
                    />
                )}
                {node.has_restricted_ancestor && node.access !== 'private' && (
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <ShieldAlert
                                className="h-3 w-3 shrink-0 text-[var(--warning-fg)]"
                                aria-label={t('docs.restrictions.inheritedBadge')}
                            />
                        </TooltipTrigger>
                        <TooltipContent>{t('docs.restrictions.inheritedBadge')}</TooltipContent>
                    </Tooltip>
                )}
                {node.verification_status === 'verified' && (
                    <BadgeCheck
                        className="h-3 w-3 shrink-0 text-[var(--status-done-fg)]"
                        aria-label={t('docs.verification.verifiedBadge')}
                    />
                )}
                {node.is_locked && <Lock className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />}
                {canCreate && !node.archived_at && !bulkMode && (
                    <div className="flex shrink-0 items-center opacity-0 focus-within:opacity-100 group-hover:opacity-100">
                        {canHaveChildren(node) && (
                            <DropdownMenu>
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <DropdownMenuTrigger asChild>
                                            <button
                                                type="button"
                                                aria-label={t('docs.tree.addSubPage')}
                                                data-testid={`page-tree-add-child-${node.id}`}
                                                onClick={(e) => e.stopPropagation()}
                                                className="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded hover:bg-[var(--bg-subtle)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                                            >
                                                <Plus className="h-3.5 w-3.5" />
                                            </button>
                                        </DropdownMenuTrigger>
                                    </TooltipTrigger>
                                    <TooltipContent>{t('docs.tree.addSubPage')}</TooltipContent>
                                </Tooltip>
                                <DropdownMenuContent align="start" className="w-60">
                                    <DropdownMenuItem onSelect={() => onCreateChild(node.id, { contentType: 'page' })}>
                                        <DocsLineIcon className="h-3.5 w-3.5" />
                                        {t('docs.createTypes.page')}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() => onCreateChild(node.id, { contentType: 'database' })}
                                    >
                                        <Database className="h-3.5 w-3.5" />
                                        <DataTableMenuLabel />
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() => onCreateChild(node.id, { contentType: 'whiteboard' })}
                                    >
                                        <PenTool className="h-3.5 w-3.5" />
                                        {t('docs.createTypes.whiteboard')}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem onSelect={() => onOpenSmartLink(node.id)}>
                                        <Link2 className="h-3.5 w-3.5" />
                                        {t('docs.createTypes.smartLink')}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() => onCreateChild(node.id, { contentType: 'folder' })}
                                    >
                                        <Folder className="h-3.5 w-3.5" />
                                        {t('docs.createTypes.folder')}
                                    </DropdownMenuItem>
                                </DropdownMenuContent>
                            </DropdownMenu>
                        )}
                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <button
                                    type="button"
                                    aria-label={t('docs.header.more')}
                                    data-testid={`page-tree-menu-${node.id}`}
                                    onClick={(e) => e.stopPropagation()}
                                    className="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded hover:bg-[var(--bg-subtle)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                                >
                                    <MoreHorizontal className="h-3.5 w-3.5" />
                                </button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end" className="w-44">
                                {canHaveChildren(node) && (
                                    <DropdownMenuItem onSelect={() => onCreateChild(node.id, { contentType: 'page' })}>
                                        <Plus className="h-3.5 w-3.5" />
                                        {t('docs.tree.addSubPage')}
                                    </DropdownMenuItem>
                                )}
                                <DropdownMenuItem
                                    onSelect={() => onDuplicate(node)}
                                    data-testid={`page-tree-duplicate-${node.id}`}
                                >
                                    <CopyPlus className="h-3.5 w-3.5" />
                                    {t('docs.tree.duplicate')}
                                </DropdownMenuItem>
                                {canHaveChildren(node) && (
                                    <DropdownMenuItem
                                        onSelect={() => onImportInto(node.id)}
                                        data-testid={`page-tree-import-into-${node.id}`}
                                    >
                                        <Upload className="h-3.5 w-3.5" />
                                        {t('docs.tree.importIntoSection')}
                                    </DropdownMenuItem>
                                )}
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
                            bulkMode={bulkMode}
                            selectedIds={selectedIds}
                            onToggleSelect={onToggleSelect}
                            onCreateChild={onCreateChild}
                            onOpenSmartLink={onOpenSmartLink}
                            onImportInto={onImportInto}
                            onDuplicate={onDuplicate}
                            dropTarget={dropTarget}
                            draggingId={draggingId}
                            dndEnabled={dndEnabled}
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
    spaces = [],
    tree,
    activePageId = null,
    canCreate,
    canAdminSpace = false,
    onCreatePage,
    onOpenSpaceSettings,
    onCreateSpace,
    onHide,
}: {
    space: DocsSpace;
    spaces?: PageSpaceDto[];
    tree: PageTreeItem[];
    activePageId?: number | null;
    canCreate: boolean;
    canAdminSpace?: boolean;
    onCreatePage: (parentId: number | null, options?: SidebarCreateOptions) => void;
    onOpenSpaceSettings?: () => void;
    onCreateSpace?: () => void;
    onHide: () => void;
}) {
    const { t } = useTranslation();
    const { props: pageProps } = usePage<SharedPageProps>();
    const isGuest = isGuestUser(pageProps.auth);
    const navProjects = isGuest ? [] : (pageProps.navProjects ?? []);
    const indexUrl = docsSpaceUrl(space);
    const [query, setQuery] = useState('');
    const [filter, setFilter] = useState<TreeFilter>('all');
    const [sortMode, setSortMode] = useState<TreeSort>('manual');
    const [archived, setArchived] = useState<PageTreeItem[] | null>(null);
    const [draggingId, setDraggingId] = useState<number | null>(null);
    const [dropTarget, setDropTarget] = useState<{ id: number; mode: DropMode } | null>(null);
    const [fileDragOver, setFileDragOver] = useState(false);
    const [bulkMode, setBulkMode] = useState(false);
    const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());
    const [bulkBusy, setBulkBusy] = useState(false);
    const [bulkDeleteOpen, setBulkDeleteOpen] = useState(false);
    const [bulkMoveOpen, setBulkMoveOpen] = useState(false);
    const currentDestination = useMemo(() => {
        if (spaces.length > 0 && space.id) return `space:${space.id}`;
        return space.scope === 'project' && space.project ? String(space.project.id) : WORKSPACE;
    }, [space.id, space.project, space.scope, spaces.length]);
    const [bulkMoveDest, setBulkMoveDest] = useState(currentDestination);
    const [bulkMoveParent, setBulkMoveParent] = useState(ROOT);
    const [bulkMoveTree, setBulkMoveTree] = useState<PageTreeItem[]>(tree);
    const [duplicateState, setDuplicateState] = useState<{
        open: boolean;
        page: PageTreeItem | null;
        title: string;
        includeSubpages: boolean;
        busy: boolean;
    }>({ open: false, page: null, title: '', includeSubpages: false, busy: false });
    const [importState, setImportState] = useState<{
        open: boolean;
        parentId: number | null;
        file: File | null;
    }>({ open: false, parentId: null, file: null });
    const [smartLinkState, setSmartLinkState] = useState<{
        open: boolean;
        parentId: number | null;
        url: string;
        title: string;
        error: string | null;
    }>({ open: false, parentId: null, url: '', title: '', error: null });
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

    useEffect(() => {
        if (!bulkMoveOpen) return;
        setBulkMoveDest(currentDestination);
        setBulkMoveParent(ROOT);
        setBulkMoveTree(tree);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [bulkMoveOpen]);

    useEffect(() => {
        if (!bulkMoveOpen) return;
        if (bulkMoveDest === currentDestination) {
            setBulkMoveTree(tree);
            return;
        }
        setBulkMoveTree([]);
        let url = docsIndexUrl(bulkMoveDest === WORKSPACE ? 'workspace' : 'project', Number(bulkMoveDest) || null);
        if (bulkMoveDest.startsWith('space:')) {
            const spaceId = Number(bulkMoveDest.slice(6));
            const target = spaces.find((s) => s.id === spaceId);
            if (target) {
                url = docsSpaceUrl({
                    key: target.key,
                    scope: target.project_id ? 'project' : 'workspace',
                    project_id: target.project_id,
                    is_default: target.is_default,
                });
            }
        }
        void docsRequest<DocsIndexPayload>('GET', url).then((res) => {
            if (res.ok && res.data) setBulkMoveTree(res.data.tree);
        });
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [bulkMoveDest, bulkMoveOpen]);

    const roots = useMemo(() => sortTreeNodes(buildPageTree(tree), sortMode), [tree, sortMode]);
    const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }));
    const dndEnabled = sortMode === 'manual' && !bulkMode;

    const flatResults = useMemo(() => {
        const q = query.trim().toLowerCase();
        if (filter === 'all' && !q) return null;
        const source = filter === 'archived' ? (archived ?? []) : tree;
        const filtered = source.filter((p) => {
            if (filter === 'public' && p.access !== 'public') return false;
            if (filter === 'private' && p.access !== 'private') return false;
            if (filter === 'favorites' && !p.is_favorite) return false;
            return !q || p.title.toLowerCase().includes(q);
        });
        if (sortMode === 'title_asc') {
            return [...filtered].sort((a, b) =>
                (a.title || '').localeCompare(b.title || '', undefined, { sensitivity: 'base' }),
            );
        }
        if (sortMode === 'updated_desc') {
            return [...filtered].sort((a, b) => (b.updated_at || '').localeCompare(a.updated_at || ''));
        }
        return filtered;
    }, [archived, filter, query, sortMode, tree]);

    const toggleSelect = (id: number) => {
        setSelectedIds((prev) => {
            const next = new Set(prev);
            if (next.has(id)) next.delete(id);
            else next.add(id);
            return next;
        });
    };

    const openDuplicateDialog = (item: PageTreeItem) => {
        setDuplicateState({
            open: true,
            page: item,
            title: `${isUntitled(item.title) ? t('docs.untitled') : item.title} (${
                t('docs.conflict.copyTitle', { title: '' })
                    .replace(/^\s*\(/, '')
                    .replace(/\)$/, '')
                    .trim() || 'Copy'
            })`,
            includeSubpages: false,
            busy: false,
        });
    };

    const submitDuplicate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!duplicateState.page || duplicateState.busy) return;
        setDuplicateState((prev) => ({ ...prev, busy: true }));
        const res = await docsRequest<PageDto>('POST', `/docs/${duplicateState.page.id}/duplicate`, {
            title: duplicateState.title.trim() || undefined,
            include_subpages: duplicateState.includeSubpages,
        });
        setDuplicateState((prev) => ({ ...prev, busy: false }));
        if (res.ok && res.data) {
            setDuplicateState({ open: false, page: null, title: '', includeSubpages: false, busy: false });
            toast.success(t('docs.tree.duplicatedToast'));
            router.visit(res.data.url);
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const selectedArray = useMemo(() => Array.from(selectedIds), [selectedIds]);

    const bulkMoveExcluded = useMemo(() => {
        const excluded = new Set<number>(selectedArray);
        for (const id of selectedArray) {
            for (const desc of descendantIds(bulkMoveTree, id)) excluded.add(desc);
        }
        return excluded;
    }, [bulkMoveTree, selectedArray]);

    const handleBulkArchive = async () => {
        if (selectedArray.length === 0 || bulkBusy) return;
        setBulkBusy(true);
        const res = await docsRequest<{ ok: boolean; page_ids: number[] }>('POST', '/docs/bulk/archive', {
            page_ids: selectedArray,
            archived: true,
        });
        setBulkBusy(false);
        if (res.ok) {
            toast.success(t('docs.tree.bulkArchivedToast', { count: selectedArray.length }));
            setSelectedIds(new Set());
            setBulkMode(false);
            router.reload({ only: ['docs'] });
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const { move, dialog: moveDialog } = useConfirmedMove();

    const handleBulkMove = async () => {
        if (selectedArray.length === 0 || bulkBusy) return;
        setBulkBusy(true);
        const body: Record<string, unknown> = {
            page_ids: selectedArray,
            parent_id: bulkMoveParent === ROOT ? null : Number(bulkMoveParent),
        };
        if (bulkMoveDest.startsWith('space:')) {
            const spaceId = Number(bulkMoveDest.slice(6));
            const target = spaces.find((s) => s.id === spaceId);
            body.space_id = spaceId;
            if (target?.project_id) {
                body.scope = 'project';
                body.project_id = target.project_id;
            } else {
                body.scope = 'workspace';
            }
        } else {
            body.scope = bulkMoveDest === WORKSPACE ? 'workspace' : 'project';
            if (bulkMoveDest !== WORKSPACE) body.project_id = Number(bulkMoveDest);
        }
        const res = await move<{ ok: boolean }>('POST', '/docs/bulk/move', body);
        setBulkBusy(false);
        if (!res) return;
        if (res.ok) {
            setBulkMoveOpen(false);
            toast.success(t('docs.tree.bulkMovedToast', { count: selectedArray.length }));
            setSelectedIds(new Set());
            setBulkMode(false);
            router.reload({ only: ['docs'] });
        } else {
            toast.error(res.message ?? t('docs.errors.moveFailed'));
        }
    };

    const handleBulkDelete = async () => {
        if (selectedArray.length === 0 || bulkBusy) return;
        setBulkBusy(true);
        const res = await docsRequest<{ ok: boolean; page_ids: number[] }>('POST', '/docs/bulk/delete', {
            page_ids: selectedArray,
        });
        setBulkBusy(false);
        setBulkDeleteOpen(false);
        if (res.ok) {
            toast.success(t('docs.tree.bulkDeletedToast', { count: selectedArray.length }));
            const deletedActive =
                activePageId !== null &&
                (selectedIds.has(activePageId) ||
                    selectedArray.some((id) => descendantIds(tree, id).has(activePageId)));
            setSelectedIds(new Set());
            setBulkMode(false);
            if (deletedActive) {
                router.visit(indexUrl);
            } else {
                router.reload({ only: ['docs'] });
            }
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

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

        const res = await move('PATCH', `/docs/${movingId}/move`, body);
        if (!res) return;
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
            className={`relative flex max-h-[50dvh] w-full shrink-0 flex-col border-b border-[var(--border-default)] bg-[var(--bg-surface)] md:h-full md:max-h-none md:w-64 md:border-r md:border-b-0 ${
                fileDragOver ? 'ring-2 ring-inset ring-[var(--accent-primary)]' : ''
            }`}
        >
            {moveDialog}
            {fileDragOver && (
                <div
                    data-testid="page-tree-file-dropzone"
                    className="pointer-events-none absolute inset-2 z-20 flex flex-col items-center justify-center gap-2 rounded-lg border-2 border-dashed border-[var(--accent-primary)] bg-[var(--accent-subtle)]/90 px-3 text-center text-xs font-medium text-[var(--accent-fg)]"
                >
                    <Upload className="h-5 w-5" />
                    <span>{t('docs.tree.dropFilesHint')}</span>
                </div>
            )}
            <div className="shrink-0 space-y-2 border-b border-[var(--border-subtle)] px-2.5 py-2.5">
                <div className="flex items-center gap-1">
                    <Link
                        href={indexUrl}
                        className="flex min-w-0 flex-1 items-center gap-2 rounded-md px-1.5 py-1 text-[13px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                    >
                        {space.icon_emoji ? (
                            <span className="text-base leading-none">{space.icon_emoji}</span>
                        ) : (
                            <Home className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                        )}
                        <span className="truncate">
                            {space.name ??
                                (space.scope === 'project' && space.project
                                    ? t('docs.projectDocsOf', { name: space.project.name })
                                    : t('docs.workspaceDocs'))}
                        </span>
                    </Link>
                    {(spaces.length > 0 || onCreateSpace || (canAdminSpace && onOpenSpaceSettings)) && (
                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    className="h-7 w-7 shrink-0"
                                    aria-label={t('docs.spaces.switcherLabel')}
                                    data-testid="space-switcher-trigger"
                                >
                                    <ChevronDown className="h-3.5 w-3.5" />
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end" className="w-60">
                                {spaces.map((s) => (
                                    <DropdownMenuItem
                                        key={s.id}
                                        onSelect={() => router.visit(s.url ?? docsSpaceUrl(s))}
                                        data-testid={`space-switch-item-${s.key}`}
                                    >
                                        <span className="w-4 text-center">{s.icon_emoji ?? '📚'}</span>
                                        <span className="min-w-0 flex-1 truncate">{s.name}</span>
                                        <span className="font-mono text-[10px] text-[var(--text-muted)]">{s.key}</span>
                                    </DropdownMenuItem>
                                ))}
                                {!isGuest && (onCreateSpace || (canAdminSpace && onOpenSpaceSettings)) && (
                                    <>
                                        {spaces.length > 0 && <DropdownMenuSeparator />}
                                        {canAdminSpace && onOpenSpaceSettings && (
                                            <DropdownMenuItem
                                                onSelect={onOpenSpaceSettings}
                                                data-testid="sidebar-space-settings"
                                            >
                                                <Settings className="h-3.5 w-3.5" />
                                                {t('docs.spaces.manageSpace')}
                                            </DropdownMenuItem>
                                        )}
                                        {onCreateSpace && (
                                            <DropdownMenuItem
                                                onSelect={onCreateSpace}
                                                data-testid="sidebar-create-space"
                                            >
                                                <Plus className="h-3.5 w-3.5" />
                                                {t('docs.spaces.createSpace')}
                                            </DropdownMenuItem>
                                        )}
                                    </>
                                )}
                            </DropdownMenuContent>
                        </DropdownMenu>
                    )}
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-7 w-7 shrink-0 max-md:hidden"
                        title={t('docs.tree.hide')}
                        aria-label={t('docs.tree.hide')}
                        onClick={onHide}
                        data-testid="docs-tree-hide"
                    >
                        <PanelLeftClose className="h-3.5 w-3.5" />
                    </Button>
                </div>
                <div className="relative">
                    <Search className="pointer-events-none absolute left-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                    <Input
                        value={query}
                        onChange={(e) => setQuery(e.target.value)}
                        placeholder={t('docs.tree.searchPlaceholder')}
                        aria-label={t('docs.tree.searchPlaceholder')}
                        data-testid="page-tree-search"
                        className="h-8 bg-[var(--bg-canvas)] pl-7 pr-7 text-xs"
                    />
                    {query.length > 0 && (
                        <button
                            type="button"
                            onClick={() => setQuery('')}
                            aria-label={t('docs.database.clear')}
                            className="absolute right-1.5 top-1/2 flex h-5 w-5 -translate-y-1/2 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                        >
                            <X className="h-3 w-3" />
                        </button>
                    )}
                </div>
                <div
                    className="flex items-center gap-0.5 overflow-x-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-0.5 scrollbar-none"
                    role="tablist"
                    aria-label={t('docs.tree.filters')}
                >
                    {filters.map((f) => (
                        <button
                            key={f.key}
                            type="button"
                            role="tab"
                            aria-selected={filter === f.key}
                            data-testid={`page-tree-filter-${f.key}`}
                            onClick={() => setFilter(f.key)}
                            className={`shrink-0 cursor-pointer whitespace-nowrap rounded px-2 py-1 text-[11px] font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] ${
                                filter === f.key
                                    ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            {f.label}
                        </button>
                    ))}
                </div>
            </div>

            <div className="flex shrink-0 items-center justify-between gap-1 px-2.5 pt-2 pb-1">
                <div className="flex min-w-0 items-center gap-1.5">
                    <span className="truncate text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                        {t('docs.nav')}
                    </span>
                    {tree.length > 0 && (
                        <span className="text-[11px] font-medium text-[var(--text-muted)] tabular-nums">
                            {tree.length}
                        </span>
                    )}
                </div>
                <div className="flex shrink-0 items-center gap-0.5">
                    <Select value={sortMode} onValueChange={(v) => setSortMode(v as TreeSort)}>
                        <SelectTrigger
                            className="h-7 w-auto gap-1 border-transparent bg-transparent px-1.5 text-[11px] text-[var(--text-muted)] shadow-none hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                            aria-label={t('docs.tree.sortOrder')}
                            data-testid="page-tree-sort"
                        >
                            <ArrowUpDown className="h-3 w-3 shrink-0" />
                        </SelectTrigger>
                        <SelectContent align="end">
                            <SelectItem value="manual" className="text-xs">
                                {t('docs.tree.sortOrder')}
                            </SelectItem>
                            <SelectItem value="title_asc" className="text-xs">
                                {t('docs.tree.sortTitleAsc')}
                            </SelectItem>
                            <SelectItem value="updated_desc" className="text-xs">
                                {t('docs.tree.sortUpdatedDesc')}
                            </SelectItem>
                        </SelectContent>
                    </Select>
                    {canCreate && (
                        <>
                            <Tooltip>
                                <TooltipTrigger asChild>
                                    <Button
                                        type="button"
                                        size="icon"
                                        variant={bulkMode ? 'secondary' : 'ghost'}
                                        className="h-7 w-7 shrink-0"
                                        onClick={() => {
                                            setBulkMode((v) => !v);
                                            setSelectedIds(new Set());
                                        }}
                                        aria-label={
                                            bulkMode ? t('docs.tree.cancelSelection') : t('docs.tree.selectPages')
                                        }
                                        aria-pressed={bulkMode}
                                        data-testid="page-tree-bulk-toggle"
                                    >
                                        {bulkMode ? (
                                            <X className="h-3.5 w-3.5" />
                                        ) : (
                                            <CheckSquare className="h-3.5 w-3.5" />
                                        )}
                                    </Button>
                                </TooltipTrigger>
                                <TooltipContent>
                                    {bulkMode ? t('docs.tree.cancelSelection') : t('docs.tree.selectPages')}
                                </TooltipContent>
                            </Tooltip>
                            <DropdownMenu>
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <DropdownMenuTrigger asChild>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                className="h-7 w-7 shrink-0"
                                                aria-label={t('docs.createTypes.createButton')}
                                                data-testid="page-tree-new-page"
                                            >
                                                <Plus className="h-3.5 w-3.5" />
                                            </Button>
                                        </DropdownMenuTrigger>
                                    </TooltipTrigger>
                                    <TooltipContent>{t('docs.createTypes.createButton')}</TooltipContent>
                                </Tooltip>
                                <DropdownMenuContent align="end" className="w-60">
                                    <DropdownMenuItem
                                        onSelect={() => onCreatePage(null, { contentType: 'page' })}
                                        data-testid="page-tree-create-page"
                                    >
                                        <DocsLineIcon className="h-3.5 w-3.5" />
                                        {t('docs.createTypes.page')}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() => onCreatePage(null, { contentType: 'database' })}
                                        data-testid="page-tree-create-database"
                                    >
                                        <Database className="h-3.5 w-3.5" />
                                        <DataTableMenuLabel />
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() => onCreatePage(null, { contentType: 'whiteboard' })}
                                    >
                                        <PenTool className="h-3.5 w-3.5" />
                                        {t('docs.createTypes.whiteboard')}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() =>
                                            setSmartLinkState({
                                                open: true,
                                                parentId: null,
                                                url: '',
                                                title: '',
                                                error: null,
                                            })
                                        }
                                        data-testid="page-tree-create-smart-link"
                                    >
                                        <Link2 className="h-3.5 w-3.5" />
                                        {t('docs.createTypes.smartLink')}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() => onCreatePage(null, { contentType: 'folder' })}
                                        data-testid="page-tree-create-folder"
                                    >
                                        <Folder className="h-3.5 w-3.5" />
                                        {t('docs.createTypes.folder')}
                                    </DropdownMenuItem>
                                    <DropdownMenuSeparator />
                                    <DropdownMenuItem
                                        onSelect={() => onCreatePage(null, { contentType: 'blog_post' })}
                                        data-testid="page-tree-create-blog-post"
                                    >
                                        <Newspaper className="h-3.5 w-3.5" />
                                        {t('docs.createTypes.blogPost')}
                                    </DropdownMenuItem>
                                </DropdownMenuContent>
                            </DropdownMenu>
                        </>
                    )}
                </div>
            </div>

            {bulkMode && selectedIds.size > 0 && (
                <div
                    data-testid="page-tree-bulk-bar"
                    className="flex flex-wrap items-center justify-between gap-1 border-b border-[var(--border-subtle)] bg-[var(--accent-subtle)]/50 px-2.5 py-1.5"
                >
                    <span className="text-[11px] font-semibold text-[var(--accent-fg)]">
                        {t('docs.tree.selectedCount', { count: selectedIds.size })}
                    </span>
                    <div className="flex items-center gap-0.5">
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    className="h-6 w-6"
                                    disabled={bulkBusy}
                                    onClick={() => void handleBulkArchive()}
                                    aria-label={t('docs.tree.bulkArchive')}
                                    data-testid="page-tree-bulk-archive"
                                >
                                    <Archive className="h-3.5 w-3.5" />
                                </Button>
                            </TooltipTrigger>
                            <TooltipContent>{t('docs.tree.bulkArchive')}</TooltipContent>
                        </Tooltip>
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    className="h-6 w-6"
                                    disabled={bulkBusy}
                                    onClick={() => setBulkMoveOpen(true)}
                                    aria-label={t('docs.tree.bulkMove')}
                                    data-testid="page-tree-bulk-move"
                                >
                                    <FolderInput className="h-3.5 w-3.5" />
                                </Button>
                            </TooltipTrigger>
                            <TooltipContent>{t('docs.tree.bulkMove')}</TooltipContent>
                        </Tooltip>
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    className="h-6 w-6 text-[var(--danger-fg)] hover:bg-[var(--danger-bg)]"
                                    disabled={bulkBusy}
                                    onClick={() => setBulkDeleteOpen(true)}
                                    aria-label={t('docs.tree.bulkDelete')}
                                    data-testid="page-tree-bulk-delete"
                                >
                                    <Trash2 className="h-3.5 w-3.5" />
                                </Button>
                            </TooltipTrigger>
                            <TooltipContent>{t('docs.tree.bulkDelete')}</TooltipContent>
                        </Tooltip>
                    </div>
                </div>
            )}

            <div className="min-h-0 flex-1 overflow-y-auto px-2 py-1 scrollbar-thin">
                {flatResults ? (
                    flatResults.length === 0 ? (
                        <p className="px-2 py-4 text-center text-xs text-[var(--text-muted)]">
                            {filter === 'archived' && archived === null ? t('common.loading') : t('docs.tree.empty')}
                        </p>
                    ) : (
                        <ul className="space-y-0.5">
                            {flatResults.map((p) => (
                                <li key={p.id}>
                                    <div
                                        className={`flex items-center gap-1.5 rounded-md px-2 py-1.5 text-[13px] transition-colors ${
                                            p.id === activePageId
                                                ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
                                        }`}
                                    >
                                        {bulkMode && (
                                            <Checkbox
                                                checked={selectedIds.has(p.id)}
                                                onCheckedChange={() => toggleSelect(p.id)}
                                                aria-label={isUntitled(p.title) ? t('docs.untitled') : p.title}
                                                data-testid={`page-tree-checkbox-${p.id}`}
                                                className="shrink-0"
                                            />
                                        )}
                                        <Link href={p.url} className="flex min-w-0 flex-1 items-center gap-1.5">
                                            <PageTypeIcon iconEmoji={p.icon_emoji} contentType={p.content_type} />
                                            <span className="truncate">
                                                {isUntitled(p.title) ? t('docs.untitled') : p.title}
                                            </span>
                                            {p.is_favorite && (
                                                <Star className="ml-auto h-3 w-3 shrink-0 fill-amber-400 text-amber-400" />
                                            )}
                                        </Link>
                                    </div>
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
                                    bulkMode={bulkMode}
                                    selectedIds={selectedIds}
                                    onToggleSelect={toggleSelect}
                                    onCreateChild={(parentId, opts) => onCreatePage(parentId, opts)}
                                    onOpenSmartLink={(parentId) =>
                                        setSmartLinkState({
                                            open: true,
                                            parentId,
                                            url: '',
                                            title: '',
                                            error: null,
                                        })
                                    }
                                    onImportInto={(parentId) => setImportState({ open: true, parentId, file: null })}
                                    onDuplicate={openDuplicateDialog}
                                    dropTarget={dropTarget}
                                    draggingId={draggingId}
                                    dndEnabled={dndEnabled}
                                />
                            ))}
                        </ul>
                        <RootDropZone active={draggingId !== null} />
                    </DndContext>
                )}
                {canCreate && !bulkMode && !flatResults && (
                    <div className="mt-1.5 pb-1">
                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <button
                                    type="button"
                                    data-testid="page-tree-create-menu"
                                    className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-[13px] font-medium text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                                >
                                    <Plus className="h-3.5 w-3.5 shrink-0" />
                                    <span>{t('docs.createTypes.createButton')}</span>
                                </button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="start" className="w-52">
                                <DropdownMenuItem onSelect={() => onCreatePage(null, { contentType: 'page' })}>
                                    <DocsLineIcon className="h-3.5 w-3.5" />
                                    {t('docs.createTypes.page')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => onCreatePage(null, { contentType: 'database' })}>
                                    <Database className="h-3.5 w-3.5" />
                                    {t('docs.createTypes.database')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => onCreatePage(null, { contentType: 'whiteboard' })}>
                                    <PenTool className="h-3.5 w-3.5" />
                                    {t('docs.createTypes.whiteboard')}
                                </DropdownMenuItem>
                                <DropdownMenuItem
                                    onSelect={() =>
                                        setSmartLinkState({
                                            open: true,
                                            parentId: null,
                                            url: '',
                                            title: '',
                                            error: null,
                                        })
                                    }
                                >
                                    <Link2 className="h-3.5 w-3.5" />
                                    {t('docs.createTypes.smartLink')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => onCreatePage(null, { contentType: 'folder' })}>
                                    <Folder className="h-3.5 w-3.5" />
                                    {t('docs.createTypes.folder')}
                                </DropdownMenuItem>
                                <DropdownMenuSeparator />
                                <DropdownMenuItem onSelect={() => onCreatePage(null, { contentType: 'blog_post' })}>
                                    <Newspaper className="h-3.5 w-3.5" />
                                    {t('docs.createTypes.blogPost')}
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </div>
                )}
            </div>

            {(!isGuest || (Array.isArray(space.sidebar_links) && space.sidebar_links.length > 0)) && (
                <div className="shrink-0 space-y-0.5 border-t border-[var(--border-subtle)] px-2 py-2">
                    {!isGuest && (
                        <>
                            <Link
                                href={`${indexUrl}${indexUrl.includes('?') ? '&' : '?'}tab=blog`}
                                className="flex items-center gap-2 rounded-md px-2 py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                data-testid="sidebar-blog-link"
                            >
                                <Newspaper className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                <span className="truncate">{t('docs.spaces.blogTab')}</span>
                            </Link>
                            <Link
                                href="/docs/labels"
                                className="flex items-center gap-2 rounded-md px-2 py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                data-testid="sidebar-labels-link"
                            >
                                <Tag className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                <span className="truncate">{t('docs.spaces.labelsDirectory')}</span>
                            </Link>
                            <Link
                                href={docsAnalyticsUrl(space)}
                                className="flex items-center gap-2 rounded-md px-2 py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                data-testid="sidebar-analytics-link"
                            >
                                <BarChart2 className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                <span className="truncate">{t('docs.spaces.analyticsLink')}</span>
                            </Link>
                        </>
                    )}
                    {Array.isArray(space.sidebar_links) &&
                        space.sidebar_links.map((slink) => (
                            <a
                                key={slink.id}
                                href={slink.url}
                                target={slink.url.startsWith('http') ? '_blank' : undefined}
                                rel={slink.url.startsWith('http') ? 'noopener noreferrer' : undefined}
                                className="flex items-center gap-2 rounded-md px-2 py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                            >
                                <ExternalLink className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                <span className="truncate">{slink.label}</span>
                            </a>
                        ))}
                    {space.scope === 'workspace' && !isGuest && (
                        <Link
                            href={space.key ? `/docs/trash?space=${encodeURIComponent(space.key)}` : '/docs/trash'}
                            data-testid="page-tree-trash-link"
                            className="flex items-center gap-2 rounded-md px-2 py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                        >
                            <Trash2 className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                            <span className="truncate">{t('docs.tree.workspaceTrash')}</span>
                        </Link>
                    )}
                </div>
            )}

            <Dialog
                open={duplicateState.open}
                onOpenChange={(open) => !open && setDuplicateState((prev) => ({ ...prev, open: false }))}
            >
                <DialogContent className="max-w-md" data-testid="duplicate-page-modal">
                    <DialogHeader>
                        <DialogTitle>{t('docs.header.duplicateTitle')}</DialogTitle>
                        <DialogDescription>{t('docs.header.duplicateDesc')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={(e) => void submitDuplicate(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label htmlFor="duplicate-page-title">{t('docs.banner.titleLabel')}</Label>
                            <Input
                                id="duplicate-page-title"
                                value={duplicateState.title}
                                maxLength={500}
                                onChange={(e) => setDuplicateState((prev) => ({ ...prev, title: e.target.value }))}
                                data-testid="duplicate-page-title-input"
                            />
                        </div>
                        <div className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
                            <span className="text-xs font-medium text-[var(--text-primary)]">
                                {t('docs.header.duplicateSubpages')}
                            </span>
                            <Switch
                                checked={duplicateState.includeSubpages}
                                onCheckedChange={(checked) =>
                                    setDuplicateState((prev) => ({ ...prev, includeSubpages: checked }))
                                }
                                aria-label={t('docs.header.duplicateSubpages')}
                                data-testid="duplicate-page-subpages-switch"
                            />
                        </div>
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button
                                type="button"
                                variant="ghost"
                                onClick={() => setDuplicateState((prev) => ({ ...prev, open: false }))}
                            >
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={duplicateState.busy} data-testid="duplicate-page-submit">
                                {t('docs.tree.duplicate')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={bulkMoveOpen} onOpenChange={setBulkMoveOpen}>
                <DialogContent className="max-w-md" data-testid="bulk-move-modal">
                    <DialogHeader>
                        <DialogTitle>{t('docs.tree.bulkMove')}</DialogTitle>
                        <DialogDescription>{t('docs.move.description')}</DialogDescription>
                    </DialogHeader>
                    <div className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('docs.move.destination')}</Label>
                            <Combobox
                                options={
                                    spaces.length > 0
                                        ? spaces.map((s) => ({
                                              value: `space:${s.id}`,
                                              label: `${s.icon_emoji ?? '📚'} ${s.name} (${s.key})`,
                                              keywords: s.key,
                                          }))
                                        : [
                                              { value: WORKSPACE, label: t('docs.workspaceDocs') },
                                              ...navProjects.map((p) => ({
                                                  value: String(p.id),
                                                  label: `${p.name} (${p.key})`,
                                                  keywords: p.key,
                                              })),
                                          ]
                                }
                                value={bulkMoveDest}
                                onValueChange={(v) => {
                                    setBulkMoveDest(v);
                                    setBulkMoveParent(ROOT);
                                }}
                                searchPlaceholder={t('common.search')}
                                emptyText={t('common.noResults')}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('docs.move.parent')}</Label>
                            <Combobox
                                options={[
                                    { value: ROOT, label: t('docs.move.topLevel') },
                                    ...bulkMoveTree
                                        .filter(
                                            (p) =>
                                                !bulkMoveExcluded.has(p.id) &&
                                                !p.archived_at &&
                                                p.content_type !== 'blog_post',
                                        )
                                        .map((p) => ({
                                            value: String(p.id),
                                            label: isUntitled(p.title) ? t('docs.untitled') : p.title,
                                            icon: (
                                                <PageTypeIcon iconEmoji={p.icon_emoji} contentType={p.content_type} />
                                            ),
                                        })),
                                ]}
                                value={bulkMoveParent}
                                onValueChange={setBulkMoveParent}
                                searchPlaceholder={t('common.search')}
                                emptyText={t('common.noResults')}
                            />
                        </div>
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="ghost" onClick={() => setBulkMoveOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="button"
                                disabled={bulkBusy}
                                onClick={() => void handleBulkMove()}
                                data-testid="bulk-move-submit"
                            >
                                {t('docs.move.submit')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            <AlertDialog open={bulkDeleteOpen} onOpenChange={setBulkDeleteOpen}>
                <AlertDialogContent data-testid="bulk-delete-dialog">
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.tree.bulkDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('docs.tree.bulkDeleteDesc', { count: selectedIds.size })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void handleBulkDelete()} data-testid="bulk-delete-confirm">
                            {t('docs.tree.bulkDelete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            {canCreate && (
                <>
                    <Dialog
                        open={smartLinkState.open}
                        onOpenChange={(open) => setSmartLinkState((prev) => ({ ...prev, open, error: null }))}
                    >
                        <DialogContent className="sm:max-w-md" data-testid="create-smart-link-dialog">
                            <DialogHeader>
                                <DialogTitle>{t('docs.createTypes.smartLinkDialogTitle')}</DialogTitle>
                                <DialogDescription>{t('docs.createTypes.smartLinkDialogDesc')}</DialogDescription>
                            </DialogHeader>
                            <form
                                className="space-y-3"
                                onSubmit={(e) => {
                                    e.preventDefault();
                                    const trimmedUrl = smartLinkState.url.trim();
                                    if (!/^https?:\/\//i.test(trimmedUrl)) {
                                        setSmartLinkState((prev) => ({
                                            ...prev,
                                            error: t('docs.createTypes.smartLinkInvalidUrl'),
                                        }));
                                        return;
                                    }
                                    const parentId = smartLinkState.parentId;
                                    const trimmedTitle = smartLinkState.title.trim();
                                    setSmartLinkState({ open: false, parentId: null, url: '', title: '', error: null });
                                    onCreatePage(parentId, {
                                        contentType: 'smart_link',
                                        externalUrl: trimmedUrl,
                                        title: trimmedTitle || undefined,
                                    });
                                }}
                            >
                                <div className="space-y-1.5">
                                    <Label htmlFor="smart-link-url">{t('docs.createTypes.smartLinkUrlLabel')}</Label>
                                    <Input
                                        id="smart-link-url"
                                        type="url"
                                        autoFocus
                                        placeholder={t('docs.createTypes.smartLinkUrlPlaceholder')}
                                        value={smartLinkState.url}
                                        onChange={(e) =>
                                            setSmartLinkState((prev) => ({
                                                ...prev,
                                                url: e.target.value,
                                                error: null,
                                            }))
                                        }
                                        data-testid="smart-link-url-input"
                                    />
                                    {smartLinkState.error && (
                                        <p className="text-xs text-[var(--danger-fg)]">{smartLinkState.error}</p>
                                    )}
                                </div>
                                <div className="space-y-1.5">
                                    <Label htmlFor="smart-link-title">
                                        {t('docs.createTypes.smartLinkTitleLabel')}
                                    </Label>
                                    <Input
                                        id="smart-link-title"
                                        placeholder={t('docs.createTypes.smartLinkTitlePlaceholder')}
                                        value={smartLinkState.title}
                                        onChange={(e) =>
                                            setSmartLinkState((prev) => ({ ...prev, title: e.target.value }))
                                        }
                                        data-testid="smart-link-title-input"
                                    />
                                </div>
                                <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        onClick={() => setSmartLinkState((prev) => ({ ...prev, open: false }))}
                                    >
                                        {t('common.cancel')}
                                    </Button>
                                    <Button type="submit" data-testid="smart-link-submit">
                                        {t('docs.createTypes.createAction')}
                                    </Button>
                                </div>
                            </form>
                        </DialogContent>
                    </Dialog>
                    <PageImportModal
                        open={importState.open}
                        onOpenChange={(open) => setImportState((prev) => ({ ...prev, open }))}
                        space={space}
                        spaceId={space.id}
                        spaceKey={space.key}
                        tree={tree}
                        initialParentId={importState.parentId}
                        initialFile={importState.file}
                    />
                </>
            )}
        </aside>
    );
}
