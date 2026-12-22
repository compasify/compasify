import { CornerDownLeft, MoreHorizontal, Plus, Search } from 'lucide-react';
import { type ReactNode, useEffect, useMemo, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { type TranslationKey, useTranslation } from '@/i18n';

export type EditorInsertCategory = 'formatting' | 'content' | 'navigation' | 'media' | 'reporting' | 'development';

const CATEGORY_ORDER: EditorInsertCategory[] = [
    'formatting',
    'content',
    'navigation',
    'media',
    'reporting',
    'development',
];

const CATEGORY_LABEL_KEYS: Record<EditorInsertCategory | 'all', TranslationKey> = {
    all: 'docs.editor.insertCategoryAll',
    formatting: 'docs.editor.insertCategoryFormatting',
    content: 'docs.editor.insertCategoryContent',
    navigation: 'docs.editor.insertCategoryNavigation',
    media: 'docs.editor.insertCategoryMedia',
    reporting: 'docs.editor.insertCategoryReporting',
    development: 'docs.editor.insertCategoryDevelopment',
};

export interface EditorInsertItem {
    id: string;
    title: string;
    description: string;
    icon: ReactNode;
    iconTileClass?: string;
    shortcut?: string;
    keywords?: string[];
    category?: EditorInsertCategory;
    featured?: boolean;
    testId?: string;
    onSelect: () => void;
}

function matchesQuery(item: EditorInsertItem, query: string): boolean {
    const q = query.trim().toLowerCase();
    if (!q) return true;
    if (item.title.toLowerCase().includes(q)) return true;
    if (item.description.toLowerCase().includes(q)) return true;
    if (item.shortcut?.toLowerCase().includes(q)) return true;
    if (item.keywords?.some((kw) => kw.toLowerCase().includes(q))) return true;
    return false;
}

export function EditorInsertMenu({ items }: { items: EditorInsertItem[] }) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [activeIndex, setActiveIndex] = useState(0);
    const inputRef = useRef<HTMLInputElement>(null);

    const [browserOpen, setBrowserOpen] = useState(false);
    const [modalQuery, setModalQuery] = useState('');
    const [activeCategory, setActiveCategory] = useState<EditorInsertCategory | 'all'>('all');
    const [selectedModalId, setSelectedModalId] = useState<string | null>(null);
    const modalInputRef = useRef<HTMLInputElement>(null);

    const visibleItems = useMemo(() => items.filter((item) => matchesQuery(item, query)), [items, query]);

    const availableCategories = useMemo(() => {
        const present = new Set<EditorInsertCategory>();
        for (const item of items) {
            if (item.category) present.add(item.category);
        }
        return ['all', ...CATEGORY_ORDER.filter((cat) => present.has(cat))] as Array<EditorInsertCategory | 'all'>;
    }, [items]);

    const modalItems = useMemo(
        () =>
            items.filter(
                (item) =>
                    (activeCategory === 'all' || item.category === activeCategory) && matchesQuery(item, modalQuery),
            ),
        [activeCategory, items, modalQuery],
    );

    const selectedModalItem = useMemo(
        () => modalItems.find((item) => item.id === selectedModalId) ?? modalItems[0] ?? null,
        [modalItems, selectedModalId],
    );

    useEffect(() => {
        if (!open) {
            setQuery('');
            setActiveIndex(0);
            return;
        }
        const id = requestAnimationFrame(() => inputRef.current?.focus());
        return () => cancelAnimationFrame(id);
    }, [open]);

    useEffect(() => {
        setActiveIndex(0);
    }, [query]);

    useEffect(() => {
        if (!browserOpen) return;
        const id = requestAnimationFrame(() => modalInputRef.current?.focus());
        return () => cancelAnimationFrame(id);
    }, [browserOpen]);

    useEffect(() => {
        if (!browserOpen) return;
        if (modalItems.length === 0) {
            setSelectedModalId(null);
        } else if (!modalItems.some((item) => item.id === selectedModalId)) {
            setSelectedModalId(modalItems[0].id);
        }
    }, [browserOpen, modalItems, selectedModalId]);

    const selectItem = (item: EditorInsertItem) => {
        setOpen(false);
        item.onSelect();
    };

    const openBrowserModal = () => {
        const seededQuery = query;
        setOpen(false);
        setModalQuery(seededQuery);
        setActiveCategory('all');
        setSelectedModalId(items[0]?.id ?? null);
        setBrowserOpen(true);
    };

    const insertFromModal = (item: EditorInsertItem) => {
        setBrowserOpen(false);
        item.onSelect();
    };

    const moveModalSelection = (delta: number) => {
        if (modalItems.length === 0) return;
        const currentIndex = modalItems.findIndex((item) => item.id === (selectedModalItem?.id ?? null));
        const base = currentIndex === -1 ? 0 : currentIndex;
        const nextIndex = (base + delta + modalItems.length) % modalItems.length;
        setSelectedModalId(modalItems[nextIndex].id);
    };

    return (
        <>
            <Popover open={open} onOpenChange={setOpen}>
                <Tooltip>
                    <TooltipTrigger asChild>
                        <PopoverTrigger asChild>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                aria-label={t('docs.editor.blockMenu.addBlockBelow')}
                                aria-expanded={open}
                                data-testid="toolbar-insert-macro"
                                onMouseDown={(e) => e.preventDefault()}
                                className={`h-7 w-7 ${
                                    open
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)]'
                                }`}
                            >
                                <Plus className="h-3.5 w-3.5" />
                            </Button>
                        </PopoverTrigger>
                    </TooltipTrigger>
                    <TooltipContent>{t('docs.editor.blockMenu.addBlockBelow')}</TooltipContent>
                </Tooltip>

                <PopoverContent
                    align="start"
                    sideOffset={6}
                    data-testid="editor-insert-menu"
                    className="w-80 overflow-hidden rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-0 shadow-[var(--shadow-lg)]"
                >
                    <div className="border-b border-[var(--border-subtle)] p-2.5">
                        <div className="flex h-9 items-center gap-2 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 focus-within:border-[var(--focus-ring)] focus-within:ring-2 focus-within:ring-[var(--focus-ring)]/25">
                            <Search className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                            <input
                                ref={inputRef}
                                type="text"
                                value={query}
                                onChange={(e) => setQuery(e.target.value)}
                                placeholder={t('docs.editor.insertSearchPlaceholder')}
                                aria-label={t('docs.editor.insertSearchPlaceholder')}
                                data-testid="insert-menu-search"
                                onKeyDown={(e) => {
                                    if (e.key === 'ArrowDown') {
                                        e.preventDefault();
                                        setActiveIndex((prev) =>
                                            visibleItems.length === 0 ? 0 : (prev + 1) % visibleItems.length,
                                        );
                                    } else if (e.key === 'ArrowUp') {
                                        e.preventDefault();
                                        setActiveIndex((prev) =>
                                            visibleItems.length === 0
                                                ? 0
                                                : (prev - 1 + visibleItems.length) % visibleItems.length,
                                        );
                                    } else if (e.key === 'Enter' && visibleItems[activeIndex]) {
                                        e.preventDefault();
                                        selectItem(visibleItems[activeIndex]);
                                    }
                                }}
                                className="min-w-0 flex-1 bg-transparent text-sm text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
                            />
                            <kbd className="inline-flex shrink-0 items-center gap-0.5 rounded border border-[var(--border-default)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] font-medium text-[var(--text-muted)]">
                                <CornerDownLeft className="h-2.5 w-2.5" />
                                <span>Enter</span>
                            </kbd>
                        </div>
                    </div>

                    <div className="max-h-[360px] overflow-y-auto py-1 scrollbar-thin" role="listbox">
                        {visibleItems.length === 0 ? (
                            <p className="px-4 py-8 text-center text-xs text-[var(--text-muted)]">
                                {t('docs.editor.insertNoResults')}
                            </p>
                        ) : (
                            visibleItems.map((item, idx) => {
                                const active = idx === activeIndex;
                                return (
                                    <button
                                        key={item.id}
                                        type="button"
                                        role="option"
                                        aria-selected={active}
                                        data-testid={item.testId}
                                        onMouseEnter={() => setActiveIndex(idx)}
                                        onClick={() => selectItem(item)}
                                        className={`flex w-full cursor-pointer items-center gap-3 border-l-2 px-3 py-2 text-left transition-colors ${
                                            active
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                                : 'border-transparent hover:bg-[var(--bg-hover)]'
                                        }`}
                                    >
                                        <span
                                            className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] shadow-2xs ${
                                                item.iconTileClass ?? 'text-[var(--text-secondary)]'
                                            }`}
                                        >
                                            {item.icon}
                                        </span>
                                        <span className="min-w-0 flex-1">
                                            <span className="block truncate text-[13px] font-medium text-[var(--text-primary)]">
                                                {item.title}
                                            </span>
                                            <span className="line-clamp-2 block text-[11px] leading-snug text-[var(--text-muted)]">
                                                {item.description}
                                            </span>
                                        </span>
                                        {item.shortcut && (
                                            <kbd className="shrink-0 rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                                                {item.shortcut}
                                            </kbd>
                                        )}
                                    </button>
                                );
                            })
                        )}
                    </div>

                    <button
                        type="button"
                        data-testid="insert-menu-view-more"
                        onClick={openBrowserModal}
                        className="flex w-full cursor-pointer items-center gap-3 border-t border-[var(--border-subtle)] px-3.5 py-2.5 text-left text-xs font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    >
                        <MoreHorizontal className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                        <span>{t('docs.editor.insertViewMore')}</span>
                    </button>
                </PopoverContent>
            </Popover>

            <Dialog open={browserOpen} onOpenChange={setBrowserOpen}>
                <DialogContent
                    data-testid="editor-insert-browser-modal"
                    className="flex h-[min(620px,85dvh)] w-[min(968px,calc(100%-2rem))] max-w-none flex-col overflow-hidden p-0"
                >
                    <DialogTitle className="sr-only">{t('docs.editor.insertBrowseTitle')}</DialogTitle>
                    <DialogDescription className="sr-only">
                        {t('docs.editor.insertSearchPlaceholder')}
                    </DialogDescription>

                    <div className="flex min-h-0 flex-1 overflow-hidden">
                        <nav
                            aria-label={t('docs.editor.insertBrowseTitle')}
                            className="flex w-48 shrink-0 flex-col gap-0.5 border-r border-[var(--border-subtle)] bg-[var(--bg-canvas)]/50 p-4"
                        >
                            <h2 className="mb-2 px-2 text-base font-semibold text-[var(--text-primary)]">
                                {t('docs.editor.insertBrowseTitle')}
                            </h2>
                            {availableCategories.map((cat) => {
                                const isActive = activeCategory === cat;
                                return (
                                    <button
                                        key={cat}
                                        type="button"
                                        data-testid={`insert-browser-category-${cat}`}
                                        onClick={() => setActiveCategory(cat)}
                                        className={`cursor-pointer rounded-md px-2.5 py-1.5 text-left text-[13px] transition-colors ${
                                            isActive
                                                ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
                                        }`}
                                    >
                                        {t(CATEGORY_LABEL_KEYS[cat])}
                                    </button>
                                );
                            })}
                        </nav>

                        <div className="flex min-h-0 flex-1 flex-col overflow-hidden p-4 pb-0">
                            <div className="mr-8 flex h-10 shrink-0 items-center gap-2 rounded-lg border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-3 focus-within:border-[var(--focus-ring)] focus-within:ring-2 focus-within:ring-[var(--focus-ring)]/25">
                                <Search className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                                <input
                                    ref={modalInputRef}
                                    type="text"
                                    value={modalQuery}
                                    onChange={(e) => setModalQuery(e.target.value)}
                                    placeholder={t('docs.editor.insertSearchPlaceholder')}
                                    aria-label={t('docs.editor.insertSearchPlaceholder')}
                                    data-testid="insert-browser-search"
                                    onKeyDown={(e) => {
                                        if (e.key === 'ArrowRight' || e.key === 'ArrowDown') {
                                            e.preventDefault();
                                            moveModalSelection(1);
                                        } else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
                                            e.preventDefault();
                                            moveModalSelection(-1);
                                        } else if (e.key === 'Enter' && selectedModalItem) {
                                            e.preventDefault();
                                            insertFromModal(selectedModalItem);
                                        }
                                    }}
                                    className="min-w-0 flex-1 bg-transparent text-sm text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
                                />
                                <kbd className="inline-flex shrink-0 items-center gap-0.5 rounded border border-[var(--border-default)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] font-medium text-[var(--text-muted)]">
                                    <CornerDownLeft className="h-2.5 w-2.5" />
                                    <span>Enter</span>
                                </kbd>
                            </div>

                            {modalItems.length === 0 ? (
                                <p className="flex flex-1 items-center justify-center text-sm text-[var(--text-muted)]">
                                    {t('docs.editor.insertNoResults')}
                                </p>
                            ) : (
                                <div
                                    role="listbox"
                                    aria-label={t('docs.editor.insertBrowseTitle')}
                                    className="grid min-h-0 flex-1 grid-cols-1 content-start gap-1.5 overflow-y-auto py-3 pr-1 sm:grid-cols-2 lg:grid-cols-3 scrollbar-thin"
                                >
                                    {modalItems.map((item) => {
                                        const selected = selectedModalItem?.id === item.id;
                                        return (
                                            <button
                                                key={item.id}
                                                type="button"
                                                role="option"
                                                aria-selected={selected}
                                                data-testid={`insert-browser-item-${item.id}`}
                                                onClick={() => setSelectedModalId(item.id)}
                                                onDoubleClick={() => insertFromModal(item)}
                                                className={`flex cursor-pointer items-start gap-3 rounded-md border-l-2 p-2.5 text-left transition-colors ${
                                                    selected
                                                        ? 'border-l-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                                        : 'border-transparent hover:bg-[var(--bg-hover)]'
                                                }`}
                                            >
                                                <span
                                                    className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] shadow-2xs ${
                                                        item.iconTileClass ?? 'text-[var(--text-secondary)]'
                                                    }`}
                                                >
                                                    {item.icon}
                                                </span>
                                                <span className="min-w-0 flex-1">
                                                    <span className="flex items-center justify-between gap-2">
                                                        <span className="truncate text-[13px] font-medium text-[var(--text-primary)]">
                                                            {item.title}
                                                        </span>
                                                        {item.shortcut && (
                                                            <kbd className="shrink-0 rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                                                                {item.shortcut}
                                                            </kbd>
                                                        )}
                                                    </span>
                                                    <span className="mt-0.5 line-clamp-2 block text-[11px] leading-snug text-[var(--text-muted)]">
                                                        {item.description}
                                                    </span>
                                                </span>
                                            </button>
                                        );
                                    })}
                                </div>
                            )}
                        </div>
                    </div>

                    <div className="flex shrink-0 items-center justify-end gap-2 border-t border-[var(--border-subtle)] px-4 py-3">
                        <Button
                            type="button"
                            size="sm"
                            disabled={!selectedModalItem}
                            data-testid="insert-browser-confirm"
                            onClick={() => selectedModalItem && insertFromModal(selectedModalItem)}
                        >
                            {t('docs.editor.insertConfirm')}
                        </Button>
                        <Button type="button" size="sm" variant="ghost" onClick={() => setBrowserOpen(false)}>
                            {t('common.close')}
                        </Button>
                    </div>
                </DialogContent>
            </Dialog>
        </>
    );
}
