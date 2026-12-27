import {
    AlignCenter,
    AlignCenterHorizontal,
    AlignCenterVertical,
    AlignEndHorizontal,
    AlignEndVertical,
    AlignHorizontalDistributeCenter,
    AlignJustify,
    AlignLeft,
    AlignRight,
    AlignStartHorizontal,
    AlignStartVertical,
    AlignVerticalDistributeCenter,
    Baseline,
    Bold,
    BringToFront,
    CaseUpper,
    ChevronDown,
    Copy,
    Crop,
    FlipHorizontal2,
    FlipVertical2,
    Group,
    ImageUp,
    Italic,
    Link2,
    List,
    ListChecks,
    ListOrdered,
    Lock,
    type LucideIcon,
    Minus,
    Move,
    PaintRoller,
    Plus,
    Scissors,
    SendToBack,
    Sparkles,
    Strikethrough,
    Trash2,
    Underline,
    Ungroup,
    Unlock,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { type TranslationKey, useTranslation } from '@/i18n';
import { cutOut } from '@/lib/design/cutout';
import { cssFont } from '@/lib/design/engine';
import { fromUnit, toUnit } from '@/lib/design/geometry';
import { FILTERS } from '@/lib/design/presets';
import { type RunStyle, runsOf, styleAll, styleAt, textOf } from '@/lib/design/runs';
import { cn } from '@/lib/utils';
import type { ChartKind, DesignElement, LineCap, PhotoFilter, Stroke, TextEffect } from '@/types/design';
import { ColorPanel, FillButton, Segment, Slider } from './DesignColor';
import { Choice, Tick } from './DesignFields';
import { useDesignEditor } from './DesignContext';

export function ToolButton({
    icon: Icon,
    label,
    shortcut,
    active,
    ...props
}: { icon: LucideIcon; label: string; shortcut?: string; active?: boolean } & React.ComponentProps<'button'>) {
    return (
        <Tooltip>
            <TooltipTrigger asChild>
                <Button
                    variant="ghost"
                    size="icon"
                    aria-label={label}
                    aria-pressed={active}
                    className={cn('shrink-0', active && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]')}
                    // Keeps the cursor in a text that is being edited.
                    onMouseDown={(event) => event.preventDefault()}
                    {...props}
                >
                    <Icon className="h-4 w-4" />
                </Button>
            </TooltipTrigger>
            <TooltipContent>{shortcut ? `${label} (${shortcut})` : label}</TooltipContent>
        </Tooltip>
    );
}

export function ToolPopover({
    label,
    icon: Icon,
    text,
    active,
    className,
    children,
}: {
    label: string;
    icon?: LucideIcon;
    text?: React.ReactNode;
    active?: boolean;
    className?: string;
    children: React.ReactNode;
}) {
    return (
        <Popover>
            <PopoverTrigger asChild>
                <Button
                    variant="ghost"
                    size="sm"
                    aria-label={label}
                    title={text ? undefined : label}
                    className={cn('shrink-0 gap-1 px-2', active && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]')}
                >
                    {Icon && <Icon className="h-4 w-4" />}
                    {text}
                </Button>
            </PopoverTrigger>
            <PopoverContent align="start" className={cn('max-h-[70vh] w-64 overflow-y-auto p-3', className)}>
                {children}
            </PopoverContent>
        </Popover>
    );
}

function Divider() {
    return <span className="mx-1 h-5 w-px shrink-0 bg-[var(--border-default)]" />;
}

export function FontList({ value, onPick }: { value?: string; onPick: (family: string) => void }) {
    const { t } = useTranslation();
    const { engine } = useDesignEditor();
    const [query, setQuery] = useState('');
    const found = engine.fonts.filter((font) => font.family.toLowerCase().includes(query.trim().toLowerCase()));
    useEffect(() => {
        void engine.needFonts(engine.fonts.map((font) => font.family));
    }, [engine]);
    return (
        <>
            <Input
                value={query}
                placeholder={t('design.text.findFont')}
                aria-label={t('design.text.findFont')}
                className="mb-2 h-8"
                onChange={(event) => setQuery(event.target.value)}
            />
            <div className="max-h-72 overflow-y-auto">
                {found.map((font) => (
                    <button
                        key={font.family}
                        type="button"
                        className={cn(
                            'block w-full truncate rounded px-2 py-1.5 text-left text-base hover:bg-[var(--bg-hover)]',
                            font.family === value && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]',
                        )}
                        style={{ fontFamily: `"${cssFont(font.family)}"` }}
                        onClick={() => onPick(font.family)}
                    >
                        {font.family}
                    </button>
                ))}
            </div>
        </>
    );
}

function TextTools({ elements }: { elements: DesignElement[] }) {
    const { t } = useTranslation();
    const { engine, store, text, update } = useDesignEditor();
    const first = elements[0];
    const ids = elements.map((element) => element.id);
    const part = text && text.id === first.id && text.end > text.start ? text : null;
    const runs = runsOf(first);
    const look = styleAt(first, runs, part?.start ?? 0, part?.end ?? textOf(runs).length);
    const size = look.size ?? first.size ?? 24;
    const font = look.font ?? first.font ?? 'Inter';
    const family = engine.fonts.find((item) => item.family === font);
    const boldest = Math.max(
        400,
        ...(family?.files ?? []).map((file) => file.weight).filter((weight) => weight <= 700),
    );
    const isBold = (look.weight ?? 400) >= 600;

    /** Changes the selected characters while typing, and whole texts otherwise. */
    const style = (set: RunStyle) => {
        if (set.font) void engine.needFonts([set.font]);
        if (text && text.id === first.id) window.dispatchEvent(new CustomEvent('design-text-style', { detail: set }));
        else store.run(elements.map((element) => ({ op: 'update', ids: [element.id], set: styleAll(element, set) })));
    };
    const whole = (set: Record<string, unknown>) => update(ids, set);
    const aligns = { left: AlignLeft, center: AlignCenter, right: AlignRight, justify: AlignJustify } as const;
    const align = first.align ?? (first.type === 'shape' ? 'center' : 'left');
    const nextAlign = { left: 'center', center: 'right', right: 'justify', justify: 'left' } as const;
    const lists = { bullet: List, number: ListOrdered, check: ListChecks } as const;

    return (
        <>
            <ToolPopover label={t('design.text.font')} text={<span className="max-w-28 truncate">{font}</span>}>
                <FontList value={font} onPick={(family) => style({ font: family })} />
            </ToolPopover>
            <div className="flex shrink-0 items-center rounded-md border border-[var(--border-default)]">
                <Button
                    variant="ghost"
                    size="icon"
                    className="h-7 w-6"
                    aria-label={t('design.text.smaller')}
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={() => style({ size: Math.max(1, Math.round(size) - 1) })}
                >
                    <Minus className="h-3 w-3" />
                </Button>
                <input
                    key={size}
                    defaultValue={Math.round(size * 10) / 10}
                    aria-label={t('design.text.size')}
                    inputMode="decimal"
                    className="w-9 bg-transparent text-center text-xs tabular-nums outline-none"
                    onKeyDown={(event) => event.key === 'Enter' && event.currentTarget.blur()}
                    onBlur={(event) => {
                        const next = Number(event.target.value.replace(',', '.'));
                        if (next > 0 && Math.abs(next - size) > 0.05) style({ size: Math.min(next, 2000) });
                    }}
                />
                <Button
                    variant="ghost"
                    size="icon"
                    className="h-7 w-6"
                    aria-label={t('design.text.larger')}
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={() => style({ size: Math.round(size) + 1 })}
                >
                    <Plus className="h-3 w-3" />
                </Button>
            </div>
            <FillButton
                label={t('design.text.color')}
                icon={<Baseline className="h-4 w-4" />}
                value={look.color ?? first.color ?? '#111827'}
                solidOnly
                onChange={(color) => typeof color === 'string' && style({ color })}
            />
            <ToolButton
                icon={Bold}
                label={t('design.text.bold')}
                shortcut="Ctrl+B"
                active={isBold}
                onClick={() => style({ weight: isBold ? 400 : boldest })}
            />
            <ToolButton
                icon={Italic}
                label={t('design.text.italic')}
                shortcut="Ctrl+I"
                active={!!look.italic}
                onClick={() => style({ italic: !look.italic })}
            />
            <ToolButton
                icon={Underline}
                label={t('design.text.underline')}
                shortcut="Ctrl+U"
                active={!!look.underline}
                onClick={() => style({ underline: !look.underline })}
            />
            <ToolButton
                icon={Strikethrough}
                label={t('design.text.strike')}
                active={!!look.strike}
                onClick={() => style({ strike: !look.strike })}
            />
            <ToolButton
                icon={CaseUpper}
                label={t('design.text.uppercase')}
                active={!!first.uppercase}
                onClick={() => whole({ uppercase: first.uppercase ? null : true })}
            />
            <ToolButton
                icon={aligns[align]}
                label={t(`design.text.align_${align}`)}
                onClick={() => whole({ align: nextAlign[align] })}
            />
            <DropdownMenu>
                <DropdownMenuTrigger asChild>
                    <Button
                        variant="ghost"
                        size="icon"
                        aria-label={t('design.text.list')}
                        title={t('design.text.list')}
                        className={cn('shrink-0', first.list && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]')}
                    >
                        <List className="h-4 w-4" />
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start">
                    <DropdownMenuItem onSelect={() => whole({ list: null })}>
                        {t('design.text.list_none')}
                    </DropdownMenuItem>
                    {(['bullet', 'number', 'check'] as const).map((kind) => {
                        const Icon = lists[kind];
                        return (
                            <DropdownMenuItem key={kind} onSelect={() => whole({ list: kind })}>
                                <Icon className="h-3.5 w-3.5" />
                                {t(`design.text.list_${kind}`)}
                            </DropdownMenuItem>
                        );
                    })}
                </DropdownMenuContent>
            </DropdownMenu>
            <ToolPopover label={t('design.text.spacing')} text={t('design.text.spacing')}>
                <div className="space-y-3">
                    <Slider
                        label={t('design.text.letterSpacing')}
                        value={(first.letter_spacing ?? 0) * 100}
                        min={-10}
                        max={80}
                        unit="%"
                        onChange={(value) => whole({ letter_spacing: value / 100 })}
                    />
                    <Slider
                        label={t('design.text.lineHeight')}
                        value={first.line_height ?? 1.35}
                        min={0.7}
                        max={2.5}
                        step={0.05}
                        onChange={(value) => whole({ line_height: value })}
                    />
                    <Choice
                        label={t('design.text.weight')}
                        value={String(look.weight ?? 400)}
                        options={[
                            ...new Set([400, look.weight ?? 400, ...(family?.files ?? []).map((file) => file.weight)]),
                        ]
                            .sort((a, b) => a - b)
                            .map((weight) => [String(weight), String(weight)])}
                        onChange={(weight) => style({ weight: Number(weight) })}
                    />
                    {first.type === 'shape' && (
                        <div className="flex gap-1 text-xs">
                            {(['top', 'middle', 'bottom'] as const).map((place) => (
                                <Segment
                                    key={place}
                                    active={(first.valign ?? 'middle') === place}
                                    onClick={() => whole({ valign: place })}
                                >
                                    {t(`design.text.valign_${place}`)}
                                </Segment>
                            ))}
                        </div>
                    )}
                </div>
            </ToolPopover>
            {first.type === 'text' && (
                <ToolPopover
                    label={t('design.effects.title')}
                    text={t('design.effects.title')}
                    active={!!first.effect || !!first.curve || !!first.fill}
                    className="w-72"
                >
                    <EffectPanel element={first} onChange={whole} />
                </ToolPopover>
            )}
        </>
    );
}

const EFFECTS: TextEffect['type'][] = [
    'shadow',
    'lift',
    'hollow',
    'splice',
    'outline',
    'echo',
    'glitch',
    'neon',
    'background',
];

function EffectPanel({
    element,
    onChange,
}: {
    element: DesignElement;
    onChange: (set: Record<string, unknown>) => void;
}) {
    const { t } = useTranslation();
    const { engine, generation } = useDesignEditor();
    const effect = element.effect;
    const samples = useMemo(
        () =>
            [undefined, ...EFFECTS].map((type) => {
                const sample = engine.measure({
                    id: `effect-${type ?? 'none'}`,
                    type: 'text',
                    x: 0,
                    y: 0,
                    w: 0,
                    h: 0,
                    text: 'Ag',
                    size: 40,
                    font: element.font,
                    weight: element.weight ?? 700,
                    color: '#7c3aed',
                    effect: type && { type },
                });
                return { type, sample, drawing: engine.draw(sample, 'fx-') };
            }),
        // eslint-disable-next-line react-hooks/exhaustive-deps -- a new generation has more fonts
        [engine, generation, element.font, element.weight],
    );
    const set = (part: Partial<TextEffect>) => effect && onChange({ effect: { ...effect, ...part } });
    const gradient = element.fill && typeof element.fill !== 'string' && 'stops' in element.fill;
    return (
        <div className="space-y-3">
            <div className="grid grid-cols-3 gap-1.5">
                {samples.map(({ type, sample, drawing }) => (
                    <button
                        key={type ?? 'none'}
                        type="button"
                        aria-pressed={effect?.type === type}
                        className={cn(
                            'rounded-md border border-[var(--border-default)] p-1 text-[11px] text-[var(--text-secondary)]',
                            effect?.type === type && 'border-[var(--accent-primary)] text-[var(--accent-fg)]',
                        )}
                        onClick={() => onChange({ effect: type ? { type } : null })}
                    >
                        <svg
                            viewBox={`-8 -4 ${sample.w + 16} ${sample.h + 8}`}
                            className="mx-auto h-10 rounded bg-white"
                            dangerouslySetInnerHTML={{ __html: drawing }}
                        />
                        {t(`design.effects.${type ?? 'none'}`)}
                    </button>
                ))}
            </div>
            {effect && (
                <>
                    <Slider
                        label={t('design.effects.amount')}
                        value={effect.amount ?? 50}
                        min={0}
                        max={100}
                        onChange={(amount) => set({ amount })}
                    />
                    {['shadow', 'splice', 'echo'].includes(effect.type) && (
                        <Slider
                            label={t('design.effects.direction')}
                            value={effect.direction ?? 45}
                            min={0}
                            max={360}
                            unit="°"
                            onChange={(direction) => set({ direction })}
                        />
                    )}
                    {effect.type !== 'lift' && <ColorPanel value={effect.color} onChange={(color) => set({ color })} />}
                </>
            )}
            <Slider
                label={t('design.effects.curve')}
                value={element.curve ?? 0}
                min={-100}
                max={100}
                onChange={(curve) => onChange({ curve: curve || null })}
            />
            <Button
                variant="outline"
                size="sm"
                className="w-full"
                onClick={() =>
                    onChange({
                        fill: gradient
                            ? null
                            : {
                                  gradient: 'linear',
                                  stops: [
                                      { color: element.color ?? '#f97316', at: 0 },
                                      { color: '#db2777', at: 1 },
                                  ],
                              },
                    })
                }
            >
                {t(gradient ? 'design.effects.removeGradient' : 'design.effects.gradient')}
            </Button>
        </div>
    );
}

export function StrokePanel({
    value,
    clearable = true,
    onChange,
}: {
    value?: Stroke;
    clearable?: boolean;
    onChange: (stroke: Stroke | null) => void;
}) {
    const { t } = useTranslation();
    const stroke = value ?? { color: '#111827', width: 0 };
    return (
        <div className="space-y-3">
            <div className="flex gap-1 rounded-md bg-[var(--bg-subtle)] p-0.5 text-xs">
                {clearable && (
                    <Segment active={!value} onClick={() => onChange(null)}>
                        {t('design.color.none')}
                    </Segment>
                )}
                {(['solid', 'dashed', 'dotted'] as const).map((dash) => (
                    <Segment
                        key={dash}
                        active={!!value && (value.dash ?? 'solid') === dash}
                        onClick={() => onChange({ ...stroke, width: stroke.width || 2, dash })}
                    >
                        {t(`design.stroke.${dash}`)}
                    </Segment>
                ))}
            </div>
            {value && (
                <>
                    <Slider
                        label={t('design.stroke.width')}
                        value={value.width}
                        min={0.5}
                        max={60}
                        step={0.5}
                        unit=" px"
                        onChange={(width) => onChange({ ...value, width })}
                    />
                    <ColorPanel value={value.color} onChange={(color) => onChange({ ...value, color })} />
                </>
            )}
        </div>
    );
}

const CAPS: LineCap[] = ['none', 'arrow', 'triangle', 'circle', 'square', 'diamond', 'bar'];

function LineTools({ element }: { element: DesignElement }) {
    const { t } = useTranslation();
    const { update } = useDesignEditor();
    const set = (value: Record<string, unknown>) => update([element.id], value);
    return (
        <>
            <ToolPopover label={t('design.stroke.title')} text={t('design.stroke.title')}>
                <StrokePanel
                    value={element.stroke ?? { color: '#111827', width: 2 }}
                    clearable={false}
                    onChange={(stroke) => set({ stroke })}
                />
            </ToolPopover>
            <ToolPopover label={t('design.line.ends')} text={t('design.line.ends')}>
                <div className="space-y-3 text-xs">
                    {(['start', 'end'] as const).map((side) => (
                        <Choice
                            key={side}
                            label={t(`design.line.${side}`)}
                            value={element[side] ?? 'none'}
                            options={CAPS.map((cap) => [cap, t(`design.line.cap_${cap}`)])}
                            onChange={(cap) => set({ [side]: cap })}
                        />
                    ))}
                    <div className="flex gap-1">
                        {(['straight', 'elbow', 'curve'] as const).map((route) => (
                            <Segment
                                key={route}
                                active={(element.route ?? 'straight') === route}
                                onClick={() => {
                                    const angle = ((element.rotation ?? 0) * Math.PI) / 180;
                                    const [cx, cy] = [element.x + element.w / 2, element.y + element.h / 2];
                                    const isStraight = (element.route ?? 'straight') === 'straight';
                                    const [hx, hy] = isStraight
                                        ? [(Math.cos(angle) * element.w) / 2, (Math.sin(angle) * element.w) / 2]
                                        : [
                                              ((element.flip_x ? -1 : 1) * element.w) / 2,
                                              ((element.flip_y ? -1 : 1) * element.h) / 2,
                                          ];
                                    set({
                                        route,
                                        from: [cx - hx, cy - hy],
                                        to: [cx + hx, cy + hy],
                                        flip_x: null,
                                        flip_y: null,
                                    });
                                }}
                            >
                                {t(`design.line.route_${route}`)}
                            </Segment>
                        ))}
                    </div>
                </div>
            </ToolPopover>
        </>
    );
}

const ADJUST: { key: keyof Omit<PhotoFilter, 'duotone'>; min: number }[] = [
    { key: 'brightness', min: -100 },
    { key: 'contrast', min: -100 },
    { key: 'saturation', min: -100 },
    { key: 'warmth', min: -100 },
    { key: 'tint', min: -100 },
    { key: 'fade', min: 0 },
    { key: 'blur', min: 0 },
    { key: 'vignette', min: 0 },
    { key: 'sepia', min: 0 },
];

function ImageTools({ element }: { element: DesignElement }) {
    const { t } = useTranslation();
    const { engine, update, cropping, setCropping, addImages, pageId } = useDesignEditor();
    const file = useRef<HTMLInputElement>(null);
    const [cutting, setCutting] = useState(false);
    const set = (value: Record<string, unknown>) => update([element.id], value);
    const filter = element.filter ?? {};
    const crop = element.crop ?? { x: 0.5, y: 0.5, zoom: 1 };

    const removeBackground = async () => {
        setCutting(true);
        try {
            const blob = await cutOut(`/docs/${pageId}/assets/${element.src!.slice('asset:'.length)}`);
            if (!blob) {
                toast.error(t('design.image.backgroundNotPlain'));
                return;
            }
            await addImages([new File([blob], 'cutout.png', { type: 'image/png' })], { replace: element.id });
        } catch {
            toast.error(t('design.image.failed'));
        } finally {
            setCutting(false);
        }
    };

    return (
        <>
            <input
                ref={file}
                type="file"
                accept="image/png,image/jpeg,image/webp,image/gif"
                hidden
                onChange={(event) => {
                    const chosen = event.target.files?.[0];
                    event.target.value = '';
                    if (chosen) void addImages([chosen], { replace: element.id });
                }}
            />
            <ToolButton icon={ImageUp} label={t('design.image.replace')} onClick={() => file.current?.click()} />
            {element.src && (
                <>
                    <ToolPopover
                        label={t('design.image.adjust')}
                        text={t('design.image.adjust')}
                        active={!!element.filter}
                        className="w-72"
                    >
                        <div className="space-y-3">
                            <div className="grid grid-cols-4 gap-1.5">
                                <FilterSample
                                    element={element}
                                    label={t('design.filters.none')}
                                    active={!element.filter}
                                    onPick={() => set({ filter: null })}
                                />
                                {FILTERS.map((item) => (
                                    <FilterSample
                                        key={item.key}
                                        element={element}
                                        filter={item.filter}
                                        label={t(`design.filters.${item.key}` as TranslationKey)}
                                        active={JSON.stringify(item.filter) === JSON.stringify(element.filter)}
                                        onPick={() => set({ filter: item.filter })}
                                    />
                                ))}
                            </div>
                            {ADJUST.map(({ key, min }) => (
                                <Slider
                                    key={key}
                                    label={t(`design.image.${key}`)}
                                    value={filter[key] ?? 0}
                                    min={min}
                                    max={100}
                                    onChange={(value) => set({ filter: { ...filter, [key]: value } })}
                                />
                            ))}
                        </div>
                    </ToolPopover>
                    <ToolPopover label={t('design.image.crop')} icon={Crop} active={cropping === element.id}>
                        <div className="space-y-3">
                            <p className="text-xs text-[var(--text-secondary)]">{t('design.image.cropHint')}</p>
                            <Slider
                                label={t('design.image.zoom')}
                                value={crop.zoom}
                                min={1}
                                max={5}
                                step={0.05}
                                onChange={(zoom) => set({ crop: { ...crop, zoom } })}
                            />
                            <Slider
                                label={t('design.image.cropX')}
                                value={crop.x * 100}
                                min={0}
                                max={100}
                                unit="%"
                                onChange={(x) => set({ crop: { ...crop, x: x / 100 } })}
                            />
                            <Slider
                                label={t('design.image.cropY')}
                                value={crop.y * 100}
                                min={0}
                                max={100}
                                unit="%"
                                onChange={(y) => set({ crop: { ...crop, y: y / 100 } })}
                            />
                            <div className="flex gap-1 text-xs">
                                <Segment active={element.fit !== 'contain'} onClick={() => set({ fit: null })}>
                                    {t('design.image.cover')}
                                </Segment>
                                <Segment active={element.fit === 'contain'} onClick={() => set({ fit: 'contain' })}>
                                    {t('design.image.contain')}
                                </Segment>
                            </div>
                            <Button
                                variant="outline"
                                size="sm"
                                className="w-full"
                                onClick={() => setCropping(cropping === element.id ? null : element.id)}
                            >
                                {t(cropping === element.id ? 'design.image.cropDone' : 'design.image.cropDrag')}
                            </Button>
                        </div>
                    </ToolPopover>
                    <ToolButton
                        icon={Scissors}
                        label={t('design.image.removeBackground')}
                        disabled={cutting}
                        onClick={() => void removeBackground()}
                    />
                </>
            )}
            <ShapePicker
                label={t('design.image.frame')}
                value={element.shape ?? 'rect'}
                shapes={engine.shapes}
                onPick={(shape) => set({ shape })}
            />
        </>
    );
}

function FilterSample({
    element,
    filter,
    label,
    active,
    onPick,
}: {
    element: DesignElement;
    filter?: PhotoFilter;
    label: string;
    active: boolean;
    onPick: () => void;
}) {
    const { engine } = useDesignEditor();
    const drawing = useMemo(() => {
        const small = {
            id: `f-${label}`,
            type: 'image' as const,
            x: 0,
            y: 0,
            w: 60,
            h: 60,
            src: element.src,
            ratio: element.ratio,
            filter,
        };
        return engine.draw(small, 'fs-');
    }, [engine, element.src, element.ratio, filter, label]);
    return (
        <button
            type="button"
            aria-pressed={active}
            className={cn(
                'rounded-md p-0.5 text-[11px] text-[var(--text-secondary)]',
                active && 'ring-2 ring-[var(--accent-primary)]',
            )}
            onClick={onPick}
        >
            <svg viewBox="0 0 60 60" className="w-full rounded" dangerouslySetInnerHTML={{ __html: drawing }} />
            <span className="block truncate">{label}</span>
        </button>
    );
}

export function ShapePicker({
    label,
    value,
    shapes,
    onPick,
}: {
    label: string;
    value: string;
    shapes: string[];
    onPick: (shape: string) => void;
}) {
    const { engine } = useDesignEditor();
    return (
        <ToolPopover
            label={label}
            text={
                <svg viewBox="-1 -1 22 22" className="h-4 w-4" fill="none" stroke="currentColor" strokeWidth={1.5}>
                    <path d={engine.outline(value, 20, 20)} />
                </svg>
            }
        >
            <div className="grid grid-cols-6 gap-1">
                {shapes.map((shape) => (
                    <button
                        key={shape}
                        type="button"
                        aria-label={shape}
                        title={shape}
                        className={cn(
                            'rounded p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]',
                            shape === value && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]',
                        )}
                        onClick={() => onPick(shape)}
                    >
                        <svg viewBox="0 0 24 24" className="w-full" fill="currentColor" fillRule="evenodd">
                            <path d={engine.outline(shape, 24, 24)} />
                        </svg>
                    </button>
                ))}
            </div>
        </ToolPopover>
    );
}

function TableTools({ element }: { element: DesignElement }) {
    const { t } = useTranslation();
    const { update } = useDesignEditor();
    const rows = element.rows ?? [];
    const count = Math.max(1, ...rows.map((row) => row.length));
    const set = (value: Record<string, unknown>) => update([element.id], value);
    const action = (label: string, disabled: boolean, next: () => Record<string, unknown>) => (
        <Button key={label} variant="outline" size="sm" disabled={disabled} onClick={() => set(next())}>
            {t(`design.table.${label}` as TranslationKey)}
        </Button>
    );
    return (
        <>
            <ToolPopover label={t('design.table.structure')} text={t('design.table.structure')} className="w-72">
                <div className="grid grid-cols-2 gap-1.5">
                    {action('addRow', rows.length >= 100, () => ({
                        rows: [...rows, Array.from({ length: count }, () => ({ text: '' }))],
                        h: 0,
                    }))}
                    {action('removeRow', rows.length <= 1, () => ({ rows: rows.slice(0, -1), h: 0 }))}
                    {action('addColumn', count >= 20, () => ({
                        rows: rows.map((row) => [...row, { text: '' }]),
                        columns: element.columns ? [...element.columns, 1] : null,
                    }))}
                    {action('removeColumn', count <= 1, () => ({
                        rows: rows.map((row) => row.slice(0, count - 1)),
                        columns: element.columns ? element.columns.slice(0, count - 1) : null,
                    }))}
                </div>
                <Tick
                    label={t('design.table.header')}
                    checked={!!element.header}
                    onChange={(header) => set({ header })}
                    className="mt-3 text-xs"
                />
                <div className="mt-3">
                    <Slider
                        label={t('design.text.size')}
                        value={element.size ?? 14}
                        min={6}
                        max={80}
                        onChange={(size) => set({ size, h: 0 })}
                    />
                </div>
            </ToolPopover>
            <FillButton
                label={t('design.table.headerFill')}
                value={element.header_fill}
                solidOnly
                onChange={(color) => set({ header_fill: color, header: true })}
            />
            <FillButton
                label={t('design.table.headerColor')}
                value={element.header_color}
                icon={<Baseline className="h-4 w-4" />}
                solidOnly
                onChange={(color) => set({ header_color: color })}
            />
            <FillButton
                label={t('design.table.stripe')}
                value={element.stripe}
                solidOnly
                onChange={(color) => set({ stripe: color })}
            />
            <ToolPopover label={t('design.stroke.title')} text={t('design.stroke.title')}>
                <StrokePanel value={element.stroke} onChange={(stroke) => set({ stroke })} />
            </ToolPopover>
            <ToolPopover
                label={t('design.text.font')}
                text={<span className="max-w-24 truncate">{element.font ?? 'Inter'}</span>}
            >
                <FontList value={element.font} onPick={(font) => set({ font })} />
            </ToolPopover>
        </>
    );
}

export const CHART_KINDS: ChartKind[] = [
    'column',
    'bar',
    'stacked_column',
    'stacked_bar',
    'line',
    'area',
    'pie',
    'donut',
    'radar',
    'progress_bar',
    'progress_ring',
];

function ChartTools({ element }: { element: DesignElement }) {
    const { t } = useTranslation();
    const { update } = useDesignEditor();
    const set = (value: Record<string, unknown>) => update([element.id], value);
    const labels = element.labels ?? [];
    const series = element.series ?? [];
    const table = [
        ['', ...series.map((item) => item.name ?? '')].join('\t'),
        ...labels.map((label, row) => [label, ...series.map((item) => String(item.values[row] ?? ''))].join('\t')),
    ].join('\n');

    const read = (raw: string) => {
        const lines = raw
            .replace(/\r/g, '')
            .split('\n')
            .filter((line) => line.trim());
        const cells = lines.map((line) => line.split(/\t|;/));
        const [head = [], ...body] = cells;
        const count = Math.max(...cells.map((line) => line.length)) - 1;
        if (count < 1 || body.length === 0) return;
        const number = (text = '') => Number(text.trim().replace(/\s/g, '').replace(',', '.')) || 0;
        set({
            labels: body.map((line) => line[0].trim()),
            series: Array.from({ length: count }, (_, column) => ({
                ...(series[column]?.color ? { color: series[column].color } : {}),
                name: head[column + 1]?.trim() ?? '',
                values: body.map((line) => number(line[column + 1])),
            })),
        });
    };

    return (
        <>
            <ToolPopover label={t('design.chart.data')} text={t('design.chart.data')} className="w-80">
                <p className="mb-2 text-xs text-[var(--text-secondary)]">{t('design.chart.dataHint')}</p>
                <textarea
                    key={table}
                    defaultValue={table}
                    rows={8}
                    aria-label={t('design.chart.data')}
                    className="w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-2 font-mono text-xs whitespace-pre"
                    onKeyDown={(event) => {
                        event.stopPropagation();
                        if (event.key !== 'Tab') return;
                        event.preventDefault();
                        event.currentTarget.setRangeText(
                            '\t',
                            event.currentTarget.selectionStart,
                            event.currentTarget.selectionEnd,
                            'end',
                        );
                    }}
                    onBlur={(event) => event.target.value !== table && read(event.target.value)}
                />
            </ToolPopover>
            <DropdownMenu>
                <DropdownMenuTrigger asChild>
                    <Button variant="ghost" size="sm" className="shrink-0 gap-1">
                        {t(`design.chart.${element.chart ?? 'column'}`)}
                        <ChevronDown className="h-3 w-3" />
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start">
                    {CHART_KINDS.map((chart) => (
                        <DropdownMenuItem key={chart} onSelect={() => set({ chart })}>
                            {t(`design.chart.${chart}`)}
                        </DropdownMenuItem>
                    ))}
                </DropdownMenuContent>
            </DropdownMenu>
            {(element.palette ?? ['#2563eb', '#f97316', '#16a34a']).slice(0, 5).map((color, index, all) => (
                <FillButton
                    // eslint-disable-next-line react/no-array-index-key -- colors have no other name
                    key={index}
                    label={t('design.chart.color', { number: index + 1 })}
                    value={color}
                    solidOnly
                    onChange={(next) =>
                        set({ palette: (element.palette ?? all).map((item, at) => (at === index ? next : item)) })
                    }
                />
            ))}
            <ToolPopover label={t('design.chart.options')} text={t('design.chart.options')}>
                <div className="space-y-3 text-xs">
                    <Tick
                        label={t('design.chart.legend')}
                        checked={element.legend ?? series.length > 1}
                        onChange={(legend) => set({ legend })}
                    />
                    <Tick
                        label={t('design.chart.values')}
                        checked={!!element.values}
                        onChange={(values) => set({ values })}
                    />
                    <Slider
                        label={t('design.text.size')}
                        value={element.size ?? 14}
                        min={6}
                        max={80}
                        onChange={(size) => set({ size })}
                    />
                </div>
            </ToolPopover>
        </>
    );
}

function DrawingColors({ element }: { element: DesignElement }) {
    const { t } = useTranslation();
    const { update } = useDesignEditor();
    const inside = useMemo(() => {
        const found = (element.svg ?? '').toLowerCase().match(/#[\da-f]{6}\b|#[\da-f]{3}\b/g) ?? [];
        return [...new Set(found)].slice(0, 8);
    }, [element.svg]);
    return (
        <>
            {(element.svg ?? '').includes('currentColor') && (
                <FillButton
                    label={t('design.color.title')}
                    value={element.color ?? '#111827'}
                    solidOnly
                    onChange={(color) => update([element.id], { color })}
                />
            )}
            {inside.map((color) => (
                <FillButton
                    key={color}
                    label={t('design.color.replace')}
                    value={element.colors?.[color] ?? color}
                    solidOnly
                    onChange={(next) => update([element.id], { colors: { ...element.colors, [color]: next } })}
                />
            ))}
        </>
    );
}

const EDGES = [
    ['left', AlignStartVertical],
    ['center', AlignCenterVertical],
    ['right', AlignEndVertical],
    ['top', AlignStartHorizontal],
    ['middle', AlignCenterHorizontal],
    ['bottom', AlignEndHorizontal],
] as const;

function PositionPanel() {
    const { t } = useTranslation();
    const { store, selected } = useDesignEditor();
    const { unit } = store.document;
    const ids = selected.map((element) => element.id);
    const [first] = selected;
    const number = (key: 'x' | 'y' | 'w' | 'h' | 'rotation') => {
        const value = key === 'rotation' ? Math.round((first.rotation ?? 0) * 10) / 10 : toUnit(first[key], unit);
        return (
            <label key={key} className="text-xs text-[var(--text-secondary)]">
                {t(`design.position.${key}`)}
                <Input
                    key={value}
                    defaultValue={value}
                    inputMode="decimal"
                    className="mt-0.5 h-8 tabular-nums"
                    disabled={key === 'h' && first.type === 'text'}
                    onKeyDown={(event) => event.key === 'Enter' && event.currentTarget.blur()}
                    onBlur={(event) => {
                        const next = Number(event.target.value.replace(',', '.'));
                        if (!Number.isFinite(next) || next === value) return;
                        store.run([
                            {
                                op: 'update',
                                ids: [first.id],
                                set: { [key]: key === 'rotation' ? next : fromUnit(next, unit) },
                            },
                        ]);
                    }}
                />
            </label>
        );
    };
    return (
        <div className="space-y-3">
            <div className="flex justify-between">
                {EDGES.map(([to, Icon]) => (
                    <ToolButton
                        key={to}
                        icon={Icon}
                        label={t(`design.position.${to}`)}
                        onClick={() => store.run([{ op: 'align', ids, to, page: selected.length === 1 }])}
                    />
                ))}
            </div>
            {selected.length > 2 && (
                <div className="flex gap-1">
                    <ToolButton
                        icon={AlignHorizontalDistributeCenter}
                        label={t('design.position.spreadHorizontal')}
                        onClick={() => store.run([{ op: 'distribute', ids, axis: 'horizontal' }])}
                    />
                    <ToolButton
                        icon={AlignVerticalDistributeCenter}
                        label={t('design.position.spreadVertical')}
                        onClick={() => store.run([{ op: 'distribute', ids, axis: 'vertical' }])}
                    />
                </div>
            )}
            <div className="grid grid-cols-2 gap-1.5">
                {(['front', 'forward', 'backward', 'back'] as const).map((to) => (
                    <Button
                        key={to}
                        variant="outline"
                        size="sm"
                        className="justify-start"
                        onClick={() => store.run([{ op: 'order', ids, to }])}
                    >
                        {to === 'front' || to === 'forward' ? (
                            <BringToFront className="h-3.5 w-3.5" />
                        ) : (
                            <SendToBack className="h-3.5 w-3.5" />
                        )}
                        {t(`design.position.${to}`)}
                    </Button>
                ))}
            </div>
            {selected.length === 1 && (
                <div className="grid grid-cols-2 gap-2">{(['x', 'y', 'w', 'h', 'rotation'] as const).map(number)}</div>
            )}
        </div>
    );
}

const BLENDS = [
    'normal',
    'multiply',
    'screen',
    'overlay',
    'darken',
    'lighten',
    'soft-light',
    'hard-light',
    'difference',
    'luminosity',
    'color',
];

function LookPanel() {
    const { t } = useTranslation();
    const { selected, update } = useDesignEditor();
    const [first] = selected;
    const set = (value: Record<string, unknown>) =>
        update(
            selected.map((element) => element.id),
            value,
        );
    const shadow = first.shadow;
    return (
        <div className="space-y-3">
            <Slider
                label={t('design.look.opacity')}
                value={(first.opacity ?? 1) * 100}
                min={0}
                max={100}
                unit="%"
                onChange={(value) => set({ opacity: value / 100 })}
            />
            <Choice
                label={t('design.look.blend')}
                value={first.blend ?? 'normal'}
                options={BLENDS.map((blend) => [blend, t(`design.blend.${blend}` as TranslationKey)])}
                onChange={(blend) => set({ blend: blend === 'normal' ? null : blend })}
            />
            <Tick
                label={t('design.look.shadow')}
                checked={!!shadow}
                onChange={(on) => set({ shadow: on ? { x: 0, y: 8, blur: 24, color: '#00000040' } : null })}
                className="text-xs"
            />
            {shadow && (
                <>
                    <Slider
                        label={t('design.look.shadowBlur')}
                        value={shadow.blur ?? 0}
                        min={0}
                        max={100}
                        onChange={(blur) => set({ shadow: { ...shadow, blur } })}
                    />
                    <Slider
                        label={t('design.look.shadowX')}
                        value={shadow.x ?? 0}
                        min={-60}
                        max={60}
                        onChange={(x) => set({ shadow: { ...shadow, x } })}
                    />
                    <Slider
                        label={t('design.look.shadowY')}
                        value={shadow.y ?? 0}
                        min={-60}
                        max={60}
                        onChange={(y) => set({ shadow: { ...shadow, y } })}
                    />
                    <ColorPanel value={shadow.color} onChange={(color) => set({ shadow: { ...shadow, color } })} />
                </>
            )}
        </div>
    );
}

function LinkPanel() {
    const { t } = useTranslation();
    const { selected, update } = useDesignEditor();
    const [first] = selected;
    return (
        <label className="block text-xs text-[var(--text-secondary)]">
            {t('design.link.title')}
            <Input
                key={first.id + (first.link ?? '')}
                defaultValue={first.link ?? ''}
                placeholder="https://"
                className="mt-1 h-8"
                onKeyDown={(event) => event.key === 'Enter' && event.currentTarget.blur()}
                onBlur={(event) => {
                    const raw = event.target.value.trim();
                    const link = raw && !/^(https?:\/\/|mailto:|tel:)/.test(raw) ? `https://${raw}` : raw;
                    if (link !== (first.link ?? ''))
                        update(
                            selected.map((element) => element.id),
                            { link: link || null },
                        );
                }}
            />
        </label>
    );
}

export function DesignToolbar({
    onCopyStyle,
    onDuplicate,
    onDelete,
    onAskAi,
}: {
    onCopyStyle: () => void;
    onDuplicate: () => void;
    onDelete: () => void;
    onAskAi?: () => void;
}) {
    const { t } = useTranslation();
    const { engine, store, sheet, selected, update, tool, setTool, pen, setPen } = useDesignEditor();
    const ids = selected.map((element) => element.id);
    const [first] = selected;
    const kinds = new Set(selected.map((element) => element.type));
    const only = kinds.size === 1 ? first.type : null;
    const isLocked = selected.some((element) => element.locked);
    const isGroup = selected.length > 1 && !!first.group && selected.every((element) => element.group === first.group);
    const hasText =
        selected.length > 0 &&
        selected.every((element) => element.type === 'text' || (element.type === 'shape' && element.runs));

    let tools: React.ReactNode;
    if (tool === 'draw') {
        tools = (
            <>
                <FillButton
                    label={t('design.color.title')}
                    value={pen.color}
                    solidOnly
                    onChange={(color) => typeof color === 'string' && setPen({ ...pen, color })}
                />
                <div className="w-40 shrink-0">
                    <Slider
                        label={t('design.stroke.width')}
                        value={pen.width}
                        min={1}
                        max={60}
                        onChange={(width) => setPen({ ...pen, width })}
                    />
                </div>
                <Button size="sm" className="ml-2" onClick={() => setTool('select')}>
                    {t('design.draw.done')}
                </Button>
            </>
        );
    } else if (selected.length === 0) {
        tools = (
            <>
                <span className="px-2 text-xs text-[var(--text-secondary)]">{t('design.page.background')}</span>
                <FillButton
                    label={t('design.page.background')}
                    value={sheet.background ?? '#ffffff'}
                    onChange={(background) => store.run([{ op: 'update_page', page: sheet.id, set: { background } }])}
                />
                {store.document.pages.length > 1 && (
                    <Button
                        variant="ghost"
                        size="sm"
                        onClick={() =>
                            store.run(
                                store.document.pages.map((page) => ({
                                    op: 'update_page',
                                    page: page.id,
                                    set: { background: sheet.background ?? null },
                                })),
                            )
                        }
                    >
                        {t('design.page.backgroundAll')}
                    </Button>
                )}
            </>
        );
    } else {
        tools = (
            <>
                {!isLocked && (
                    <>
                        {only === 'shape' && (
                            <>
                                <FillButton
                                    label={t('design.color.fill')}
                                    value={first.fill}
                                    clearable
                                    onChange={(fill) => update(ids, { fill })}
                                />
                                <ShapePicker
                                    label={t('design.shape.change')}
                                    value={first.shape ?? 'rect'}
                                    shapes={engine.shapes}
                                    onPick={(shape) => update(ids, { shape })}
                                />
                            </>
                        )}
                        {only === 'path' && first.fill && (
                            <FillButton
                                label={t('design.color.fill')}
                                value={first.fill}
                                clearable
                                onChange={(fill) => update(ids, { fill })}
                            />
                        )}
                        {(only === 'shape' || only === 'path' || only === 'image') && (
                            <ToolPopover label={t('design.stroke.border')} text={t('design.stroke.border')}>
                                <StrokePanel value={first.stroke} onChange={(stroke) => update(ids, { stroke })} />
                                {(first.shape ?? 'rect') === 'rect' && only !== 'path' && (
                                    <div className="mt-3">
                                        <Slider
                                            label={t('design.shape.radius')}
                                            value={first.radius ?? 0}
                                            min={0}
                                            max={Math.round(Math.min(first.w, first.h) / 2)}
                                            unit=" px"
                                            onChange={(radius) => update(ids, { radius })}
                                        />
                                    </div>
                                )}
                            </ToolPopover>
                        )}
                        {hasText && <TextTools elements={selected} />}
                        {selected.length === 1 && only === 'image' && <ImageTools key={first.id} element={first} />}
                        {selected.length === 1 && only === 'line' && <LineTools element={first} />}
                        {selected.length === 1 && only === 'table' && <TableTools element={first} />}
                        {selected.length === 1 && only === 'chart' && <ChartTools element={first} />}
                        {selected.length === 1 && only === 'svg' && <DrawingColors element={first} />}
                        {selected.length === 1 && only === 'qr' && (
                            <>
                                <ToolPopover label={t('design.qr.value')} text={t('design.qr.value')}>
                                    <Input
                                        key={first.value}
                                        defaultValue={first.value}
                                        aria-label={t('design.qr.value')}
                                        onBlur={(event) =>
                                            event.target.value.trim() &&
                                            event.target.value !== first.value &&
                                            update(ids, { value: event.target.value.trim() })
                                        }
                                    />
                                </ToolPopover>
                                <FillButton
                                    label={t('design.color.title')}
                                    value={first.color ?? '#111827'}
                                    solidOnly
                                    onChange={(color) => update(ids, { color })}
                                />
                            </>
                        )}
                        {(only === 'image' || only === 'svg' || only === 'path' || only === 'shape') && (
                            <>
                                <ToolButton
                                    icon={FlipHorizontal2}
                                    label={t('design.position.flipX')}
                                    active={!!first.flip_x}
                                    onClick={() => update(ids, { flip_x: !first.flip_x })}
                                />
                                <ToolButton
                                    icon={FlipVertical2}
                                    label={t('design.position.flipY')}
                                    active={!!first.flip_y}
                                    onClick={() => update(ids, { flip_y: !first.flip_y })}
                                />
                            </>
                        )}
                        <Divider />
                        {selected.length > 1 && (
                            <ToolButton
                                icon={isGroup ? Ungroup : Group}
                                label={t(isGroup ? 'design.actions.ungroup' : 'design.actions.group')}
                                shortcut={isGroup ? 'Ctrl+Shift+G' : 'Ctrl+G'}
                                onClick={() =>
                                    update(ids, {
                                        group: isGroup ? null : `g${Math.random().toString(36).slice(2, 9)}`,
                                    })
                                }
                            />
                        )}
                        <ToolPopover label={t('design.position.title')} icon={Move} text={t('design.position.title')}>
                            <PositionPanel />
                        </ToolPopover>
                        <ToolPopover label={t('design.look.title')} text={t('design.look.title')}>
                            <LookPanel />
                        </ToolPopover>
                        <ToolPopover label={t('design.link.title')} icon={Link2} active={!!first.link}>
                            <LinkPanel />
                        </ToolPopover>
                        <ToolButton icon={PaintRoller} label={t('design.actions.copyStyle')} onClick={onCopyStyle} />
                        {onAskAi && <ToolButton icon={Sparkles} label={t('design.actions.askAi')} onClick={onAskAi} />}
                        <ToolButton
                            icon={Copy}
                            label={t('design.actions.duplicate')}
                            shortcut="Ctrl+D"
                            onClick={onDuplicate}
                        />
                    </>
                )}
                <ToolButton
                    icon={isLocked ? Lock : Unlock}
                    label={t(isLocked ? 'design.actions.unlock' : 'design.actions.lock')}
                    active={isLocked}
                    onClick={() => update(ids, { locked: !isLocked })}
                />
                {!isLocked && (
                    <ToolButton icon={Trash2} label={t('design.actions.delete')} shortcut="Del" onClick={onDelete} />
                )}
            </>
        );
    }

    return (
        // A second row lies over the canvas: pushing the page down would move it away from under the pointer.
        <div className="relative h-11">
            <div
                role="toolbar"
                aria-label={t('design.toolbar')}
                className="absolute inset-x-0 top-0 flex min-h-11 flex-wrap items-center gap-0.5 max-sm:flex-nowrap max-sm:overflow-x-auto max-sm:scrollbar-none max-sm:*:shrink-0 border-b border-[var(--border-default)] bg-[var(--bg-elevated)] px-2 py-1 whitespace-nowrap"
                data-testid="design-toolbar"
            >
                {tools}
            </div>
        </div>
    );
}
