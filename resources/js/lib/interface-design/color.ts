import type { Fill } from '@open-pencil/scene-graph';
import type { Color } from '@open-pencil/scene-graph/primitives';

export interface Hsv {
    h: number;
    s: number;
    v: number;
}

const byte = (value: number) => Math.round(Math.min(1, Math.max(0, value)) * 255);

export function toHex({ r, g, b }: Color): string {
    return [r, g, b]
        .map((part) => byte(part).toString(16).padStart(2, '0'))
        .join('')
        .toUpperCase();
}

/** `F00`, `#ff0000` or `ff000080`; null for anything else. The opacity stays when the text has none. */
export function fromHex(text: string, alpha = 1): Color | null {
    let hex = text.trim().replace(/^#/, '');
    if (/^[\da-f]{3}$/i.test(hex)) hex = hex.replace(/./g, '$&$&');
    if (!/^([\da-f]{6}|[\da-f]{8})$/i.test(hex)) return null;
    const part = (at: number) => Number.parseInt(hex.slice(at, at + 2), 16) / 255;
    return { r: part(0), g: part(2), b: part(4), a: hex.length === 8 ? part(6) : alpha };
}

export function toHsv({ r, g, b }: Color): Hsv {
    const max = Math.max(r, g, b);
    const span = max - Math.min(r, g, b);
    let h = 0;
    if (span > 0) {
        if (max === r) h = ((g - b) / span + 6) % 6;
        else if (max === g) h = (b - r) / span + 2;
        else h = (r - g) / span + 4;
    }
    return { h: h * 60, s: max === 0 ? 0 : span / max, v: max };
}

export function fromHsv({ h, s, v }: Hsv, a: number): Color {
    const part = (n: number) => {
        const k = (n + h / 60) % 6;
        return v - v * s * Math.max(0, Math.min(k, 4 - k, 1));
    };
    return { r: part(5), g: part(3), b: part(1), a };
}

export function css({ r, g, b, a }: Color, opacity = 1): string {
    return `rgb(${byte(r)} ${byte(g)} ${byte(b)} / ${Math.round(a * opacity * 100)}%)`;
}

export const CHECKERS = 'repeating-conic-gradient(#d1d5db 0 25%, #ffffff 0 50%) 0 0 / 8px 8px';

export function paintCss(paint: Fill): string {
    if (paint.type.startsWith('GRADIENT') && paint.gradientStops?.length) {
        const stops = paint.gradientStops
            .map((stop) => `${css(stop.color, paint.opacity)} ${stop.position * 100}%`)
            .join(', ');
        return `linear-gradient(to right, ${stops}), ${CHECKERS}`;
    }
    if (paint.type !== 'SOLID') return CHECKERS;
    const color = css(paint.color, paint.opacity);
    return `linear-gradient(${color}, ${color}), ${CHECKERS}`;
}
