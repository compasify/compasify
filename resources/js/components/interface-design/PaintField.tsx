import type { Fill, FillType, ImageScaleMode } from '@open-pencil/scene-graph';
import { DEFAULT_GRADIENT_TRANSFORM, defaultGradientStops } from '@open-pencil/scene-graph/gradient';
import type { Color } from '@open-pencil/scene-graph/primitives';
import { ImageUp, Minus, Pipette, Plus } from 'lucide-react';
import { useRef, useState } from 'react';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { CHECKERS, css, fromHex, fromHsv, paintCss, toHex, toHsv } from '@/lib/interface-design/color';
import { cn } from '@/lib/utils';
import { useInterfaceEditor } from './engine';
import { Choose, IconButton, NumberField, TextField } from './fields';
import { ImageSettings } from './ImageSettings';

/** Follows a press on `element` and tells where it is, as fractions of its size. */
function track(event: React.PointerEvent<HTMLElement>, onMove: (x: number, y: number) => void) {
    const element = event.currentTarget;
    const box = element.getBoundingClientRect();
    const at = (point: { clientX: number; clientY: number }) =>
        onMove(
            Math.min(1, Math.max(0, (point.clientX - box.left) / box.width)),
            Math.min(1, Math.max(0, (point.clientY - box.top) / box.height)),
        );
    element.setPointerCapture(event.pointerId);
    at(event);
    element.addEventListener('pointermove', at);
    const stop = () => {
        element.removeEventListener('pointermove', at);
        element.removeEventListener('pointerup', stop);
        element.removeEventListener('pointercancel', stop);
    };
    element.addEventListener('pointerup', stop);
    element.addEventListener('pointercancel', stop);
}

function Range({
    label,
    at,
    background,
    onChange,
}: {
    label: string;
    at: number;
    background: string;
    onChange: (at: number) => void;
}) {
    return (
        <div
            role="slider"
            tabIndex={0}
            aria-label={label}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(at * 100)}
            className="relative h-3 cursor-pointer touch-none rounded-full outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-primary)]"
            style={{ background }}
            onPointerDown={(event) => track(event, onChange)}
            onKeyDown={(event) => {
                const move = { ArrowLeft: -0.01, ArrowRight: 0.01 }[event.key];
                if (!move) return;
                event.preventDefault();
                onChange(Math.min(1, Math.max(0, at + move)));
            }}
        >
            <span
                className="pointer-events-none absolute top-1/2 h-3.5 w-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow"
                style={{ left: `${at * 100}%` }}
            />
        </div>
    );
}

export function ColorPicker({ color, onChange }: { color: Color; onChange: (color: Color) => void }) {
    const { t } = useTranslation();
    const read = toHsv(color);
    // Grey and black have no hue of their own; the last one chosen is kept while the picker is open.
    const [hue, setHue] = useState(read.h);
    const h = read.s > 0 && read.v > 0 ? read.h : hue;
    const pure = css(fromHsv({ h, s: 1, v: 1 }, 1));
    const pickFromScreen = async () => {
        const chosen = await new window.EyeDropper!().open().catch(() => null);
        const next = chosen && fromHex(chosen.sRGBHex, color.a);
        if (next) onChange(next);
    };
    return (
        <div className="space-y-2.5">
            <div
                role="presentation"
                className="relative h-36 cursor-crosshair touch-none rounded-md"
                style={{
                    background: `linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, transparent), ${pure}`,
                }}
                onPointerDown={(event) => track(event, (x, y) => onChange(fromHsv({ h, s: x, v: 1 - y }, color.a)))}
            >
                <span
                    className="pointer-events-none absolute h-3.5 w-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow"
                    style={{ left: `${read.s * 100}%`, top: `${(1 - read.v) * 100}%`, background: css(color) }}
                />
            </div>
            <Range
                label={t('interface.paint.hue')}
                at={h / 360}
                background="linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00)"
                onChange={(at) => {
                    setHue(Math.min(359.9, at * 360));
                    onChange(fromHsv({ ...read, h: Math.min(359.9, at * 360) }, color.a));
                }}
            />
            <Range
                label={t('interface.paint.opacity')}
                at={color.a}
                background={`linear-gradient(to right, transparent, ${css({ ...color, a: 1 })}), ${CHECKERS}`}
                onChange={(a) => onChange({ ...color, a })}
            />
            <div className="flex items-center gap-1.5">
                {'EyeDropper' in window && (
                    <IconButton
                        icon={Pipette}
                        label={t('interface.paint.fromScreen')}
                        onClick={() => void pickFromScreen()}
                    />
                )}
                <TextField
                    label={t('interface.paint.hex')}
                    value={toHex(color)}
                    className="font-mono uppercase"
                    onCommit={(text) => {
                        const next = fromHex(text, color.a);
                        if (next) onChange(next);
                    }}
                />
                <NumberField
                    className="w-20 shrink-0"
                    label={t('interface.paint.opacity')}
                    mark="A"
                    unit="%"
                    min={0}
                    max={100}
                    value={color.a * 100}
                    onPreview={(a) => onChange({ ...color, a: a / 100 })}
                />
            </div>
        </div>
    );
}

const KINDS = [
    'SOLID',
    'GRADIENT_LINEAR',
    'GRADIENT_RADIAL',
    'GRADIENT_ANGULAR',
    'GRADIENT_DIAMOND',
    'IMAGE',
] as const satisfies readonly FillType[];
const IMAGE_MODES = ['FILL', 'FIT', 'CROP', 'TILE'] as const satisfies readonly ImageScaleMode[];

function Stops({ paint, onChange }: { paint: Fill; onChange: (changes: Partial<Fill>) => void }) {
    const { t } = useTranslation();
    const [active, setActive] = useState(0);
    const stops = paint.gradientStops ?? [];
    const index = Math.min(active, stops.length - 1);
    const stop = stops[index];
    if (!stop) return null;
    const put = (changes: Partial<typeof stop>) =>
        onChange({ gradientStops: stops.map((item, at) => (at === index ? { ...item, ...changes } : item)) });
    return (
        <>
            <div className="relative mx-1.5 h-6 rounded" style={{ background: paintCss({ ...paint, opacity: 1 }) }}>
                {stops.map((item, at) => (
                    <button
                        // eslint-disable-next-line react/no-array-index-key -- stops have no other name
                        key={at}
                        type="button"
                        aria-label={t('interface.paint.stop', { number: at + 1 })}
                        className={cn(
                            'absolute top-1/2 h-5 w-3 -translate-x-1/2 -translate-y-1/2 rounded border-2 border-white shadow',
                            at === index && 'ring-2 ring-[var(--accent-primary)]',
                        )}
                        style={{ left: `${item.position * 100}%`, background: css({ ...item.color, a: 1 }) }}
                        onClick={() => setActive(at)}
                    />
                ))}
            </div>
            <div className="flex items-center gap-1.5">
                <NumberField
                    className="flex-1"
                    label={t('interface.paint.position')}
                    mark="↔"
                    unit="%"
                    min={0}
                    max={100}
                    value={stop.position * 100}
                    onPreview={(position) => put({ position: position / 100 })}
                />
                <IconButton
                    icon={Plus}
                    label={t('interface.paint.addStop')}
                    onClick={() => {
                        const next = stops[index + 1] ?? stops[index - 1] ?? stop;
                        const added = { color: { ...stop.color }, position: (stop.position + next.position) / 2 };
                        const all = [...stops, added].sort((a, b) => a.position - b.position);
                        setActive(all.indexOf(added));
                        onChange({ gradientStops: all });
                    }}
                />
                <IconButton
                    icon={Minus}
                    label={t('interface.paint.removeStop')}
                    disabled={stops.length <= 2}
                    onClick={() => onChange({ gradientStops: stops.filter((_, at) => at !== index) })}
                />
            </div>
            <ColorPicker color={stop.color} onChange={(color) => put({ color })} />
        </>
    );
}

function ImagePaint({ paint, onChange }: { paint: Fill; onChange: (changes: Partial<Fill>) => void }) {
    const { t } = useTranslation();
    const editor = useInterfaceEditor();
    const picker = useRef<HTMLInputElement>(null);
    return (
        <>
            <button
                type="button"
                className="flex h-24 w-full flex-col items-center justify-center gap-1 rounded-md border border-dashed border-[var(--border-default)] text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                onClick={() => picker.current?.click()}
            >
                <ImageUp className="h-4 w-4" />
                {t(paint.imageHash ? 'interface.paint.replaceImage' : 'interface.paint.chooseImage')}
            </button>
            <input
                ref={picker}
                type="file"
                accept="image/png,image/jpeg,image/webp,image/gif"
                className="hidden"
                onChange={(event) => {
                    const file = event.target.files?.[0];
                    event.target.value = '';
                    void file?.arrayBuffer().then((bytes) => {
                        const imageHash = editor.storeImage(new Uint8Array(bytes));
                        onChange({ imageHash, imageTransform: undefined });
                    });
                }}
            />
            <Choose
                label={t('interface.paint.imageMode')}
                value={paint.imageScaleMode ?? 'FILL'}
                options={IMAGE_MODES.map((mode) => [mode, t(`interface.paint.mode.${mode}`)] as const)}
                onChange={(imageScaleMode) => onChange({ imageScaleMode })}
            />
            <ImageSettings paint={paint} onChange={onChange} />
        </>
    );
}

/** The swatch of a paint, which opens its settings. `onDone` ends the changes as one step to undo. */
export function PaintSwatch({
    paint,
    label,
    solidOnly,
    onChange,
    onDone,
}: {
    paint: Fill;
    label: string;
    solidOnly?: boolean;
    onChange: (changes: Partial<Fill>) => void;
    onDone?: () => void;
}) {
    const { t } = useTranslation();
    const kinds: readonly FillType[] = KINDS;
    const setKind = (type: (typeof KINDS)[number]) => {
        if (!type.startsWith('GRADIENT')) onChange({ type, imageScaleMode: paint.imageScaleMode ?? 'FILL' });
        else
            onChange({
                type,
                gradientStops: paint.gradientStops?.length ? paint.gradientStops : defaultGradientStops(paint.color),
                gradientTransform: paint.gradientTransform ?? { ...DEFAULT_GRADIENT_TRANSFORM },
            });
    };
    return (
        <Popover onOpenChange={(open) => !open && onDone?.()}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    aria-label={label}
                    className="h-7 w-7 shrink-0 rounded-md border border-[var(--border-default)] outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent-primary)]"
                    style={{ background: paintCss(paint) }}
                />
            </PopoverTrigger>
            <PopoverContent
                side="left"
                align="start"
                sideOffset={12}
                className="max-h-[80vh] w-64 space-y-2.5 overflow-y-auto p-3 scrollbar-thin"
            >
                {!solidOnly && (
                    <Choose
                        label={t('interface.paint.kind')}
                        value={kinds.includes(paint.type) ? (paint.type as (typeof KINDS)[number]) : null}
                        options={KINDS.map((kind) => [kind, t(`interface.paint.kinds.${kind}`)] as const)}
                        onChange={setKind}
                    />
                )}
                {paint.type === 'SOLID' && (
                    <ColorPicker
                        color={{ ...paint.color, a: paint.opacity }}
                        onChange={({ a, ...color }) => onChange({ color: { ...color, a: 1 }, opacity: a })}
                    />
                )}
                {paint.type.startsWith('GRADIENT') && <Stops paint={paint} onChange={onChange} />}
                {paint.type === 'IMAGE' && <ImagePaint paint={paint} onChange={onChange} />}
            </PopoverContent>
        </Popover>
    );
}
