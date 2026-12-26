import type { IStyleData } from '@univerjs/presets';
import type { Alignment, Border, Borders, BorderStyle, Font, Style } from 'exceljs';
import { argbOf, hexOf } from './colors';

// The numbers the editor uses. Its own enums would pull the whole editor into the page.
const YES = 1;
const BORDERS: BorderStyle[] = [
    'thin',
    'hair',
    'dotted',
    'dashed',
    'dashDot',
    'dashDotDot',
    'double',
    'medium',
    'mediumDashed',
    'mediumDashDot',
    'mediumDashDotDot',
    'slantDashDot',
    'thick',
];
const HORIZONTAL = { left: 1, center: 2, right: 3, justify: 4 } as const;
const VERTICAL = { top: 1, middle: 2, bottom: 3 } as const;
const WRAP = 3;
const SIDES = { t: 'top', r: 'right', b: 'bottom', l: 'left' } as const;

const flag = (on: unknown) => (on ? YES : undefined);

/** Leaves out what is not set, so that equal styles are written the same way. */
function compact<T extends object>(value: T): T {
    return Object.fromEntries(Object.entries(value).filter(([, item]) => item !== undefined && item !== null)) as T;
}

const keyOf = <T extends Record<string, number>>(map: T, value: unknown) =>
    (Object.keys(map) as (keyof T & string)[]).find((key) => map[key] === value);

export function fontToEditor(font: Partial<Font> | undefined, theme: string[]): IStyleData {
    if (!font) return {};
    const color = hexOf(font.color, theme);
    return compact<IStyleData>({
        ff: font.name,
        fs: font.size,
        bl: flag(font.bold),
        it: flag(font.italic),
        ul: font.underline && font.underline !== 'none' ? { s: YES } : undefined,
        st: font.strike ? { s: YES } : undefined,
        cl: color ? { rgb: color } : undefined,
    });
}

export function styleToEditor(style: Partial<Style>, theme: string[]): IStyleData {
    const { alignment, border, fill, font, numFmt } = style;
    const background =
        fill?.type === 'pattern' && fill.pattern !== 'none'
            ? hexOf(fill.pattern === 'solid' ? fill.fgColor : (fill.bgColor ?? fill.fgColor), theme)
            : null;
    const lines = Object.entries(SIDES).flatMap(([key, side]) => {
        const line = border?.[side];
        const kind = line?.style ? BORDERS.indexOf(line.style) + 1 : 0;
        return kind > 0 ? [[key, { s: kind, cl: { rgb: hexOf(line?.color, theme) ?? '#000000' } }]] : [];
    });
    const horizontal = alignment?.horizontal === 'centerContinuous' ? 'center' : alignment?.horizontal;
    const rotation = alignment?.textRotation;
    return compact<IStyleData>({
        ...fontToEditor(font, theme),
        bg: background ? { rgb: background } : undefined,
        bd: lines.length > 0 ? Object.fromEntries(lines) : undefined,
        n: numFmt && numFmt !== 'General' ? { pattern: numFmt } : undefined,
        ht: HORIZONTAL[horizontal as keyof typeof HORIZONTAL],
        vt: VERTICAL[alignment?.vertical as keyof typeof VERTICAL],
        tb: alignment?.wrapText ? WRAP : undefined,
        // Excel counts upwards, the editor downwards.
        tr: rotation === 'vertical' ? { a: 0, v: YES } : rotation ? { a: -rotation } : undefined,
    });
}

export function fontToExcel(style: IStyleData): Partial<Font> | undefined {
    const color = argbOf(style.cl?.rgb);
    const font = compact<Partial<Font>>({
        name: style.ff ?? undefined,
        size: style.fs,
        bold: style.bl === YES || undefined,
        italic: style.it === YES || undefined,
        underline: style.ul?.s === YES || undefined,
        strike: style.st?.s === YES || undefined,
        color: color ? { argb: color } : undefined,
    });
    return Object.keys(font).length > 0 ? font : undefined;
}

export function styleToExcel(style: IStyleData): Partial<Style> {
    const background = argbOf(style.bg?.rgb);
    const sides = Object.entries(SIDES).flatMap(([key, side]) => {
        const line = style.bd?.[key as keyof typeof SIDES];
        const kind = line ? BORDERS[line.s - 1] : undefined;
        const drawn: Partial<Border> = { style: kind, color: { argb: argbOf(line?.cl?.rgb) ?? 'FF000000' } };
        return kind ? [[side, drawn]] : [];
    });
    const alignment = compact<Partial<Alignment>>({
        horizontal: keyOf(HORIZONTAL, style.ht),
        vertical: keyOf(VERTICAL, style.vt),
        wrapText: style.tb === WRAP || undefined,
        textRotation: style.tr?.v === YES ? 'vertical' : style.tr?.a ? -style.tr.a : undefined,
    });
    return compact<Partial<Style>>({
        font: fontToExcel(style) as Font | undefined,
        fill: background ? { type: 'pattern', pattern: 'solid', fgColor: { argb: background } } : undefined,
        border: sides.length > 0 ? (Object.fromEntries(sides) as Partial<Borders>) : undefined,
        numFmt: style.n?.pattern,
        alignment: Object.keys(alignment).length > 0 ? alignment : undefined,
    });
}
