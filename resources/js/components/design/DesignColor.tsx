import { Pipette, Plus, X } from 'lucide-react';
import { useMemo, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { DEFAULT_COLORS } from '@/lib/design/presets';
import { cn } from '@/lib/utils';
import type { DesignDocument, Fill, GradientFill } from '@/types/design';
import { useDesignEditor } from './DesignContext';

const CHECKERS = 'repeating-conic-gradient(#d1d5db 0 25%, #ffffff 0 50%) 0 0 / 10px 10px';

/** The colors a design uses, the most frequent first. */
export function colorsOf(design: DesignDocument): string[] {
    const count = new Map<string, number>();
    const add = (color: unknown) => {
        if (typeof color === 'string' && color.startsWith('#')) count.set(color, (count.get(color) ?? 0) + 1);
    };
    const addFill = (fill?: Fill) => {
        if (typeof fill === 'string') add(fill);
        else if (fill && 'stops' in fill) fill.stops.forEach((stop) => add(stop.color));
    };
    for (const page of design.pages) {
        addFill(page.background);
        for (const element of page.elements) {
            addFill(element.fill);
            add(element.color);
            add(element.stroke?.color);
            element.runs?.forEach((run) => add(run.color));
            element.palette?.forEach(add);
        }
    }
    return [...count].sort((a, b) => b[1] - a[1]).map(([color]) => color);
}

export function cssFill(fill: Fill | undefined): string {
    if (!fill) return CHECKERS;
    if (typeof fill === 'string') return `linear-gradient(${fill}, ${fill}), ${CHECKERS}`;
    if ('image' in fill) return '#9ca3af';
    const stops = fill.stops.map((stop) => `${stop.color} ${stop.at * 100}%`).join(', ');
    return fill.gradient === 'radial'
        ? `radial-gradient(${stops}), ${CHECKERS}`
        : `linear-gradient(${(fill.angle ?? 0) + 90}deg, ${stops}), ${CHECKERS}`;
}

function normal(raw: string): string | null {
    const text = raw.trim().replace(/^#?/, '#').toLowerCase();
    if (/^#[\da-f]{3}$/.test(text)) return text.replace(/[\da-f]/g, '$&$&');
    return /^#([\da-f]{6}|[\da-f]{8})$/.test(text) ? text : null;
}

function Swatch({ color, active, onPick }: { color: string; active: boolean; onPick: (color: string) => void }) {
    return (
        <button
            type="button"
            aria-label={color}
            title={color}
            className={cn(
                'h-7 w-7 rounded-md border border-black/15 dark:border-white/20',
                active && 'ring-2 ring-[var(--accent-primary)] ring-offset-1 ring-offset-[var(--bg-elevated)]',
            )}
            style={{ background: cssFill(color) }}
            onClick={() => onPick(color)}
        />
    );
}

declare global {
    interface Window {
        EyeDropper?: new () => { open: () => Promise<{ sRGBHex: string }> };
    }
}

/** Colors of the design, the brand and a fixed set, a free color and its transparency. */
export function ColorPanel({ value, onChange }: { value?: string; onChange: (color: string) => void }) {
    const { t } = useTranslation();
    const { store, brand } = useDesignEditor();
    const used = useMemo(() => colorsOf(store.document).slice(0, 14), [store.document]);
    const solid = value?.slice(0, 7) ?? '#000000';
    const alpha = value?.length === 9 ? Number.parseInt(value.slice(7), 16) / 255 : 1;
    const withAlpha = (color: string, next: number) =>
        next >= 0.995
            ? color
            : `${color}${Math.round(next * 255)
                  .toString(16)
                  .padStart(2, '0')}`;

    const group = (label: string, colors: string[]) =>
        colors.length > 0 && (
            <div>
                <p className="mb-1.5 text-xs font-medium text-[var(--text-secondary)]">{label}</p>
                <div className="flex flex-wrap gap-1.5">
                    {colors.map((color) => (
                        <Swatch key={color} color={color} active={color === value} onPick={onChange} />
                    ))}
                </div>
            </div>
        );

    return (
        <div className="space-y-3">
            <div className="flex items-center gap-1.5">
                <input
                    type="color"
                    value={solid}
                    aria-label={t('design.color.pick')}
                    className="h-8 w-9 shrink-0 cursor-pointer rounded border border-[var(--border-default)] bg-transparent p-0.5"
                    onChange={(event) => onChange(withAlpha(event.target.value, alpha))}
                />
                <Input
                    key={value}
                    defaultValue={value ?? ''}
                    placeholder="#000000"
                    aria-label={t('design.color.code')}
                    className="h-8 font-mono text-xs"
                    onKeyDown={(event) => event.key === 'Enter' && event.currentTarget.blur()}
                    onBlur={(event) => {
                        const color = normal(event.target.value);
                        if (color && color !== value) onChange(color);
                        else event.target.value = value ?? '';
                    }}
                />
                {window.EyeDropper && (
                    <Button
                        variant="outline"
                        size="icon"
                        className="shrink-0"
                        aria-label={t('design.color.fromScreen')}
                        title={t('design.color.fromScreen')}
                        onClick={() => {
                            void new window.EyeDropper!()
                                .open()
                                .then((picked) => onChange(picked.sRGBHex))
                                .catch(() => {});
                        }}
                    >
                        <Pipette className="h-3.5 w-3.5" />
                    </Button>
                )}
            </div>
            <Slider
                label={t('design.color.opacity')}
                value={Math.round(alpha * 100)}
                min={0}
                max={100}
                unit="%"
                onChange={(next) => onChange(withAlpha(solid, next / 100))}
            />
            {group(
                t('design.color.brand'),
                brand.kit.colors.map((item) => item.color),
            )}
            {group(t('design.color.used'), used)}
            {group(t('design.color.standard'), DEFAULT_COLORS)}
        </div>
    );
}

/** A color or a gradient; `clearable` offers no fill at all. */
export function FillPanel({
    value,
    clearable,
    onChange,
}: {
    value?: Fill;
    clearable?: boolean;
    onChange: (fill: Fill | null) => void;
}) {
    const { t } = useTranslation();
    const [stop, setStop] = useState(0);
    const gradient = value && typeof value !== 'string' && 'stops' in value ? value : null;
    const color = typeof value === 'string' ? value : undefined;
    const setGradient = (set: Partial<GradientFill>) => gradient && onChange({ ...gradient, ...set });
    const picked = gradient?.stops[Math.min(stop, gradient.stops.length - 1)];

    return (
        <div className="space-y-3">
            <div className="flex gap-1 rounded-md bg-[var(--bg-subtle)] p-0.5 text-xs">
                {clearable && (
                    <Segment active={!value} onClick={() => onChange(null)}>
                        {t('design.color.none')}
                    </Segment>
                )}
                <Segment active={!!color} onClick={() => !color && onChange(gradient?.stops[0].color ?? '#2563eb')}>
                    {t('design.color.solid')}
                </Segment>
                <Segment
                    active={!!gradient}
                    onClick={() =>
                        !gradient &&
                        onChange({
                            gradient: 'linear',
                            angle: 90,
                            stops: [
                                { color: color ?? '#2563eb', at: 0 },
                                { color: '#0ea5e9', at: 1 },
                            ],
                        })
                    }
                >
                    {t('design.color.gradient')}
                </Segment>
            </div>
            {gradient && (
                <>
                    <div
                        className="h-6 rounded-md border border-[var(--border-default)]"
                        style={{ background: cssFill(gradient) }}
                    />
                    <div className="flex items-center gap-1.5">
                        {gradient.stops.map((item, index) => (
                            <button
                                // eslint-disable-next-line react/no-array-index-key -- stops have no other name
                                key={index}
                                type="button"
                                aria-label={t('design.color.stop', { number: index + 1 })}
                                className={cn(
                                    'h-7 w-7 rounded-full border border-black/15',
                                    index === stop && 'ring-2 ring-[var(--accent-primary)]',
                                )}
                                style={{ background: cssFill(item.color) }}
                                onClick={() => setStop(index)}
                            />
                        ))}
                        {gradient.stops.length < 6 && (
                            <Button
                                variant="ghost"
                                size="icon"
                                className="h-7 w-7"
                                aria-label={t('design.color.addStop')}
                                onClick={() => {
                                    const stops = [...gradient.stops, { color: '#ffffff', at: 1 }];
                                    setGradient({
                                        stops: stops.map((item, index) => ({
                                            ...item,
                                            at: index / (stops.length - 1),
                                        })),
                                    });
                                    setStop(stops.length - 1);
                                }}
                            >
                                <Plus className="h-3.5 w-3.5" />
                            </Button>
                        )}
                        {gradient.stops.length > 2 && (
                            <Button
                                variant="ghost"
                                size="icon"
                                className="h-7 w-7"
                                aria-label={t('design.color.removeStop')}
                                onClick={() => {
                                    setGradient({ stops: gradient.stops.filter((_, index) => index !== stop) });
                                    setStop(0);
                                }}
                            >
                                <X className="h-3.5 w-3.5" />
                            </Button>
                        )}
                    </div>
                    <div className="flex gap-1 text-xs">
                        <Segment
                            active={gradient.gradient === 'linear'}
                            onClick={() => setGradient({ gradient: 'linear' })}
                        >
                            {t('design.color.linear')}
                        </Segment>
                        <Segment
                            active={gradient.gradient === 'radial'}
                            onClick={() => setGradient({ gradient: 'radial' })}
                        >
                            {t('design.color.radial')}
                        </Segment>
                    </div>
                    {gradient.gradient === 'linear' && (
                        <Slider
                            label={t('design.color.angle')}
                            value={gradient.angle ?? 0}
                            min={0}
                            max={360}
                            unit="°"
                            onChange={(angle) => setGradient({ angle })}
                        />
                    )}
                </>
            )}
            {(color || gradient) && (
                <ColorPanel
                    value={gradient ? picked?.color : color}
                    onChange={(next) =>
                        gradient
                            ? setGradient({
                                  stops: gradient.stops.map((item, index) =>
                                      index === stop ? { ...item, color: next } : item,
                                  ),
                              })
                            : onChange(next)
                    }
                />
            )}
        </div>
    );
}

export function Segment({
    active,
    onClick,
    children,
}: {
    active: boolean;
    onClick: () => void;
    children: React.ReactNode;
}) {
    return (
        <button
            type="button"
            aria-pressed={active}
            className={cn(
                'flex-1 rounded px-2 py-1 text-[var(--text-secondary)]',
                active && 'bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)] shadow-2xs',
            )}
            onClick={onClick}
        >
            {children}
        </button>
    );
}

/** A labelled range that only reports the value it is left at. */
export function Slider({
    label,
    value,
    min,
    max,
    step = 1,
    unit = '',
    onChange,
}: {
    label: string;
    value: number;
    min: number;
    max: number;
    step?: number;
    unit?: string;
    onChange: (value: number) => void;
}) {
    const [draft, setDraft] = useState<number | null>(null);
    const shown = draft ?? value;
    const keep = () => {
        if (draft !== null && draft !== value) onChange(draft);
        setDraft(null);
    };
    return (
        <label className="block text-xs text-[var(--text-secondary)]">
            <span className="flex justify-between">
                {label}
                <span className="tabular-nums">
                    {Math.round(shown * 100) / 100}
                    {unit}
                </span>
            </span>
            <input
                type="range"
                className="mt-1 w-full accent-[var(--accent-primary)]"
                min={min}
                max={max}
                step={step}
                value={shown}
                onChange={(event) => setDraft(Number(event.target.value))}
                onPointerUp={keep}
                onKeyUp={keep}
                onBlur={keep}
            />
        </label>
    );
}

/** A square button of the toolbar that shows a fill and opens its panel. */
export function FillButton({
    label,
    value,
    solidOnly,
    clearable,
    icon,
    onChange,
}: {
    label: string;
    value?: Fill;
    solidOnly?: boolean;
    clearable?: boolean;
    icon?: React.ReactNode;
    onChange: (fill: Fill | null) => void;
}) {
    return (
        <Popover>
            <Tooltip>
                <TooltipTrigger asChild>
                    <PopoverTrigger asChild>
                        <Button variant="ghost" size="icon" aria-label={label}>
                            {icon ? (
                                <span className="flex flex-col items-center gap-0.5">
                                    {icon}
                                    <span className="h-1 w-4 rounded-sm" style={{ background: cssFill(value) }} />
                                </span>
                            ) : (
                                <span
                                    className="h-5 w-5 rounded border border-black/20 dark:border-white/30"
                                    style={{ background: cssFill(value) }}
                                />
                            )}
                        </Button>
                    </PopoverTrigger>
                </TooltipTrigger>
                <TooltipContent>{label}</TooltipContent>
            </Tooltip>
            <PopoverContent align="start" className="max-h-[70vh] w-64 overflow-y-auto p-3">
                {solidOnly ? (
                    <ColorPanel value={typeof value === 'string' ? value : undefined} onChange={onChange} />
                ) : (
                    <FillPanel value={value} clearable={clearable} onChange={onChange} />
                )}
            </PopoverContent>
        </Popover>
    );
}
