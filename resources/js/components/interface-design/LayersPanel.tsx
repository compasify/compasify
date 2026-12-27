import type { SceneNode } from '@open-pencil/scene-graph';
import { isPageDivider, usePageList } from '@open-pencil/vue/primitives/PageList';
import { useLayerDrag } from '@open-pencil/vue/primitives/LayerTree';
import { useVirtualizer } from '@tanstack/react-virtual';
import {
    ChevronRight,
    Circle,
    Component,
    Diamond,
    Eye,
    EyeOff,
    Frame,
    Group,
    Image,
    LayoutGrid,
    Lock,
    LockOpen,
    type LucideIcon,
    Minus,
    PenTool,
    Plus,
    Search,
    Square,
    SquareDashed,
    Star,
    StickyNote,
    Trash2,
    Triangle,
    Type,
    X,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { shallowRef } from 'vue';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { observed, useEngine, useInterfaceEditor } from './engine';
import { IconButton, Section } from './fields';

const ICONS: Record<string, LucideIcon> = {
    FRAME: Frame,
    SECTION: SquareDashed,
    GROUP: Group,
    COMPONENT: Component,
    COMPONENT_SET: LayoutGrid,
    INSTANCE: Diamond,
    TEXT: Type,
    ELLIPSE: Circle,
    POLYGON: Triangle,
    STAR: Star,
    LINE: Minus,
    VECTOR: PenTool,
    STICKY: StickyNote,
    RECTANGLE: Square,
};
const INDENT = 14;
const ROW = 28;

interface Row {
    node: SceneNode;
    level: number;
    hasChildren: boolean;
    open: boolean;
}

function NameInput({ value, onDone }: { value: string; onDone: (name: string | null) => void }) {
    const { t } = useTranslation();
    const left = useRef(false);
    const leave = (name: string | null) => {
        if (left.current) return;
        left.current = true;
        onDone(name?.trim() || null);
    };
    return (
        <input
            autoFocus
            aria-label={t('interface.rename')}
            defaultValue={value}
            className="h-6 w-full min-w-0 rounded border border-[var(--accent-primary)] bg-[var(--bg-canvas)] px-1 text-xs text-[var(--text-primary)] outline-none"
            onFocus={(event) => event.target.select()}
            onClick={(event) => event.stopPropagation()}
            onBlur={(event) => leave(event.target.value)}
            onKeyDown={(event) => {
                event.stopPropagation();
                if (event.key === 'Enter') leave(event.currentTarget.value);
                if (event.key === 'Escape') leave(null);
            }}
        />
    );
}

const Pages = observed(function Pages({ editable }: { editable: boolean }) {
    const { t } = useTranslation();
    const { pages, currentPageId, switchPage, addPage, deletePage, renamePage } = useEngine(usePageList);
    const [renaming, setRenaming] = useState<string | null>(null);
    const canDelete = editable && pages.value.length > 1;
    return (
        <Section
            title={t('interface.pages.title')}
            actions={
                editable && (
                    <IconButton
                        icon={Plus}
                        label={t('interface.pages.add')}
                        onClick={() =>
                            void switchPage(addPage(t('interface.pages.name', { number: pages.value.length + 1 })))
                        }
                    />
                )
            }
        >
            <ul className="-mx-1.5 max-h-40 overflow-y-auto scrollbar-thin">
                {pages.value.map((page) => (
                    <li key={page.id} className="group relative">
                        {renaming === page.id ? (
                            <NameInput
                                value={page.name}
                                onDone={(name) => {
                                    setRenaming(null);
                                    if (name) renamePage(page.id, name);
                                }}
                            />
                        ) : isPageDivider(page) ? (
                            <hr className="my-1.5 border-[var(--border-default)]" />
                        ) : (
                            <button
                                type="button"
                                aria-current={page.id === currentPageId.value ? 'page' : undefined}
                                className={cn(
                                    'block h-7 w-full truncate rounded-md px-1.5 pr-8 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]',
                                    page.id === currentPageId.value &&
                                        'bg-[var(--accent-subtle)] font-medium text-[var(--text-primary)]',
                                )}
                                onClick={() => void switchPage(page.id)}
                                onDoubleClick={() => editable && setRenaming(page.id)}
                            >
                                {page.name}
                            </button>
                        )}
                        {canDelete && renaming !== page.id && (
                            <IconButton
                                icon={Trash2}
                                label={t('interface.pages.delete', { name: page.name })}
                                className="absolute top-0 right-0 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                                onClick={() => deletePage(page.id)}
                            />
                        )}
                    </li>
                ))}
            </ul>
        </Section>
    );
});

const LayerRow = observed(function LayerRow({
    row,
    drag,
    selected,
    renaming,
    editable,
    onSelect,
    onToggle,
    onRename,
}: {
    row: Row;
    drag: ReturnType<typeof useLayerDrag>;
    selected: boolean;
    renaming: boolean;
    editable: boolean;
    onSelect: (event: React.MouseEvent) => void;
    onToggle: () => void;
    onRename: (state: boolean) => void;
}) {
    const { t } = useTranslation();
    const editor = useInterfaceEditor();
    const { node, level, hasChildren, open } = row;
    const element = useRef<HTMLDivElement>(null);
    const latest = useRef(row);
    latest.current = row;
    const place = useEngine(() => {
        const place = shallowRef<HTMLElement | null>(null);
        drag.setupItem(place, () => ({
            id: latest.current.node.id,
            level: latest.current.level,
            hasChildren: latest.current.hasChildren,
            parentId: latest.current.node.parentId,
        }));
        return place;
    });
    useEffect(() => {
        if (editable) place.value = element.current;
        return () => {
            place.value = null;
        };
    }, [place, editable]);
    void editor.state.sceneVersion;

    const drop = drag.instructionTargetId.value === node.id ? drag.instruction.value?.type : undefined;
    const Icon = node.fills.some((fill) => fill.type === 'IMAGE') ? Image : (ICONS[node.type] ?? Square);
    const isComponent = node.type === 'COMPONENT' || node.type === 'COMPONENT_SET' || node.type === 'INSTANCE';
    return (
        <div
            ref={element}
            role="treeitem"
            tabIndex={-1}
            aria-level={level + 1}
            aria-selected={selected}
            aria-expanded={hasChildren ? open : undefined}
            data-layer={node.id}
            className={cn(
                'group relative flex h-7 cursor-default items-center gap-1 rounded-md pr-1 text-xs text-[var(--text-secondary)] select-none hover:bg-[var(--bg-hover)]',
                selected && 'bg-[var(--accent-subtle)] text-[var(--text-primary)]',
                isComponent && 'text-[var(--accent-fg)]',
                !node.visible && 'opacity-50',
                drop === 'make-child' && 'ring-2 ring-[var(--accent-primary)] ring-inset',
            )}
            style={{ paddingLeft: level * INDENT + 2 }}
            onClick={onSelect}
            onDoubleClick={() => editable && onRename(true)}
        >
            {(drop === 'reorder-above' || drop === 'reorder-below') && (
                <span
                    className={cn(
                        'pointer-events-none absolute right-0 h-0.5 bg-[var(--accent-primary)]',
                        drop === 'reorder-above' ? 'top-0' : 'bottom-0',
                    )}
                    style={{ left: level * INDENT + 8 }}
                />
            )}
            {hasChildren ? (
                <button
                    type="button"
                    tabIndex={-1}
                    aria-label={t(open ? 'interface.layers.collapse' : 'interface.layers.expand')}
                    className="flex h-5 w-4 shrink-0 items-center justify-center"
                    onClick={(event) => {
                        event.stopPropagation();
                        onToggle();
                    }}
                >
                    <ChevronRight className={cn('h-3 w-3 transition-transform', open && 'rotate-90')} />
                </button>
            ) : (
                <span className="w-4 shrink-0" />
            )}
            <Icon className="h-3.5 w-3.5 shrink-0" />
            {renaming ? (
                <NameInput
                    value={node.name}
                    onDone={(name) => {
                        onRename(false);
                        if (name && name !== node.name) editor.renameNode(node.id, name);
                    }}
                />
            ) : (
                <span className="min-w-0 flex-1 truncate" title={node.name}>
                    {node.name}
                </span>
            )}
            {editable && !renaming && (
                <span className="flex shrink-0" onClick={(event) => event.stopPropagation()}>
                    <IconButton
                        icon={node.locked ? Lock : LockOpen}
                        label={t(node.locked ? 'interface.layers.unlock' : 'interface.layers.lock')}
                        tabIndex={-1}
                        className={cn('h-6 w-6', !node.locked && 'opacity-0 group-hover:opacity-100')}
                        onClick={() => editor.toggleNodeLock(node.id)}
                    />
                    <IconButton
                        icon={node.visible ? Eye : EyeOff}
                        label={t(node.visible ? 'interface.layers.hide' : 'interface.layers.show')}
                        tabIndex={-1}
                        className={cn('h-6 w-6', node.visible && 'opacity-0 group-hover:opacity-100')}
                        onClick={() => editor.toggleNodeVisibility(node.id)}
                    />
                </span>
            )}
        </div>
    );
});

const Layers = observed(function Layers({ editable }: { editable: boolean }) {
    const { t } = useTranslation();
    const editor = useInterfaceEditor();
    const { graph, state } = editor;
    const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
    const [query, setQuery] = useState('');
    const [renaming, setRenaming] = useState<string | null>(null);
    const list = useRef<HTMLDivElement>(null);
    const anchor = useRef<string | null>(null);
    const drag = useEngine(() =>
        useLayerDrag(editor, INDENT, (target) => setOpen((before) => new Set(before).add(target))),
    );
    const selected = state.selectedIds;
    const pageId = state.currentPageId;
    void state.sceneVersion;

    /** The layer in front comes first, but what auto layout places keeps the order it flows in. */
    const childrenOf = (node: SceneNode) => {
        const children = node.childIds.flatMap((id) => graph.getNode(id) ?? []);
        return node.layoutMode === 'NONE' ? children.reverse() : children;
    };
    const rows: Row[] = [];
    const page = graph.getNode(pageId);
    const wanted = query.trim().toLowerCase();
    if (page && wanted) {
        const waiting = childrenOf(page).reverse();
        while (waiting.length > 0 && rows.length < 500) {
            const node = waiting.pop()!;
            if (node.name.toLowerCase().includes(wanted))
                rows.push({ node, level: 0, hasChildren: false, open: false });
            waiting.push(...childrenOf(node).reverse());
        }
    } else if (page) {
        const add = (parent: SceneNode, level: number) => {
            for (const node of childrenOf(parent)) {
                const hasChildren = node.childIds.length > 0;
                const isOpen = hasChildren && open.has(node.id);
                rows.push({ node, level, hasChildren, open: isOpen });
                if (isOpen) add(node, level + 1);
            }
        };
        add(page, 0);
    }

    const view = useVirtualizer({
        count: rows.length,
        getScrollElement: () => list.current,
        estimateSize: () => ROW,
        overscan: 12,
        getItemKey: (index) => rows[index]?.node.id ?? index,
    });

    // A layer picked on the canvas is brought into view, its parents opened.
    const chosen = useMemo(() => [...selected], [selected]);
    const picked = useRef<string | null>(null);
    useEffect(() => {
        if (chosen.length === 0) return;
        setOpen((before) => {
            const next = new Set(before);
            for (const id of chosen) {
                let parent = graph.getNode(id)?.parentId;
                while (parent && parent !== pageId) {
                    next.add(parent);
                    parent = graph.getNode(parent)?.parentId;
                }
            }
            return next.size === before.size ? before : next;
        });
        picked.current = chosen[0] ?? null;
    }, [chosen, graph, pageId]);
    useEffect(() => {
        const index = picked.current ? rows.findIndex((row) => row.node.id === picked.current) : -1;
        if (index < 0) return;
        picked.current = null;
        view.scrollToIndex(index, { align: 'auto' });
    });

    const select = (event: React.MouseEvent, id: string) => {
        const from = rows.findIndex((row) => row.node.id === anchor.current);
        const to = rows.findIndex((row) => row.node.id === id);
        if (event.shiftKey && from >= 0) {
            const range = rows.slice(Math.min(from, to), Math.max(from, to) + 1);
            editor.select(range.map((row) => row.node.id));
            return;
        }
        anchor.current = id;
        editor.select([id], event.ctrlKey || event.metaKey);
    };

    return (
        <div className="flex min-h-0 flex-1 flex-col">
            <div className="flex h-10 shrink-0 items-center gap-1.5 px-3">
                <Search className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                <input
                    className="h-7 min-w-0 flex-1 bg-transparent text-xs text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
                    placeholder={t('interface.layers.search')}
                    aria-label={t('interface.layers.search')}
                    value={query}
                    onChange={(event) => setQuery(event.target.value)}
                    onKeyDown={(event) => {
                        event.stopPropagation();
                        if (event.key === 'Escape') setQuery('');
                    }}
                />
                {query && <IconButton icon={X} label={t('interface.layers.clear')} onClick={() => setQuery('')} />}
            </div>
            <div
                ref={list}
                role="tree"
                aria-label={t('interface.layers.title')}
                className="min-h-0 flex-1 overflow-y-auto px-1.5 pb-2 scrollbar-thin"
                data-testid="interface-layers"
            >
                {rows.length === 0 && (
                    <p className="px-1.5 py-2 text-xs text-[var(--text-muted)]">
                        {t(wanted ? 'interface.layers.noMatch' : 'interface.layers.empty')}
                    </p>
                )}
                <div className="relative" style={{ height: view.getTotalSize() }}>
                    {view.getVirtualItems().map((item) => {
                        const row = rows[item.index];
                        return (
                            <div
                                key={item.key}
                                className="absolute inset-x-0 top-0"
                                style={{ transform: `translateY(${item.start}px)` }}
                            >
                                <LayerRow
                                    row={row}
                                    drag={drag}
                                    selected={selected.has(row.node.id)}
                                    renaming={renaming === row.node.id}
                                    editable={editable}
                                    onSelect={(event) => select(event, row.node.id)}
                                    onRename={(on) => setRenaming(on ? row.node.id : null)}
                                    onToggle={() =>
                                        setOpen((before) => {
                                            const next = new Set(before);
                                            if (!next.delete(row.node.id)) next.add(row.node.id);
                                            return next;
                                        })
                                    }
                                />
                            </div>
                        );
                    })}
                </div>
            </div>
        </div>
    );
});

export function LayersPanel({ editable }: { editable: boolean }) {
    return (
        <>
            <Pages editable={editable} />
            <Layers editable={editable} />
        </>
    );
}
