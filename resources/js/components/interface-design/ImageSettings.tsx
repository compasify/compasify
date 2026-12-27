import type { Fill, ImageFilters } from '@open-pencil/scene-graph';
import { RotateCw } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from '@/i18n';
import { cropOf, type CropView, transformOf } from '@/lib/interface-design/crop';
import { useInterfaceEditor } from './engine';
import { IconButton, NumberField } from './fields';

const ADJUSTMENTS = [
    'exposure',
    'contrast',
    'saturation',
    'temperature',
    'tint',
    'highlights',
    'shadows',
] as const satisfies readonly (keyof ImageFilters)[];

function Slider({
    label,
    value,
    min,
    max,
    onChange,
}: {
    label: string;
    value: number;
    min: number;
    max: number;
    onChange: (value: number) => void;
}) {
    return (
        <label className="grid grid-cols-[5.5rem_1fr_2rem] items-center gap-2 text-xs text-[var(--text-secondary)]">
            <span className="truncate">{label}</span>
            <input
                type="range"
                className="min-w-0 accent-[var(--accent-primary)]"
                min={min}
                max={max}
                value={Math.round(value)}
                onChange={(event) => onChange(Number(event.target.value))}
                onDoubleClick={() => onChange(Math.max(min, 0))}
            />
            <span className="text-right tabular-nums">{Math.round(value)}</span>
        </label>
    );
}

/** The size of a stored image, once the browser has read it. */
function useImageSize(hash: string | undefined) {
    const editor = useInterfaceEditor();
    const [size, setSize] = useState<{ width: number; height: number } | null>(null);
    useEffect(() => {
        setSize(null);
        const bytes = hash ? editor.getImage(hash) : undefined;
        if (!bytes) return;
        let active = true;
        createImageBitmap(new Blob([bytes.slice()]))
            .then((bitmap) => {
                if (active) setSize({ width: bitmap.width, height: bitmap.height });
                bitmap.close();
            })
            .catch(() => undefined);
        return () => {
            active = false;
        };
    }, [editor, hash]);
    return size;
}

/** How an image paint sits in its layer, and its light and colors. */
export function ImageSettings({ paint, onChange }: { paint: Fill; onChange: (changes: Partial<Fill>) => void }) {
    const { t } = useTranslation();
    const editor = useInterfaceEditor();
    const image = useImageSize(paint.imageHash);
    const layer = editor.graph.getNode([...editor.state.selectedIds][0] ?? '');
    const mode = paint.imageScaleMode ?? 'FILL';
    const isCrop = mode === 'CROP' && image && layer;
    const crop = isCrop ? cropOf(paint.imageTransform, layer, image) : null;
    const setCrop = (changes: Partial<CropView>) =>
        crop && isCrop && onChange({ imageTransform: transformOf({ ...crop, ...changes }, layer, image) });
    return (
        <>
            {mode !== 'CROP' && (
                <div className="flex items-center gap-1.5">
                    {mode === 'TILE' && (
                        <NumberField
                            className="flex-1"
                            label={t('interface.image.scale')}
                            mark="↔"
                            unit="%"
                            min={1}
                            max={1000}
                            value={(paint.scale ?? 1) * 100}
                            onPreview={(value) => onChange({ scale: value / 100 })}
                        />
                    )}
                    <IconButton
                        icon={RotateCw}
                        label={t('interface.image.rotate')}
                        onClick={() => onChange({ imageRotation: ((paint.imageRotation ?? 0) + 90) % 360 })}
                    />
                </div>
            )}
            {crop && (
                <div className="space-y-1.5">
                    <Slider
                        label={t('interface.image.zoom')}
                        min={100}
                        max={800}
                        value={crop.zoom * 100}
                        onChange={(value) => setCrop({ zoom: value / 100 })}
                    />
                    <Slider
                        label={t('interface.image.across')}
                        min={0}
                        max={100}
                        value={crop.x * 100}
                        onChange={(value) => setCrop({ x: value / 100 })}
                    />
                    <Slider
                        label={t('interface.image.down')}
                        min={0}
                        max={100}
                        value={crop.y * 100}
                        onChange={(value) => setCrop({ y: value / 100 })}
                    />
                </div>
            )}
            {paint.imageHash && (
                <div className="space-y-1.5 border-t border-[var(--border-default)] pt-2">
                    {ADJUSTMENTS.map((key) => (
                        <Slider
                            key={key}
                            label={t(`interface.image.${key}`)}
                            min={-100}
                            max={100}
                            value={(paint.filters?.[key] ?? 0) * 100}
                            onChange={(value) => onChange({ filters: { ...paint.filters, [key]: value / 100 } })}
                        />
                    ))}
                </div>
            )}
        </>
    );
}
