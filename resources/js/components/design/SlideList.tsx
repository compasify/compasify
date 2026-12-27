import { ChevronDown, Plus } from 'lucide-react';
import { useDeferredValue, useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import { layoutElements, looksOf, newSlide, SLIDE_LAYOUTS, type SlideLayout } from '@/lib/design/slides';
import { cn } from '@/lib/utils';
import type { DesignPage } from '@/types/design';
import { useDesignEditor } from './DesignContext';
import { SheetPicture } from './DesignSheetView';

function useSlides() {
    const { t } = useTranslation();
    const { store, sheet, sheetSize, goToSheet } = useDesignEditor();
    const { document: design, run } = store;
    const fill = (layout: SlideLayout) =>
        layoutElements(
            layout,
            sheetSize,
            {
                title: t('design.slides.words.title'),
                subtitle: t('design.slides.words.subtitle'),
                heading: t('design.slides.words.heading'),
                point: t('design.slides.words.point'),
            },
            looksOf(design),
        );
    return {
        /** Puts a new slide after `after`, or after the one in view. */
        add: (layout: SlideLayout, after: DesignPage = sheet) => {
            const id = `p${Math.random().toString(36).slice(2, 9)}`;
            const index = design.pages.findIndex((page) => page.id === after.id) + 1;
            run([{ op: 'add_page', page: newSlide(id, fill(layout), after.background), index }]);
            goToSheet(id);
        },
        /** Fills the slide in view, which is still empty. */
        apply: (layout: SlideLayout) =>
            run([{ op: 'add', page: sheet.id, elements: newSlide('', fill(layout)).elements }]),
    };
}

/** A small drawing of a layout. */
function LayoutPicture({ layout }: { layout: SlideLayout }) {
    const line = (x: number, y: number, w: number, h = 3) => (
        <rect key={`${x}-${y}`} x={x} y={y} width={w} height={h} rx={1} />
    );
    const points = (x: number, w: number) => [16, 21, 26].map((y) => line(x, y, w, 2));
    return (
        <svg
            viewBox="0 0 64 36"
            aria-hidden="true"
            className="w-16 shrink-0 rounded-sm border border-[var(--border-default)] bg-[var(--bg-elevated)] fill-[var(--text-muted)]"
        >
            {layout === 'title' && [line(14, 13, 36, 5), line(21, 21, 22, 2)]}
            {layout === 'section' && [line(6, 15, 34, 5), line(6, 23, 22, 2)]}
            {layout === 'content' && [line(6, 6, 30, 4), points(6, 50)]}
            {layout === 'columns' && [line(6, 6, 30, 4), points(6, 23), points(35, 23)]}
            {layout === 'image' && [line(6, 6, 30, 4), points(6, 22), line(33, 15, 25, 16)]}
        </svg>
    );
}

/** Shown under an empty slide: picks what it starts with. */
export function LayoutPicker() {
    const { t } = useTranslation();
    const { apply } = useSlides();
    return (
        <div className="mx-auto flex flex-wrap justify-center gap-1" data-testid="slide-layouts">
            {SLIDE_LAYOUTS.filter((layout) => layout !== 'blank').map((layout) => (
                <button
                    key={layout}
                    type="button"
                    className="flex flex-col items-center gap-1 rounded-md px-2 py-1.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                    onClick={() => apply(layout)}
                >
                    <LayoutPicture layout={layout} />
                    {t(`design.slides.layouts.${layout}`)}
                </button>
            ))}
        </div>
    );
}

/** The slides beside the one being edited. Dragging one puts it in another place. */
export function SlideList() {
    const { t } = useTranslation();
    const { engine, generation, store, sheet, goToSheet } = useDesignEditor();
    const { add } = useSlides();
    const design = useDeferredValue(store.document);
    const [dragged, setDragged] = useState<string | null>(null);
    const [menu, setMenu] = useState<{ x: number; y: number; id: string } | null>(null);
    const list = useRef<HTMLDivElement>(null);
    const { pages } = store.document;
    const at = pages.findIndex((page) => page.id === menu?.id);

    useEffect(() => {
        list.current
            ?.querySelector(`[data-slide="${CSS.escape(sheet.id)}"]`)
            ?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }, [sheet.id]);

    const place = (id: string, to: number) => {
        const ids = pages.map((page) => page.id).filter((item) => item !== id);
        ids.splice(to, 0, id);
        store.run([{ op: 'arrange_pages', ids }]);
    };
    const remove = (id: string) => {
        if (pages.length === 1) return;
        const index = pages.findIndex((page) => page.id === id);
        store.run([{ op: 'remove_page', page: id }]);
        if (id === sheet.id) goToSheet((pages[index + 1] ?? pages[index - 1]).id);
    };

    return (
        <div
            className="flex w-44 shrink-0 flex-col border-r border-[var(--border-default)] bg-[var(--bg-elevated)] max-sm:h-24 max-sm:w-full max-sm:flex-row max-sm:border-r-0 max-sm:border-b"
            data-print-hidden
        >
            {store.editable && (
                <div className="flex shrink-0 gap-px p-2 max-sm:flex-col">
                    <Button
                        variant="outline"
                        size="sm"
                        className="min-w-0 flex-1 rounded-r-none max-sm:rounded-md"
                        data-testid="slide-add"
                        onClick={() => add('content')}
                    >
                        <Plus className="h-3.5 w-3.5" />
                        <span className="truncate max-sm:hidden">{t('design.slides.add')}</span>
                    </Button>
                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <Button
                                variant="outline"
                                size="sm"
                                className="rounded-l-none border-l-0 px-1.5 max-sm:rounded-md max-sm:border-l"
                                aria-label={t('design.slides.chooseLayout')}
                            >
                                <ChevronDown className="h-3.5 w-3.5" />
                            </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="start">
                            {SLIDE_LAYOUTS.map((layout) => (
                                <DropdownMenuItem key={layout} onSelect={() => add(layout)}>
                                    <LayoutPicture layout={layout} />
                                    {t(`design.slides.layouts.${layout}`)}
                                </DropdownMenuItem>
                            ))}
                        </DropdownMenuContent>
                    </DropdownMenu>
                </div>
            )}
            <div
                ref={list}
                className="flex min-h-0 min-w-0 flex-1 flex-col gap-1 overflow-auto p-2 pt-0 scrollbar-thin max-sm:flex-row max-sm:pt-2"
                data-testid="design-slides"
            >
                {design.pages.map((page, index) => (
                    <button
                        key={page.id}
                        type="button"
                        data-slide={page.id}
                        aria-label={t('design.slides.number', { number: index + 1 })}
                        aria-current={page.id === sheet.id}
                        draggable={store.editable}
                        className={cn(
                            'flex shrink-0 items-start gap-1.5 rounded-md p-1 hover:bg-[var(--bg-hover)]',
                            page.id === sheet.id && 'bg-[var(--accent-subtle)] hover:bg-[var(--accent-subtle)]',
                        )}
                        onClick={() => goToSheet(page.id)}
                        onKeyDown={(event) => {
                            if (event.key === 'Delete' && store.editable) remove(page.id);
                        }}
                        onContextMenu={(event) => {
                            if (!store.editable) return;
                            event.preventDefault();
                            goToSheet(page.id);
                            setMenu({ x: event.clientX, y: event.clientY, id: page.id });
                        }}
                        onDragStart={() => setDragged(page.id)}
                        onDragOver={(event) => event.preventDefault()}
                        onDrop={(event) => {
                            event.stopPropagation();
                            if (dragged && dragged !== page.id) place(dragged, index);
                            setDragged(null);
                        }}
                    >
                        <span className="w-5 shrink-0 pt-0.5 text-right text-[11px] text-[var(--text-secondary)] tabular-nums">
                            {index + 1}
                        </span>
                        <SheetPicture
                            engine={engine}
                            generation={generation}
                            page={page}
                            width={page.width ?? design.width}
                            height={page.height ?? design.height}
                            prefix={`t${page.id}-`}
                            className={cn(
                                'pointer-events-none w-[122px] rounded-sm bg-white ring-1 ring-[var(--border-default)] [contain-intrinsic-size:auto_122px_auto_69px] [content-visibility:auto] max-sm:w-24',
                                page.id === sheet.id && 'ring-2 ring-[var(--accent-primary)]',
                            )}
                            finished={false}
                        />
                    </button>
                ))}
            </div>
            <DropdownMenu open={!!menu} onOpenChange={(open) => !open && setMenu(null)}>
                <DropdownMenuTrigger asChild>
                    <span className="fixed h-0 w-0" style={{ left: menu?.x ?? 0, top: menu?.y ?? 0 }} />
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start" className="w-56">
                    {at >= 0 && (
                        <>
                            <DropdownMenuItem onSelect={() => add('content', pages[at])}>
                                {t('design.slides.add')}
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={() => store.run([{ op: 'copy_page', page: pages[at].id }])}>
                                {t('design.slides.duplicate')}
                            </DropdownMenuItem>
                            <DropdownMenuSeparator />
                            <DropdownMenuItem disabled={at === 0} onSelect={() => place(pages[at].id, at - 1)}>
                                {t('design.pages.moveUp')}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                disabled={at === pages.length - 1}
                                onSelect={() => place(pages[at].id, at + 1)}
                            >
                                {t('design.pages.moveDown')}
                            </DropdownMenuItem>
                            <DropdownMenuSeparator />
                            <DropdownMenuItem disabled={pages.length === 1} onSelect={() => remove(pages[at].id)}>
                                {t('design.slides.remove')}
                            </DropdownMenuItem>
                        </>
                    )}
                </DropdownMenuContent>
            </DropdownMenu>
        </div>
    );
}
