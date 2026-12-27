import {
    AlertTriangle,
    Eye,
    EyeOff,
    ImageIcon,
    Layers,
    LayoutGrid,
    Lock,
    type LucideIcon,
    Palette,
    PenLine,
    QrCode,
    RefreshCw,
    Search,
    Sparkles,
    Trash2,
    Type,
    Unlock,
    Upload,
    X,
} from 'lucide-react';
import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Skeleton } from '@/components/ui/skeleton';
import { Textarea } from '@/components/ui/textarea';
import { type TranslationKey, useTranslation } from '@/i18n';
import { cssFont } from '@/lib/design/engine';
import { PALETTES, TEXT_PAIRS } from '@/lib/design/presets';
import { docsRequest } from '@/lib/docsApi';
import { buildUploadHeaders } from '@/lib/http';
import { cn } from '@/lib/utils';
import type {
    ChartKind,
    DesignElement,
    DesignIcon,
    DesignOp,
    DesignPhoto,
    DesignProblem,
    NewElement,
} from '@/types/design';
import { ColorPanel, colorsOf, cssFill, Segment } from './DesignColor';
import { useDesignEditor } from './DesignContext';
import { CHART_KINDS, FontList, ToolPopover } from './DesignToolbar';

export type PanelKey = 'ai' | 'elements' | 'text' | 'photos' | 'uploads' | 'brand' | 'layers' | 'check';

const PANELS: [PanelKey, LucideIcon][] = [
    ['ai', Sparkles],
    ['elements', LayoutGrid],
    ['text', Type],
    ['photos', ImageIcon],
    ['uploads', Upload],
    ['brand', Palette],
    ['layers', Layers],
    ['check', AlertTriangle],
];

export const DRAG_TYPE = 'application/x-compasify-design';

/** Lets a panel item be dropped on the page as well as clicked. */
function dragProps(elements: NewElement[]) {
    return {
        draggable: true,
        onDragStart: (event: React.DragEvent) => {
            event.dataTransfer.setData(DRAG_TYPE, JSON.stringify(elements));
            event.dataTransfer.effectAllowed = 'copy';
        },
    };
}

export function DesignPanels({
    open,
    onOpen,
    aiEnabled,
    problems,
}: {
    open: PanelKey | null;
    onOpen: (panel: PanelKey | null) => void;
    aiEnabled: boolean;
    problems: DesignProblem[];
}) {
    const { t } = useTranslation();
    return (
        <div
            className="flex min-h-0 shrink-0 border-r border-[var(--border-default)] bg-[var(--bg-elevated)] max-sm:order-last max-sm:flex-col-reverse max-sm:border-t max-sm:border-r-0"
            data-print-hidden
        >
            <nav
                aria-label={t('design.panels.label')}
                className="flex w-[68px] shrink-0 flex-col gap-0.5 overflow-auto p-1 scrollbar-thin max-sm:w-full max-sm:flex-row md:group-data-[tree-hidden]/docs:w-[86px] md:group-data-[tree-hidden]/docs:pl-5.5"
            >
                {PANELS.filter(([key]) => key !== 'ai' || aiEnabled).map(([key, Icon]) => (
                    <button
                        key={key}
                        type="button"
                        aria-pressed={open === key}
                        className={cn(
                            'relative flex min-w-14 flex-col items-center gap-1 rounded-md px-0.5 py-2 text-[11px] leading-tight text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]',
                            open === key && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]',
                        )}
                        onClick={() => onOpen(open === key ? null : key)}
                    >
                        <Icon className="h-[18px] w-[18px]" />
                        {t(`design.panels.${key}`)}
                        {key === 'check' && problems.length > 0 && (
                            <span className="absolute top-1 right-1.5 min-w-4 rounded-full bg-[var(--warning-bg)] px-1 text-[10px] font-semibold text-[var(--warning-fg)]">
                                {problems.length}
                            </span>
                        )}
                    </button>
                ))}
            </nav>
            {open && (
                <aside
                    aria-label={t(`design.panels.${open}`)}
                    className="flex w-72 flex-col border-l border-[var(--border-default)] max-sm:h-[45vh] max-sm:w-full max-sm:border-b max-sm:border-l-0"
                >
                    <div className="flex h-11 shrink-0 items-center justify-between px-3">
                        <h2 className="text-sm font-semibold">{t(`design.panels.${open}`)}</h2>
                        <Button
                            variant="ghost"
                            size="icon"
                            className="h-7 w-7"
                            aria-label={t('common.close')}
                            onClick={() => onOpen(null)}
                        >
                            <X className="h-4 w-4" />
                        </Button>
                    </div>
                    <div className="min-h-0 flex-1 overflow-y-auto px-3 pb-6 scrollbar-thin">
                        {open === 'ai' && <AiPanel />}
                        {open === 'elements' && <ElementsPanel />}
                        {open === 'text' && <TextPanel />}
                        {open === 'photos' && <PhotosPanel />}
                        {open === 'uploads' && <UploadsPanel />}
                        {open === 'brand' && <BrandPanel />}
                        {open === 'layers' && <LayersPanel />}
                        {open === 'check' && <CheckPanel problems={problems} />}
                    </div>
                </aside>
            )}
        </div>
    );
}

function Heading({ children }: { children: React.ReactNode }) {
    return <h3 className="mt-4 mb-2 text-xs font-semibold text-[var(--text-secondary)] first:mt-0">{children}</h3>;
}

// AI

export function useAssist() {
    const { t } = useTranslation();
    const { store, pageId, sheet, selection } = useDesignEditor();
    const [busy, setBusy] = useState(false);
    const ask = async (prompt: string) => {
        setBusy(true);
        const answer = await store.onServer(() =>
            docsRequest<{ problems: number; undo: DesignOp[] }>('POST', `/docs/${pageId}/design/assist`, {
                prompt,
                sheet: sheet.id,
                ids: selection,
            }),
        );
        setBusy(false);
        if (!answer.ok) toast.error(answer.message ?? t('design.ai.failed'));
        return answer.ok;
    };
    return { ask, busy };
}

function AiPanel() {
    const { t } = useTranslation();
    const { selection } = useDesignEditor();
    const { ask, busy } = useAssist();
    const [prompt, setPrompt] = useState('');
    const [asked, setAsked] = useState<string[]>([]);
    const submit = async (text: string) => {
        if (!text.trim() || busy) return;
        setAsked((before) => [...before, text]);
        setPrompt('');
        if (!(await ask(text))) setPrompt(text);
    };
    const ideas = ['improve', 'colors', 'translate', 'shorten', 'variation'] as const;
    return (
        <div className="space-y-3">
            <p className="text-xs text-[var(--text-secondary)]">{t('design.ai.hint')}</p>
            {asked.map((text, index) => (
                // eslint-disable-next-line react/no-array-index-key -- the list only grows
                <p key={index} className="rounded-md bg-[var(--bg-subtle)] px-2.5 py-1.5 text-xs whitespace-pre-wrap">
                    {text}
                </p>
            ))}
            {busy && (
                <p role="status" className="flex items-center gap-2 text-xs text-[var(--accent-fg)]">
                    <RefreshCw className="h-3.5 w-3.5 animate-spin" />
                    {t('design.ai.working')}
                </p>
            )}
            <Textarea
                value={prompt}
                rows={5}
                maxLength={4000}
                placeholder={t('design.ai.placeholder')}
                aria-label={t('design.ai.placeholder')}
                onChange={(event) => setPrompt(event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) void submit(prompt);
                }}
            />
            {selection.length > 0 && (
                <p className="text-xs text-[var(--text-secondary)]">
                    {t('design.ai.selected', { count: selection.length })}
                </p>
            )}
            <Button className="w-full" disabled={busy || !prompt.trim()} onClick={() => void submit(prompt)}>
                <Sparkles className="h-4 w-4" />
                {t('design.ai.go')}
            </Button>
            <div className="flex flex-wrap gap-1.5">
                {ideas.map((idea) => (
                    <Button
                        key={idea}
                        variant="outline"
                        size="sm"
                        disabled={busy}
                        onClick={() => void submit(t(`design.ai.idea_${idea}`))}
                    >
                        {t(`design.ai.label_${idea}`)}
                    </Button>
                ))}
            </div>
            <p className="border-t border-[var(--border-default)] pt-3 text-xs text-[var(--text-secondary)]">
                {t('design.ai.assistants')}
            </p>
        </div>
    );
}

// Elements

const LINES: { key: string; element: NewElement }[] = [
    { key: 'plain', element: { type: 'line', from: [0, 0], to: [240, 0], stroke: { color: '#111827', width: 3 } } },
    {
        key: 'dashed',
        element: { type: 'line', from: [0, 0], to: [240, 0], stroke: { color: '#111827', width: 3, dash: 'dashed' } },
    },
    {
        key: 'dotted',
        element: { type: 'line', from: [0, 0], to: [240, 0], stroke: { color: '#111827', width: 3, dash: 'dotted' } },
    },
    {
        key: 'arrow',
        element: { type: 'line', from: [0, 0], to: [240, 0], end: 'arrow', stroke: { color: '#111827', width: 3 } },
    },
    {
        key: 'elbow',
        element: {
            type: 'line',
            from: [0, 0],
            to: [200, 100],
            route: 'elbow',
            end: 'triangle',
            stroke: { color: '#111827', width: 3 },
        },
    },
    {
        key: 'curve',
        element: {
            type: 'line',
            from: [0, 0],
            to: [200, 100],
            route: 'curve',
            end: 'triangle',
            stroke: { color: '#111827', width: 3 },
        },
    },
];

const FRAMES = [
    'rect',
    'ellipse',
    'arch',
    'hexagon',
    'blob1',
    'blob2',
    'heart',
    'star',
    'petal',
    'leaf',
    'cloud',
    'diamond',
];

/** Rows of empty photo boxes, in parts of a square. */
const GRIDS: [number, number, number, number][][] = [
    [[0, 0, 1, 1], [1, 0, 1, 1]],
    [[0, 0, 2, 1], [0, 1, 2, 1]],
    [[0, 0, 1, 2], [1, 0, 1, 1], [1, 1, 1, 1]],
    [[0, 0, 1, 1], [1, 0, 1, 1], [0, 1, 1, 1], [1, 1, 1, 1]],
    [[0, 0, 2, 1], [0, 1, 1, 1], [1, 1, 1, 1]],
]; // prettier-ignore

function photoGrid(cells: [number, number, number, number][], side: number): NewElement[] {
    const gap = side * 0.02;
    const unit = (side - gap) / 2;
    const group = `g${Math.random().toString(36).slice(2, 9)}`;
    return cells.map(([x, y, w, h]) => ({
        type: 'image',
        group,
        x: x * (unit + gap),
        y: y * (unit + gap),
        w: w * unit + (w - 1) * gap,
        h: h * unit + (h - 1) * gap,
    }));
}

function ElementsPanel() {
    const { t } = useTranslation();
    const { engine, insert, sheetSize, setTool, store } = useDesignEditor();
    const [query, setQuery] = useState('');
    const [style, setStyle] = useState<DesignIcon['style'] | null>(null);
    const [icons, setIcons] = useState<DesignIcon[] | null>(null);
    const words = useDeferredValue(query);
    const side = Math.min(sheetSize.w, sheetSize.h);
    const palette = store.document.palette ?? colorsOf(store.document).filter((color) => color.length === 7);
    const accent = palette.find((color) => !['#ffffff', '#000000', '#111827'].includes(color)) ?? '#2563eb';

    useEffect(() => {
        let active = true;
        const timer = setTimeout(async () => {
            const search = new URLSearchParams({ q: words, limit: '90', ...(style ? { style } : {}) });
            const answer = await docsRequest<{ icons: DesignIcon[] }>('GET', `/design/icons?${search}`);
            if (active) setIcons(answer.data?.icons ?? []);
        }, 200);
        return () => {
            active = false;
            clearTimeout(timer);
        };
    }, [words, style]);

    const shape = (name: string): NewElement => ({
        type: 'shape',
        shape: name,
        w: side * 0.3,
        h: name === 'pill' ? side * 0.1 : side * 0.3,
        fill: accent,
    });
    const chart = (kind: ChartKind): NewElement => ({
        type: 'chart',
        chart: kind,
        w: side * 0.6,
        h: side * (kind === 'progress_bar' ? 0.08 : 0.42),
        size: Math.max(10, side * 0.018),
        palette: palette.length > 2 ? palette.slice(0, 6) : undefined,
        labels: kind.startsWith('progress')
            ? ['']
            : [1, 2, 3, 4].map((number) => t('design.chart.quarter', { number })),
        series: kind.startsWith('progress')
            ? [{ values: [72] }]
            : [
                  { name: t('design.chart.sampleA'), values: [12, 19, 15, 24] },
                  ...(kind === 'pie' || kind === 'donut'
                      ? []
                      : [{ name: t('design.chart.sampleB'), values: [8, 11, 18, 16] }]),
              ],
    });

    return (
        <>
            <div className="relative">
                <Search className="absolute top-2 left-2 h-4 w-4 text-[var(--text-muted)]" />
                <Input
                    value={query}
                    placeholder={t('design.elements.searchIcons')}
                    aria-label={t('design.elements.searchIcons')}
                    className="h-8 pl-8"
                    onChange={(event) => setQuery(event.target.value)}
                />
            </div>
            {!query && (
                <>
                    <Heading>{t('design.elements.shapes')}</Heading>
                    <div className="grid grid-cols-6 gap-1">
                        {engine.shapes.map((name) => (
                            <button
                                key={name}
                                type="button"
                                title={name}
                                aria-label={name}
                                className="rounded p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                onClick={() => insert([shape(name)])}
                                {...dragProps([shape(name)])}
                            >
                                <svg viewBox="0 0 24 24" fill="currentColor" fillRule="evenodd">
                                    <path
                                        d={
                                            name === 'pill'
                                                ? engine.outline(name, 24, 12)
                                                : engine.outline(name, 24, 24)
                                        }
                                        transform={name === 'pill' ? 'translate(0 6)' : undefined}
                                    />
                                </svg>
                            </button>
                        ))}
                    </div>
                    <Heading>{t('design.elements.lines')}</Heading>
                    <div className="grid grid-cols-3 gap-1">
                        {LINES.map(({ key, element }) => {
                            const flat = element.to![1] === 0;
                            return (
                                <button
                                    key={key}
                                    type="button"
                                    aria-label={t(`design.elements.line_${key}` as TranslationKey)}
                                    title={t(`design.elements.line_${key}` as TranslationKey)}
                                    className="flex h-12 items-center rounded p-2 hover:bg-[var(--bg-hover)]"
                                    onClick={() => insert([element])}
                                    {...dragProps([element])}
                                >
                                    <LinePicture element={element} flat={flat} />
                                </button>
                            );
                        })}
                    </div>
                    <Button variant="outline" size="sm" className="mt-2 w-full" onClick={() => setTool('draw')}>
                        <PenLine className="h-3.5 w-3.5" />
                        {t('design.draw.start')}
                    </Button>
                    <Heading>{t('design.elements.frames')}</Heading>
                    <div className="grid grid-cols-6 gap-1">
                        {FRAMES.map((name) => {
                            const frame: NewElement = { type: 'image', shape: name, w: side * 0.35, h: side * 0.35 };
                            return (
                                <button
                                    key={name}
                                    type="button"
                                    title={name}
                                    aria-label={t('design.elements.frame', { shape: name })}
                                    className="rounded p-1 text-sky-300 hover:bg-[var(--bg-hover)] dark:text-sky-700"
                                    onClick={() => insert([frame])}
                                    {...dragProps([frame])}
                                >
                                    <svg viewBox="0 0 24 24" fill="currentColor">
                                        <path d={engine.outline(name, 24, 24)} />
                                    </svg>
                                </button>
                            );
                        })}
                    </div>
                    <div className="mt-1 grid grid-cols-5 gap-1.5">
                        {GRIDS.map((cells, index) => (
                            // eslint-disable-next-line react/no-array-index-key -- a fixed list
                            <button
                                key={index}
                                type="button"
                                aria-label={t('design.elements.grid', { count: cells.length })}
                                title={t('design.elements.grid', { count: cells.length })}
                                className="rounded p-1 text-sky-300 hover:bg-[var(--bg-hover)] dark:text-sky-700"
                                onClick={() => insert(photoGrid(cells, side * 0.7))}
                            >
                                <svg viewBox="0 0 20 20" fill="currentColor">
                                    {cells.map(([x, y, w, h]) => (
                                        <rect
                                            key={`${x}${y}`}
                                            x={x * 10 + 0.5}
                                            y={y * 10 + 0.5}
                                            width={w * 10 - 1}
                                            height={h * 10 - 1}
                                        />
                                    ))}
                                </svg>
                            </button>
                        ))}
                    </div>
                    <Heading>{t('design.elements.charts')}</Heading>
                    <div className="grid grid-cols-2 gap-1">
                        {CHART_KINDS.map((kind) => (
                            <Button
                                key={kind}
                                variant="outline"
                                size="sm"
                                className="justify-start truncate"
                                onClick={() => insert([chart(kind)])}
                            >
                                {t(`design.chart.${kind}`)}
                            </Button>
                        ))}
                    </div>
                    <Heading>{t('design.elements.more')}</Heading>
                    <div className="grid grid-cols-2 gap-1">
                        <Button
                            variant="outline"
                            size="sm"
                            className="justify-start"
                            onClick={() =>
                                insert([
                                    {
                                        type: 'table',
                                        header: true,
                                        header_fill: accent,
                                        header_color: '#ffffff',
                                        stripe: '#f3f4f6',
                                        w: side * 0.7,
                                        size: Math.max(10, side * 0.02),
                                        stroke: { color: '#d1d5db', width: 1 },
                                        rows: [0, 1, 2, 3].map((row) =>
                                            [1, 2, 3].map((column) => ({
                                                text: row === 0 ? t('design.table.column', { number: column }) : '',
                                            })),
                                        ),
                                    },
                                ])
                            }
                        >
                            <LayoutGrid className="h-3.5 w-3.5" />
                            {t('design.elements.table')}
                        </Button>
                        <Button
                            variant="outline"
                            size="sm"
                            className="justify-start"
                            onClick={() => insert([{ type: 'qr', value: 'https://', w: side * 0.2 }])}
                        >
                            <QrCode className="h-3.5 w-3.5" />
                            {t('design.elements.qr')}
                        </Button>
                    </div>
                </>
            )}
            <Heading>{t('design.elements.icons')}</Heading>
            <div className="mb-2 flex gap-1 rounded-md bg-[var(--bg-subtle)] p-0.5 text-xs">
                <Segment active={!style} onClick={() => setStyle(null)}>
                    {t('design.elements.all')}
                </Segment>
                {(['line', 'solid', 'duotone'] as const).map((key) => (
                    <Segment key={key} active={style === key} onClick={() => setStyle(key)}>
                        {t(`design.elements.icon_${key}`)}
                    </Segment>
                ))}
            </div>
            {icons === null && <Skeleton className="h-40 w-full" />}
            {icons?.length === 0 && (
                <p className="text-xs text-[var(--text-secondary)]">{t('design.elements.noIcons')}</p>
            )}
            <div className="grid grid-cols-6 gap-1">
                {icons?.map((icon) => {
                    const element: NewElement = {
                        type: 'svg',
                        name: icon.icon,
                        svg: icon.svg,
                        color: '#111827',
                        w: side * 0.12,
                        h: side * 0.12,
                    };
                    return (
                        <button
                            key={icon.icon}
                            type="button"
                            title={icon.icon}
                            aria-label={icon.icon}
                            className="rounded p-1.5 hover:bg-[var(--bg-hover)] [&_svg]:w-full"
                            onClick={() => insert([element])}
                            {...dragProps([element])}
                        >
                            {/* Our own icon file, not something people upload. */}
                            <span dangerouslySetInnerHTML={{ __html: icon.svg }} />
                        </button>
                    );
                })}
            </div>
        </>
    );
}

function LinePicture({ element, flat }: { element: NewElement; flat: boolean }) {
    const { engine } = useDesignEditor();
    const drawing = useMemo(() => {
        const color = '#64748b';
        const made = engine.measure({
            id: 'line',
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            ...element,
            stroke: { ...element.stroke!, color, width: flat ? 6 : 5 },
        });
        return engine.draw(made, `lp${element.route ?? ''}${element.end ?? ''}${element.stroke?.dash ?? ''}-`);
    }, [engine, element, flat]);
    return (
        <svg
            viewBox={flat ? '-8 -20 256 40' : '-8 -12 216 124'}
            className="w-full"
            dangerouslySetInnerHTML={{ __html: drawing }}
        />
    );
}

// Text

function TextPanel() {
    const { t } = useTranslation();
    const { insert, sheetSize, brand } = useDesignEditor();
    const side = Math.min(sheetSize.w, sheetSize.h);
    const { heading_font: headingFont, body_font: bodyFont } = brand.kit;
    const kinds = [
        ['heading', 0.1, 800, headingFont],
        ['subheading', 0.05, 600, headingFont],
        ['body', 0.025, 400, bodyFont],
    ] as const;
    return (
        <>
            <div className="space-y-1.5">
                {kinds.map(([kind, size, weight, font]) => {
                    const element: NewElement = {
                        type: 'text',
                        text: t(`design.text.${kind}`),
                        size: Math.round(side * size),
                        weight,
                        font: font ?? undefined,
                    };
                    return (
                        <button
                            key={kind}
                            type="button"
                            className="block w-full rounded-md border border-[var(--border-default)] px-3 py-2.5 text-left hover:bg-[var(--bg-hover)]"
                            style={{
                                fontSize: { heading: 22, subheading: 16, body: 13 }[kind],
                                fontWeight: weight,
                                fontFamily: font ? `"${cssFont(font)}"` : undefined,
                            }}
                            onClick={() => insert([element])}
                            {...dragProps([element])}
                        >
                            {t(`design.text.add_${kind}`)}
                        </button>
                    );
                })}
            </div>
            <Heading>{t('design.text.pairs')}</Heading>
            <div className="grid grid-cols-2 gap-2">
                {TEXT_PAIRS.map((pair) => (
                    <PairButton key={pair.key} pair={pair} side={side} />
                ))}
            </div>
        </>
    );
}

function PairButton({ pair, side }: { pair: (typeof TEXT_PAIRS)[number]; side: number }) {
    const { t } = useTranslation();
    const { engine, generation, insert } = useDesignEditor();
    useEffect(() => {
        void engine.needFonts(pair.elements.map((element) => element.font!));
    }, [engine, pair]);
    const make = useCallback(
        (scale: number): DesignElement[] => {
            const texts = [t('design.text.pairTitle'), t('design.text.pairBody')];
            let y = 0;
            return pair.elements.map((element, index) => {
                const made = engine.measure({
                    id: `${pair.key}${index}`,
                    x: 0,
                    y,
                    w: 0,
                    h: 0,
                    ...element,
                    text: texts[index],
                    size: element.size! * scale,
                });
                y += made.h + scale * 0.01;
                return made;
            });
        },
        [engine, pair, t],
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps -- a new generation has more fonts
    const { drawing, w, h } = useMemo(() => {
        const elements = make(500);
        return {
            drawing: elements.map((element) => engine.draw(element, 'pair-')).join(''),
            w: Math.max(...elements.map((element) => element.w)),
            h: elements.at(-1)!.y + elements.at(-1)!.h,
        };
    }, [engine, generation, make]);
    return (
        <button
            type="button"
            aria-label={t(`design.text.pair_${pair.key}` as TranslationKey)}
            className="flex h-20 items-center rounded-md border border-[var(--border-default)] bg-white p-2 hover:border-[var(--border-strong)]"
            onClick={() => insert(make(side))}
        >
            <svg
                viewBox={`0 0 ${w} ${h}`}
                className="max-h-full w-full"
                dangerouslySetInnerHTML={{ __html: drawing }}
            />
        </button>
    );
}

// Photos

function PhotosPanel() {
    const { t } = useTranslation();
    const { selected, insert, update, pageId, sheetSize } = useDesignEditor();
    const [query, setQuery] = useState('');
    const [photos, setPhotos] = useState<DesignPhoto[] | null>(null);
    const [next, setNext] = useState(1);
    const [busy, setBusy] = useState(false);
    const [adding, setAdding] = useState<string | null>(null);

    const search = async (page: number) => {
        if (!query.trim()) return;
        setBusy(true);
        const answer = await docsRequest<{ photos: DesignPhoto[] }>(
            'GET',
            `/design/photos?${new URLSearchParams({ q: query, page: String(page) })}`,
        );
        setBusy(false);
        if (!answer.ok) {
            toast.error(answer.message ?? t('design.photos.failed'));
            return;
        }
        const found = answer.data?.photos ?? [];
        setPhotos((before) => (page === 1 ? found : [...(before ?? []), ...found]));
        setNext(found.length > 0 ? page + 1 : 0);
    };

    const add = async (photo: DesignPhoto) => {
        setAdding(photo.url);
        const answer = await docsRequest<{ src: string; width: number; height: number }>(
            'POST',
            `/docs/${pageId}/design/images`,
            { url: photo.url, name: photo.title },
        );
        setAdding(null);
        if (!answer.ok || !answer.data) {
            toast.error(answer.message ?? t('design.photos.failed'));
            return;
        }
        const { src, width, height } = answer.data;
        const ratio = width / height || 1;
        const [frame] = selected;
        if (selected.length === 1 && frame.type === 'image' && !frame.src) {
            update([frame.id], { src, ratio });
            return;
        }
        const w = Math.min(sheetSize.w * 0.6, sheetSize.h * 0.6 * ratio);
        insert([{ type: 'image', src, ratio, w, h: w / ratio, name: photo.title.slice(0, 200) }]);
    };

    return (
        <>
            <form
                className="flex gap-1.5"
                onSubmit={(event) => {
                    event.preventDefault();
                    void search(1);
                }}
            >
                <Input
                    value={query}
                    placeholder={t('design.photos.search')}
                    aria-label={t('design.photos.search')}
                    className="h-8"
                    onChange={(event) => setQuery(event.target.value)}
                />
                <Button
                    type="submit"
                    size="icon"
                    className="shrink-0"
                    aria-label={t('design.photos.go')}
                    disabled={busy}
                >
                    <Search className="h-4 w-4" />
                </Button>
            </form>
            <p className="my-2 text-xs text-[var(--text-secondary)]">{t('design.photos.hint')}</p>
            {photos?.length === 0 && <p className="text-xs">{t('design.photos.none')}</p>}
            <div className="columns-2 gap-1.5">
                {photos?.map((photo) => (
                    <button
                        key={photo.url}
                        type="button"
                        title={`${photo.title} — ${photo.creator}`}
                        disabled={!!adding}
                        className={cn(
                            'mb-1.5 block w-full overflow-hidden rounded bg-[var(--bg-subtle)]',
                            adding === photo.url && 'animate-pulse',
                        )}
                        onClick={() => void add(photo)}
                    >
                        <img
                            src={photo.thumbnail}
                            alt={photo.title}
                            loading="lazy"
                            referrerPolicy="no-referrer"
                            className="w-full"
                            style={{
                                aspectRatio: photo.width && photo.height ? photo.width / photo.height : undefined,
                            }}
                        />
                    </button>
                ))}
            </div>
            {busy && <Skeleton className="h-32 w-full" />}
            {photos && photos.length > 0 && next > 0 && !busy && (
                <Button variant="outline" size="sm" className="w-full" onClick={() => void search(next)}>
                    {t('design.photos.more')}
                </Button>
            )}
        </>
    );
}

// Uploads

interface Upload {
    id: number;
    filename: string;
    mime_type: string;
    url: string;
}

function UploadsPanel() {
    const { t } = useTranslation();
    const { pageId, insert, addImages, brand, sheetSize, selected, update } = useDesignEditor();
    const [files, setFiles] = useState<Upload[] | null>(null);
    const input = useRef<HTMLInputElement>(null);

    const load = useCallback(async () => {
        const answer = await docsRequest<{ assets: Upload[] } | Upload[]>('GET', `/docs/${pageId}/assets`);
        const list = Array.isArray(answer.data) ? answer.data : (answer.data?.assets ?? []);
        setFiles(list.filter((file) => file.mime_type.startsWith('image/')));
    }, [pageId]);
    useEffect(() => void load(), [load]);

    const place = (src: string, name: string, picture: HTMLImageElement) => {
        const ratio = picture.naturalWidth / picture.naturalHeight || 1;
        const [frame] = selected;
        if (selected.length === 1 && frame.type === 'image' && !frame.src) update([frame.id], { src, ratio });
        else {
            const w = Math.min(sheetSize.w * 0.6, sheetSize.h * 0.6 * ratio, picture.naturalWidth);
            insert([{ type: 'image', src, ratio, w, h: w / ratio, name }]);
        }
    };

    return (
        <>
            <input
                ref={input}
                type="file"
                multiple
                accept="image/png,image/jpeg,image/webp,image/gif,image/svg+xml"
                hidden
                onChange={(event) => {
                    const chosen = [...(event.target.files ?? [])];
                    event.target.value = '';
                    void addImages(chosen).then(load);
                }}
            />
            <Button className="w-full" onClick={() => input.current?.click()}>
                <Upload className="h-4 w-4" />
                {t('design.uploads.add')}
            </Button>
            <p className="my-2 text-xs text-[var(--text-secondary)]">{t('design.uploads.hint')}</p>
            {brand.logos.length > 0 && (
                <>
                    <Heading>{t('design.brand.logos')}</Heading>
                    <LogoGrid />
                    <Heading>{t('design.uploads.files')}</Heading>
                </>
            )}
            {files === null && <Skeleton className="h-32 w-full" />}
            {files?.length === 0 && <p className="text-xs text-[var(--text-secondary)]">{t('design.uploads.none')}</p>}
            <div className="grid grid-cols-2 gap-1.5">
                {files?.map((file) => (
                    <button
                        key={file.id}
                        type="button"
                        title={file.filename}
                        className="aspect-square overflow-hidden rounded bg-[var(--bg-subtle)]"
                        onClick={(event) =>
                            place(`asset:${file.id}`, file.filename, event.currentTarget.querySelector('img')!)
                        }
                    >
                        <img
                            src={file.url}
                            alt={file.filename}
                            loading="lazy"
                            className="h-full w-full object-contain"
                        />
                    </button>
                ))}
            </div>
        </>
    );
}

function LogoGrid({ onRemove }: { onRemove?: (id: number) => void }) {
    const { t } = useTranslation();
    const { brand, pageId, insert, sheetSize } = useDesignEditor();
    const add = async (logo: { id: number; name: string }) => {
        const answer = await docsRequest<{ src: string; width: number; height: number }>(
            'POST',
            `/docs/${pageId}/design/images`,
            { logo_id: logo.id },
        );
        if (!answer.ok || !answer.data) {
            toast.error(answer.message ?? t('design.photos.failed'));
            return;
        }
        const ratio = answer.data.width / answer.data.height || 1;
        const w = sheetSize.w * 0.25;
        insert([{ type: 'image', src: answer.data.src, ratio, w, h: w / ratio, name: logo.name }]);
    };
    return (
        <div className="grid grid-cols-3 gap-1.5">
            {brand.logos.map((logo) => (
                <div key={logo.id} className="group relative">
                    <button
                        type="button"
                        title={logo.name}
                        className="aspect-square w-full rounded bg-[var(--bg-subtle)] p-1.5"
                        onClick={() => void add(logo)}
                    >
                        <img src={logo.url} alt={logo.name} className="h-full w-full object-contain" />
                    </button>
                    {onRemove && (
                        <Button
                            variant="outline"
                            size="icon"
                            className="absolute top-0.5 right-0.5 h-6 w-6 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                            aria-label={t('design.brand.remove', { name: logo.name })}
                            onClick={() => onRemove(logo.id)}
                        >
                            <Trash2 className="h-3 w-3" />
                        </Button>
                    )}
                </div>
            ))}
        </div>
    );
}

// Brand

function BrandPanel() {
    const { t } = useTranslation();
    const { brand, reloadBrand, store, sheet } = useDesignEditor();
    const { kit, can_edit: canEdit } = brand;
    const files = useRef<HTMLInputElement>(null);
    const [kind, setKind] = useState<'logo' | 'font'>('logo');

    const save = async (set: Partial<typeof kit>) => {
        const answer = await docsRequest('PUT', '/design/brand', { kit: { ...kit, ...set } });
        if (!answer.ok) toast.error(answer.message ?? t('design.brand.failed'));
        await reloadBrand();
    };
    const upload = async (file: File) => {
        const form = new FormData();
        const base = file.name.replace(/\.[^.]+$/, '');
        // Brand-BoldItalic.ttf: the look is in the name of the file.
        const look = base.split(/[-_ ]/).slice(1).join('').toLowerCase();
        const weights: [string, number][] = [
            ['thin', 100],
            ['extralight', 200],
            ['light', 300],
            ['medium', 500],
            ['semibold', 600],
            ['extrabold', 800],
            ['bold', 700],
            ['black', 900],
        ];
        form.append('file', file);
        form.append('kind', kind);
        form.append('name', kind === 'font' ? base.split(/[-_]/)[0] : base);
        if (kind === 'font') {
            form.append('weight', String(weights.find(([name]) => look.includes(name))?.[1] ?? 400));
            form.append('italic', look.includes('italic') ? '1' : '0');
        }
        const response = await fetch('/design/brand/files', {
            method: 'POST',
            credentials: 'same-origin',
            headers: buildUploadHeaders(),
            body: form,
        });
        if (!response.ok) {
            const body = await response.json().catch(() => null);
            toast.error(body?.errors ? String(Object.values(body.errors).flat()[0]) : t('design.brand.failed'));
        }
        await reloadBrand();
    };
    const remove = async (id: number) => {
        await docsRequest('DELETE', `/design/brand/files/${id}`);
        await reloadBrand();
    };

    /** Swaps the colors of the design for those of a palette, dark for dark and light for light. */
    const applyPalette = (colors: string[]) => {
        const light = (color: string) =>
            [1, 3, 5].reduce(
                (sum, at, index) => sum + Number.parseInt(color.slice(at, at + 2), 16) * [0.299, 0.587, 0.114][index],
                0,
            );
        const now = [...new Set(colorsOf(store.document).map((color) => color.slice(0, 7)))]
            .filter((color) => !['#ffffff', '#000000'].includes(color))
            .sort((a, b) => light(a) - light(b));
        const wanted = [...colors].sort((a, b) => light(a) - light(b));
        const swap = Object.fromEntries(
            now.map((color, index) => [
                color,
                wanted[now.length === 1 ? 0 : Math.round((index * (wanted.length - 1)) / (now.length - 1))],
            ]),
        );
        const ops: DesignOp[] = [{ op: 'update_design', set: { palette: colors } }];
        if (now.length > 0) ops.unshift({ op: 'recolor', colors: swap });
        store.run(ops);
    };

    const applyFonts = () => {
        const { heading_font: heading, body_font: body } = kit;
        const texts = store.document.pages
            .flatMap((page) => page.elements)
            .filter((element) => element.type === 'text' || element.type === 'shape');
        const largest = Math.max(...sheet.elements.map((element) => element.size ?? 0));
        store.run(
            texts.flatMap((element) => {
                const font = (element.size ?? 24) >= largest * 0.5 ? heading : body;
                return font ? [{ op: 'update', ids: [element.id], set: { font } }] : [];
            }),
        );
    };

    return (
        <>
            <p className="text-xs text-[var(--text-secondary)]">
                {t(canEdit ? 'design.brand.hint' : 'design.brand.readOnly')}
            </p>
            <input
                ref={files}
                type="file"
                hidden
                accept={kind === 'font' ? '.ttf,.otf' : 'image/png,image/jpeg,image/webp'}
                onChange={(event) => {
                    const file = event.target.files?.[0];
                    event.target.value = '';
                    if (file) void upload(file);
                }}
            />
            <Heading>{t('design.brand.colors')}</Heading>
            <div className="flex flex-wrap items-center gap-1.5">
                {kit.colors.map((item, index) => (
                    <ToolPopover
                        // eslint-disable-next-line react/no-array-index-key -- colors have no other name
                        key={index}
                        label={item.name || item.color}
                        text={
                            <span
                                className="h-6 w-6 rounded border border-black/15"
                                style={{ background: cssFill(item.color) }}
                            />
                        }
                    >
                        <ColorPanel
                            value={item.color}
                            onChange={(color) =>
                                canEdit &&
                                void save({
                                    colors: kit.colors.map((other, at) => (at === index ? { ...other, color } : other)),
                                })
                            }
                        />
                        {canEdit && (
                            <Button
                                variant="outline"
                                size="sm"
                                className="mt-3 w-full"
                                onClick={() => void save({ colors: kit.colors.filter((_, at) => at !== index) })}
                            >
                                {t('design.brand.removeColor')}
                            </Button>
                        )}
                    </ToolPopover>
                ))}
                {canEdit && (
                    <Button
                        variant="outline"
                        size="sm"
                        onClick={() => void save({ colors: [...kit.colors, { name: '', color: '#2563eb' }] })}
                    >
                        {t('design.brand.addColor')}
                    </Button>
                )}
            </div>
            {kit.colors.length > 1 && (
                <Button
                    variant="outline"
                    size="sm"
                    className="mt-2 w-full"
                    onClick={() => applyPalette(kit.colors.map((item) => item.color.slice(0, 7)))}
                >
                    {t('design.brand.applyColors')}
                </Button>
            )}
            <Heading>{t('design.brand.fonts')}</Heading>
            <div className="space-y-1.5">
                {(['heading_font', 'body_font'] as const).map((key) => (
                    <div key={key} className="flex items-center justify-between text-xs">
                        <span className="text-[var(--text-secondary)]">{t(`design.brand.${key}`)}</span>
                        {canEdit ? (
                            <ToolPopover label={t(`design.brand.${key}`)} text={kit[key] ?? t('design.brand.choose')}>
                                <FontList value={kit[key] ?? undefined} onPick={(font) => void save({ [key]: font })} />
                            </ToolPopover>
                        ) : (
                            <span>{kit[key] ?? '—'}</span>
                        )}
                    </div>
                ))}
                {(kit.heading_font || kit.body_font) && (
                    <Button variant="outline" size="sm" className="w-full" onClick={applyFonts}>
                        {t('design.brand.applyFonts')}
                    </Button>
                )}
                {brand.fonts
                    .filter((font) => font.category === 'brand')
                    .map((font) => (
                        <div
                            key={font.family}
                            className="flex items-center justify-between text-sm"
                            style={{ fontFamily: `"${cssFont(font.family)}"` }}
                        >
                            {font.family}
                            {canEdit && (
                                <Button
                                    variant="ghost"
                                    size="icon"
                                    className="h-6 w-6"
                                    aria-label={t('design.brand.remove', { name: font.family })}
                                    onClick={() => font.files.forEach((file) => file.id && void remove(file.id))}
                                >
                                    <Trash2 className="h-3 w-3" />
                                </Button>
                            )}
                        </div>
                    ))}
                {canEdit && (
                    <Button
                        variant="outline"
                        size="sm"
                        className="w-full"
                        onClick={() => {
                            setKind('font');
                            setTimeout(() => files.current?.click());
                        }}
                    >
                        {t('design.brand.addFont')}
                    </Button>
                )}
            </div>
            <Heading>{t('design.brand.logos')}</Heading>
            <LogoGrid onRemove={canEdit ? (id) => void remove(id) : undefined} />
            {canEdit && (
                <Button
                    variant="outline"
                    size="sm"
                    className="mt-1.5 w-full"
                    onClick={() => {
                        setKind('logo');
                        setTimeout(() => files.current?.click());
                    }}
                >
                    {t('design.brand.addLogo')}
                </Button>
            )}
            <Heading>{t('design.brand.guidance')}</Heading>
            <Textarea
                key={kit.guidance}
                defaultValue={kit.guidance}
                rows={4}
                readOnly={!canEdit}
                placeholder={t('design.brand.guidanceHint')}
                aria-label={t('design.brand.guidance')}
                className="text-xs"
                onBlur={(event) =>
                    canEdit && event.target.value !== kit.guidance && void save({ guidance: event.target.value })
                }
            />
            <Heading>{t('design.brand.palettes')}</Heading>
            <div className="grid grid-cols-2 gap-1.5">
                {PALETTES.map((colors) => (
                    <button
                        key={colors.join()}
                        type="button"
                        aria-label={t('design.brand.usePalette', { colors: colors.join(', ') })}
                        className="flex h-8 overflow-hidden rounded border border-[var(--border-default)]"
                        onClick={() => applyPalette(colors)}
                    >
                        {colors.map((color) => (
                            <span key={color} className="h-full flex-1" style={{ background: color }} />
                        ))}
                    </button>
                ))}
            </div>
        </>
    );
}

// Layers

export function nameOf(element: DesignElement, t: (key: TranslationKey) => string): string {
    const text = element.runs?.map((run) => run.text).join('') || element.name;
    return text?.trim().slice(0, 60) || t(`design.kinds.${element.type}`);
}

function LayersPanel() {
    const { t } = useTranslation();
    const { engine, generation, sheet, selection, select, update, store } = useDesignEditor();
    const [dragged, setDragged] = useState<string | null>(null);
    const layers = [...sheet.elements].reverse();
    const drop = (target: string) => {
        if (!dragged || dragged === target) return;
        const ids = sheet.elements.map((element) => element.id);
        const from = ids.indexOf(dragged);
        const to = ids.indexOf(target);
        ids.splice(from, 1);
        ids.splice(to, 0, dragged);
        store.run([{ op: 'arrange', page: sheet.id, ids }]);
        setDragged(null);
    };
    if (layers.length === 0) return <p className="text-xs text-[var(--text-secondary)]">{t('design.layers.none')}</p>;
    return (
        <ul className="space-y-0.5">
            {layers.map((element) => (
                <li
                    key={element.id}
                    draggable={store.editable}
                    className={cn(
                        'group flex items-center gap-1 rounded-md px-1 py-1 hover:bg-[var(--bg-hover)]',
                        selection.includes(element.id) && 'bg-[var(--accent-subtle)]',
                        element.hidden && 'opacity-50',
                    )}
                    onDragStart={() => setDragged(element.id)}
                    onDragOver={(event) => event.preventDefault()}
                    onDrop={() => drop(element.id)}
                >
                    <button
                        type="button"
                        className="flex min-w-0 flex-1 items-center gap-2 text-left text-xs"
                        onClick={(event) => select(event.shiftKey ? [...selection, element.id] : [element.id])}
                    >
                        <LayerPicture engine={engine} generation={generation} element={element} />
                        <span className="truncate">{nameOf(element, t)}</span>
                    </button>
                    {store.editable && (
                        <>
                            <Button
                                variant="ghost"
                                size="icon"
                                className={cn(
                                    'h-6 w-6',
                                    !element.locked && 'opacity-0 group-hover:opacity-100 focus-visible:opacity-100',
                                )}
                                aria-label={t(element.locked ? 'design.actions.unlock' : 'design.actions.lock')}
                                onClick={() => update([element.id], { locked: !element.locked })}
                            >
                                {element.locked ? <Lock className="h-3 w-3" /> : <Unlock className="h-3 w-3" />}
                            </Button>
                            <Button
                                variant="ghost"
                                size="icon"
                                className={cn(
                                    'h-6 w-6',
                                    !element.hidden && 'opacity-0 group-hover:opacity-100 focus-visible:opacity-100',
                                )}
                                aria-label={t(element.hidden ? 'design.layers.show' : 'design.layers.hide')}
                                onClick={() => update([element.id], { hidden: !element.hidden })}
                            >
                                {element.hidden ? <EyeOff className="h-3 w-3" /> : <Eye className="h-3 w-3" />}
                            </Button>
                        </>
                    )}
                </li>
            ))}
        </ul>
    );
}

function LayerPicture({
    engine,
    generation,
    element,
}: {
    engine: ReturnType<typeof useDesignEditor>['engine'];
    generation: number;
    element: DesignElement;
}) {
    // eslint-disable-next-line react-hooks/exhaustive-deps -- a new generation has more fonts
    const drawing = useMemo(
        () => engine.draw({ ...element, hidden: false, rotation: 0 }, 'layer-'),
        [engine, generation, element],
    );
    // A whole line of text is too small to see at this size.
    if (element.type === 'text') {
        return (
            <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded bg-[var(--bg-subtle)] text-[var(--text-secondary)]">
                <Type className="h-4 w-4" />
            </span>
        );
    }
    return (
        <svg
            viewBox={`${element.x} ${element.y} ${Math.max(element.w, 1)} ${Math.max(element.h, 1)}`}
            className="h-8 w-8 shrink-0 rounded bg-[repeating-conic-gradient(#e5e7eb_0_25%,#fff_0_50%)] bg-[length:8px_8px]"
            dangerouslySetInnerHTML={{ __html: drawing }}
        />
    );
}

// Check

function CheckPanel({ problems }: { problems: DesignProblem[] }) {
    const { t } = useTranslation();
    const { store, goToSheet, select } = useDesignEditor();
    const about = ({ page, ids }: DesignProblem) => {
        const element = store.document.pages[page - 1]?.elements.find((item) => item.id === ids[0]);
        return element && nameOf(element, t);
    };
    if (problems.length === 0) return <p className="text-xs text-[var(--text-secondary)]">{t('design.check.none')}</p>;
    return (
        <ul className="space-y-1.5">
            {problems.map((problem) => (
                <li key={`${problem.page}${problem.kind}${problem.ids.join()}`}>
                    <button
                        type="button"
                        title={problem.problem}
                        className="w-full rounded-md border border-[var(--border-default)] p-2 text-left text-xs hover:bg-[var(--bg-hover)]"
                        onClick={() => {
                            goToSheet(store.document.pages[problem.page - 1].id);
                            select(problem.ids);
                        }}
                    >
                        <span className="block text-[var(--text-secondary)]">
                            {t('design.pages.number', { number: problem.page })}
                        </span>
                        {t(`design.check.${problem.kind}` as TranslationKey)}
                        {about(problem) && <span className="block truncate font-medium">{about(problem)}</span>}
                    </button>
                </li>
            ))}
        </ul>
    );
}
