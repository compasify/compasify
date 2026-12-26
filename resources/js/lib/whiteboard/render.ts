import type { WhiteboardIssue } from '@/types/whiteboard';
import {
    arrowHead,
    type Box,
    boxOf,
    connectorLine,
    inPaintOrder,
    type WhiteboardColor,
    type WhiteboardElement,
} from './elements';
import { hostOf } from './links';
import { fontSize, shapePath, strokePath, strokeWidth } from './shapes';
import { tableOf } from './table';

/** Colors of exported pictures, which look the same whatever theme the board was drawn in. */
const PALETTE: Record<
    WhiteboardColor,
    { fill: string; border: string; line: string; pen: string; text: string; section: string }
> = {
    yellow: {
        fill: '#fef3c7',
        border: '#fcd34d',
        line: '#fbbf24',
        pen: '#f59e0b',
        text: '#451a03',
        section: '#fffbeb',
    },
    blue: { fill: '#e0f2fe', border: '#7dd3fc', line: '#38bdf8', pen: '#0ea5e9', text: '#082f49', section: '#f0f9ff' },
    green: { fill: '#d1fae5', border: '#6ee7b7', line: '#34d399', pen: '#10b981', text: '#022c22', section: '#ecfdf5' },
    pink: { fill: '#fce7f3', border: '#f9a8d4', line: '#f472b6', pen: '#ec4899', text: '#500724', section: '#fdf2f8' },
    purple: {
        fill: '#ede9fe',
        border: '#c4b5fd',
        line: '#a78bfa',
        pen: '#8b5cf6',
        text: '#2e1065',
        section: '#f5f3ff',
    },
    orange: {
        fill: '#ffedd5',
        border: '#fdba74',
        line: '#fb923c',
        pen: '#f97316',
        text: '#431407',
        section: '#fff7ed',
    },
    red: { fill: '#fee2e2', border: '#fca5a5', line: '#f87171', pen: '#ef4444', text: '#450a0a', section: '#fef2f2' },
    teal: { fill: '#ccfbf1', border: '#5eead4', line: '#2dd4bf', pen: '#14b8a6', text: '#042f2e', section: '#f0fdfa' },
    gray: { fill: '#ffffff', border: '#b7b9be', line: '#7d818a', pen: '#292a2e', text: '#292a2e', section: '#f8f8f8' },
};
const INK = '#292a2e';
const MUTED = '#6b6e76';
const FONT = "'Segoe UI', system-ui, -apple-system, Roboto, 'Helvetica Neue', Arial, sans-serif";

export interface TextStyle {
    size: number;
    bold?: boolean;
}
export type Measure = (text: string, style: TextStyle) => number;

export function canvasMeasure(): Measure {
    const context = document.createElement('canvas').getContext('2d');
    return (text, { size, bold }) => {
        if (!context) return text.length * size * 0.55;
        context.font = `${bold ? 600 : 400} ${size}px ${FONT}`;
        return context.measureText(text).width;
    };
}

/** Breaks text into lines the way the board does: at spaces, and inside a word only when it is too long. */
export function wrapText(text: string, width: number, style: TextStyle, measure: Measure): string[] {
    return text.split('\n').flatMap((paragraph) => {
        const lines: string[] = [];
        let line = '';
        for (const word of paragraph.split(/(?<=\s)/)) {
            if (measure((line + word).trimEnd(), style) <= width) {
                line += word;
                continue;
            }
            if (line) lines.push(line.trimEnd());
            line = '';
            for (const char of word) {
                if (line && measure(line + char, style) > width) {
                    lines.push(line);
                    line = '';
                }
                line += char;
            }
        }
        lines.push(line.trimEnd());
        return lines;
    });
}

/** XML allows no control characters but tab and line breaks. */
const CONTROL_CHARACTERS = /(?![\t\n\r])[\p{Cc}\ufffe\uffff]/gu;
export const escapeXml = (text: string) =>
    text
        .replace(CONTROL_CHARACTERS, '')
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;');

export interface Picture {
    svg: string;
    width: number;
    height: number;
}

/** Draws the elements as an SVG picture that needs nothing from outside: images come in as data addresses. */
export function boardPicture(
    elements: WhiteboardElement[],
    {
        issues,
        images,
        measure,
        background = true,
        area,
        padding = 32,
    }: {
        issues: Map<number, WhiteboardIssue>;
        images: Map<string, string>;
        measure: Measure;
        background?: boolean;
        /** What to show; everything when left out. */
        area?: Box;
        padding?: number;
    },
): Picture {
    const byId = new Map(elements.map((el) => [el.id, el]));
    const box = area ?? boxOf(elements) ?? { x: 0, y: 0, w: 1, h: 1 };
    const width = Math.ceil(box.w + padding * 2);
    const height = Math.ceil(box.h + padding * 2);
    const painted = inPaintOrder(elements);

    const write = (
        text: string,
        at: Box,
        style: TextStyle & { color: string; align?: 'left' | 'center' | 'right'; middle?: boolean; lines?: number },
    ) => {
        const lineHeight = Math.round(style.size * 1.4);
        const room = style.lines ?? Math.max(1, Math.floor((at.h + 2) / lineHeight));
        const lines = wrapText(text, at.w, style, measure).slice(0, room);
        const align = style.align ?? 'left';
        const x = at.x + (align === 'center' ? at.w / 2 : align === 'right' ? at.w : 0);
        const top = style.middle ? at.y + Math.max(0, (at.h - lines.length * lineHeight) / 2) : at.y;
        const anchor = { left: 'start', center: 'middle', right: 'end' }[align];
        const spans = lines
            .map((line, i) => `<tspan x="${x}" y="${top + i * lineHeight + style.size}">${escapeXml(line)}</tspan>`)
            .join('');
        return `<text font-size="${style.size}" font-weight="${style.bold ? 600 : 400}" fill="${style.color}" text-anchor="${anchor}">${spans}</text>`;
    };
    const frame = (el: Box, radius: number, fill: string, stroke: string, line = 1) =>
        `<rect x="${el.x}" y="${el.y}" width="${el.w}" height="${el.h}" rx="${radius}" fill="${fill}" stroke="${stroke}" stroke-width="${line}"/>`;
    const statusColor = (issue: WhiteboardIssue) =>
        ({ done: PALETTE.green.text, in_progress: PALETTE.blue.text })[issue.status.category as string] ?? MUTED;

    const draw = (el: WhiteboardElement): string => {
        if (el.hidden) return frame(el, 6, '#dddee1', PALETTE.gray.border);
        const color = PALETTE[el.color ?? (el.type === 'sticky' ? 'yellow' : 'gray')] ?? PALETTE.gray;
        const text = { size: fontSize(el), bold: el.bold, align: el.align };
        const issue = issues.get(el.linked_issue_id ?? 0);
        const dash = el.dash ? ` stroke-dasharray="${strokeWidth(el) * 4} ${strokeWidth(el) * 3}"` : '';
        switch (el.type) {
            case 'section':
                return (
                    frame(el, 12, color.section, color.border, 2) +
                    write(
                        el.text ?? '',
                        { x: el.x + 18, y: el.y + 14, w: el.w - 36, h: el.h - 28 },
                        { ...text, bold: true, color: INK },
                    )
                );
            case 'connector': {
                const line = connectorLine(el, byId);
                if (!line) return '';
                const stroke = el.color ? color.pen : MUTED;
                const heads = el.arrows ?? 'end';
                const width = strokeWidth(el);
                const label = el.text?.trim()
                    ? (() => {
                          const w = Math.min(160, measure(el.text, { size: 12 }) + 12);
                          const lines = wrapText(el.text, w - 10, { size: 12 }, measure).length;
                          const at = {
                              x: line.middle.x - w / 2,
                              y: line.middle.y - (lines * 17 + 4) / 2,
                              w,
                              h: lines * 17 + 4,
                          };
                          return (
                              frame(at, 4, '#ffffff', 'none', 0) +
                              write(
                                  el.text,
                                  { x: at.x + 5, y: at.y + 2, w: w - 10, h: at.h },
                                  { size: 12, color: INK, align: 'center', lines },
                              )
                          );
                      })()
                    : '';
                return (
                    `<path d="${line.d}" fill="none" stroke="${stroke}" stroke-width="${width}"${dash}/>` +
                    (heads !== 'none'
                        ? `<path d="${arrowHead(line.end, line.endAngle, width)}" fill="${stroke}"/>`
                        : '') +
                    (heads === 'both'
                        ? `<path d="${arrowHead(line.start, line.startAngle, width)}" fill="${stroke}"/>`
                        : '') +
                    label
                );
            }
            case 'draw':
                return `<path transform="translate(${el.x} ${el.y})" d="${strokePath(el.points ?? [])}" fill="none" stroke="${color.pen}" stroke-width="${strokeWidth(el)}" stroke-linecap="round" stroke-linejoin="round"${el.marker ? ' opacity="0.4"' : ''}/>`;
            case 'image': {
                const data = images.get(el.src ?? '');
                return data
                    ? `<image x="${el.x}" y="${el.y}" width="${el.w}" height="${el.h}" preserveAspectRatio="none" href="${escapeXml(data)}"/>`
                    : frame(el, 6, '#f0f1f2', PALETTE.gray.border);
            }
            case 'text':
                return write(
                    el.text ?? '',
                    { x: el.x + 4, y: el.y + 4, w: el.w - 8, h: el.h },
                    { ...text, color: el.color ? color.pen : INK, lines: Number.POSITIVE_INFINITY },
                );
            case 'shape': {
                const inset = el.shape && el.shape !== 'rect' ? { x: el.w * 0.18, y: el.w * 0.06 } : { x: 12, y: 8 };
                return (
                    `<path transform="translate(${el.x} ${el.y})" d="${shapePath(el.shape ?? 'rect', el.w, el.h)}" fill="${el.hollow ? 'none' : color.fill}" stroke="${color.line}" stroke-width="2"${dash}/>` +
                    write(
                        el.text ?? '',
                        { x: el.x + inset.x, y: el.y + inset.y, w: el.w - inset.x * 2, h: el.h - inset.y * 2 },
                        { ...text, align: el.align ?? 'center', middle: true, color: INK },
                    )
                );
            }
            case 'note': {
                const [first = '', ...rest] = (el.text ?? '').split('\n');
                const inner = { x: el.x + 16, w: el.w - 32 };
                const titleLines = wrapText(first, inner.w, { size: 16, bold: true }, measure).length;
                const top = el.y + 14 + titleLines * 22 + 6;
                return (
                    frame(el, 8, '#ffffff', el.color ? color.border : PALETTE.gray.border) +
                    write(
                        first,
                        { ...inner, y: el.y + 14, h: titleLines * 22 },
                        { size: 16, bold: true, color: INK, align: el.align, lines: titleLines },
                    ) +
                    write(
                        rest.join('\n'),
                        { ...inner, y: top, h: Math.max(0, el.y + el.h - top - 12) },
                        { ...text, color: INK },
                    )
                );
            }
            case 'table': {
                const { cells, columns, rows } = tableOf(el);
                let y = el.y;
                return cells
                    .map((row, r) => {
                        let x = el.x;
                        const drawn = row.map((cell, c) => {
                            const box = { x, y, w: columns[c], h: rows[r] };
                            x += columns[c];
                            const head = el.head && r === 0;
                            return (
                                frame(
                                    box,
                                    0,
                                    head ? (el.color ? color.fill : '#f0f1f2') : '#ffffff',
                                    PALETTE.gray.border,
                                ) +
                                write(
                                    cell,
                                    { x: box.x + 9, y: box.y + 8, w: box.w - 18, h: box.h - 14 },
                                    { ...text, bold: head || el.bold, color: INK },
                                )
                            );
                        });
                        y += rows[r];
                        return drawn.join('');
                    })
                    .join('');
            }
            case 'stamp': {
                const size = Math.round(Math.min(el.w, el.h) * 0.72);
                return `<text x="${el.x + el.w / 2}" y="${el.y + el.h / 2 + size * 0.36}" font-size="${size}" text-anchor="middle">${escapeXml(el.text ?? '')}</text>`;
            }
            case 'link':
                return (
                    frame(el, 8, '#ffffff', PALETTE.gray.border) +
                    write(
                        el.text ?? '',
                        { x: el.x + 12, y: el.y + 10, w: el.w - 24, h: el.h - 38 },
                        { size: 14, bold: true, color: '#1558bc' },
                    ) +
                    write(
                        hostOf(el.href),
                        { x: el.x + 12, y: el.y + el.h - 26, w: el.w - 24, h: 17 },
                        { size: 12, color: MUTED, lines: 1 },
                    )
                );
            case 'issue':
                return (
                    frame(el, 8, '#ffffff', PALETTE.gray.border) +
                    write(
                        issue?.key ?? el.issue_key ?? '',
                        { x: el.x + 10, y: el.y + 9, w: el.w / 2, h: 16 },
                        { size: 11, bold: true, color: '#1558bc', lines: 1 },
                    ) +
                    (issue
                        ? write(
                              issue.status.name,
                              { x: el.x + el.w / 2, y: el.y + 9, w: el.w / 2 - 10, h: 16 },
                              { size: 11, bold: true, color: statusColor(issue), align: 'right', lines: 1 },
                          ) +
                          write(
                              issue.summary,
                              { x: el.x + 10, y: el.y + 31, w: el.w - 20, h: 36 },
                              { size: 13, color: INK, lines: 2 },
                          )
                        : '')
                );
            default: {
                const foot = el.issue_key ? 28 : 0;
                return (
                    frame(el, 6, color.fill, color.border) +
                    write(
                        el.text ?? '',
                        { x: el.x + 13, y: el.y + 11, w: el.w - 26, h: el.h - 22 - foot },
                        { ...text, color: color.text },
                    ) +
                    (foot
                        ? write(
                              issue ? `${el.issue_key} · ${issue.status.name}` : (el.issue_key ?? ''),
                              { x: el.x + 13, y: el.y + el.h - 21, w: el.w - 26, h: 16 },
                              { size: 11, bold: true, color: color.text, lines: 1 },
                          )
                        : '')
                );
            }
        }
    };

    const layers = [
        ...painted.filter((el) => el.type === 'section'),
        ...painted.filter((el) => el.type === 'connector'),
        ...painted.filter((el) => el.type !== 'section' && el.type !== 'connector'),
    ];
    const viewBox = `${box.x - padding} ${box.y - padding} ${width} ${height}`;
    const svg =
        `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="${viewBox}" font-family="${FONT}">` +
        (background
            ? `<rect x="${box.x - padding}" y="${box.y - padding}" width="${width}" height="${height}" fill="#ffffff"/>`
            : '') +
        `${layers.map(draw).join('')}</svg>`;
    return { svg, width, height };
}
