import type { Color } from 'exceljs';

/** The colors of Excel 97, which older files still name by number. */
const INDEXED =
    '000000 FFFFFF FF0000 00FF00 0000FF FFFF00 FF00FF 00FFFF 000000 FFFFFF FF0000 00FF00 0000FF FFFF00 FF00FF 00FFFF 800000 008000 000080 808000 800080 008080 C0C0C0 808080 9999FF 993366 FFFFCC CCFFFF 660066 FF8080 0066CC CCCCFF 000080 FF00FF FFFF00 00FFFF 800080 800000 008080 0000FF 00CCFF CCFFFF CCFFCC FFFF99 99CCFF FF99CC CC99FF FFCC99 3366FF 33CCCC 99CC00 FFCC00 FF9900 FF6600 666699 969696 003366 339966 003300 333300 993300 993366 333399 333333'.split(
        ' ',
    );

const OFFICE_THEME = 'FFFFFF 000000 E7E6E6 44546A 4472C4 ED7D31 A5A5A5 FFC000 5B9BD5 70AD47 0563C1 954F72'.split(' ');
/** Cells count the theme colors in this order, which differs from their order in the file. */
const THEME_ORDER = 'lt1 dk1 lt2 dk2 accent1 accent2 accent3 accent4 accent5 accent6 hlink folHlink'.split(' ');

/** The theme colors of a workbook, read from the theme file it carries. */
export function themeColors(xml = ''): string[] {
    return THEME_ORDER.map((name, index) => {
        const from = xml.indexOf(`<a:${name}>`);
        const block = from < 0 ? '' : xml.slice(from, xml.indexOf(`</a:${name}>`, from));
        const hex = block.match(/(?:lastClr|srgbClr val)="([0-9a-f]{6})"/i)?.[1];
        return hex?.toUpperCase() ?? OFFICE_THEME[index];
    });
}

/** Lightens a color for a positive tint and darkens it for a negative one, keeping its hue as Excel does. */
function tinted(hex: string, tint: number): string {
    const parts = [0, 2, 4].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255);
    const max = Math.max(...parts);
    const min = Math.min(...parts);
    const light = (max + min) / 2;
    const next = tint < 0 ? light * (1 + tint) : light + (1 - light) * tint;
    // How far the parts may lie from the middle at a given lightness.
    const room = (level: number) => 1 - Math.abs(2 * level - 1);
    const stretch = max === min ? 0 : room(next) / room(light);
    return parts
        .map((part) => next + (part - light) * stretch)
        .map((part) =>
            Math.round(Math.min(1, Math.max(0, part)) * 255)
                .toString(16)
                .padStart(2, '0'),
        )
        .join('')
        .toUpperCase();
}

export function hexOf(color: Partial<Color> | undefined, theme: string[]): string | null {
    // The library reads the last two but leaves them out of its types.
    const { argb, theme: index, tint, indexed } = (color ?? {}) as Partial<Color> & { tint?: number; indexed?: number };
    const base =
        typeof argb === 'string'
            ? argb.slice(-6)
            : typeof index === 'number'
              ? theme[index]
              : typeof indexed === 'number'
                ? INDEXED[indexed]
                : undefined;
    if (!base) return null;
    return `#${tint ? tinted(base, tint) : base.toUpperCase()}`;
}

/** Turns the ways a color can be written on a page into the form Excel keeps. */
export function argbOf(color: string | null | undefined | void): string | null {
    if (!color) return null;
    const short = color.match(/^#([0-9a-f])([0-9a-f])([0-9a-f])$/i);
    if (short) {
        const doubled = short.slice(1).map((part) => part + part);
        return `FF${doubled.join('')}`.toUpperCase();
    }
    const long = color.match(/^#([0-9a-f]{6})/i);
    if (long) return `FF${long[1]}`.toUpperCase();
    const rgb = color.match(/^rgba?\((\d+)\D+(\d+)\D+(\d+)/i);
    if (!rgb) return null;
    const parts = rgb.slice(1).map((part) => Number(part).toString(16).padStart(2, '0'));
    return `FF${parts.join('')}`.toUpperCase();
}
