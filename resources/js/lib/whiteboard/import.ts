import {
    ARROWS,
    copyElements,
    DEFAULT_SIZE,
    ELEMENT_TYPES,
    newId,
    type Point,
    readElements,
    ROUTES,
    SHAPES,
    TEXT_ALIGNS,
    TEXT_SIZES,
    textLimit,
    type TextSize,
    WHITEBOARD_COLORS,
    type WhiteboardColor,
    type WhiteboardElement,
} from './elements';
import { BOARD_FILE } from './export';
import { webAddress } from './links';
import { MAX_COLUMNS, MAX_ROWS } from './table';

export interface Imported {
    elements: WhiteboardElement[];
    /** Pictures that came inside the file, by the `src` the elements refer to. */
    files: Record<string, string>;
}

type Raw = Record<string, unknown>;

/** Reads a file by what it holds rather than by its name; null when it is nothing a board can use. */
export function readBoardFile(name: string, text: string, origin: string): Imported | null {
    if (/\.(csv|tsv|txt)$/i.test(name)) return { elements: notesOf(parseTable(text)), files: {} };
    let data: Raw;
    try {
        data = JSON.parse(text) as Raw;
    } catch {
        return null;
    }
    if (!data || typeof data !== 'object' || !Array.isArray(data.elements)) return null;
    if (data.type === 'excalidraw') return readExcalidraw(data);
    if (data.type !== BOARD_FILE) return null;
    return {
        // The ids of issues only mean something on the site the board came from.
        elements: copyElements(cleanElements(data.elements, data.origin === origin), { x: 0, y: 0 }),
        files: (data.files as Record<string, string>) ?? {},
    };
}

const words = (value: unknown) => (typeof value === 'string' ? value : '');

const isPoint = (value: unknown): value is Point =>
    !!value && typeof value === 'object' && Number.isFinite((value as Point).x) && Number.isFinite((value as Point).y);

/** Keeps only what the board knows, so that a damaged or crafted file cannot break it. */
export function cleanElements(raw: unknown[], keepIssues: boolean): WhiteboardElement[] {
    const one = <T>(value: unknown, known: readonly T[]) => (known.includes(value as T) ? (value as T) : undefined);
    const text = (value: unknown, length: number) => (typeof value === 'string' ? value.slice(0, length) : undefined);
    const flag = (value: unknown) => (value === true ? true : undefined);
    return readElements(
        raw.filter((el) => !!el && typeof el === 'object' && one((el as Raw).type, ELEMENT_TYPES)),
    ).flatMap((el) => {
        const issue = keepIssues && Number.isInteger(el.linked_issue_id) && typeof el.issue_key === 'string';
        if (el.type === 'issue' && !issue) return [];
        const href = webAddress(el.href);
        if (el.type === 'link' && !href) return [];
        const sizes = (value: unknown, most: number) =>
            Array.isArray(value)
                ? value.slice(0, most).map((size) => Math.min(4000, Math.max(20, Number(size) || 40)))
                : undefined;
        const clean: WhiteboardElement = {
            id: el.id.slice(0, 80),
            type: el.type,
            x: el.x,
            y: el.y,
            w: Math.max(0, Number(el.w) || 0),
            h: Math.max(0, Number(el.h) || 0),
            z: Number(el.z) || 0,
            text: text(el.text, textLimit(el.type)),
            color: one(el.color, WHITEBOARD_COLORS),
            shape: one(el.shape, SHAPES),
            points: Array.isArray(el.points)
                ? el.points.filter((p) => Array.isArray(p) && p.length === 2 && p.every(Number.isFinite))
                : undefined,
            from: text(el.from, 80),
            to: text(el.to, 80),
            start: isPoint(el.start) ? { x: el.start.x, y: el.start.y } : undefined,
            end: isPoint(el.end) ? { x: el.end.x, y: el.end.y } : undefined,
            route: one(el.route, ROUTES),
            arrows: one(el.arrows, ARROWS),
            dash: flag(el.dash),
            stroke: Number(el.stroke) > 0 ? Math.min(20, Number(el.stroke)) : undefined,
            marker: flag(el.marker),
            hollow: flag(el.hollow),
            size: one(el.size, TEXT_SIZES),
            bold: flag(el.bold),
            align: one(el.align, TEXT_ALIGNS),
            src: text(el.src, 200),
            group: text(el.group, 80),
            ...(el.type === 'table' && {
                cells: (Array.isArray(el.cells) ? el.cells : [])
                    .filter(Array.isArray)
                    .slice(0, MAX_ROWS)
                    .map((row: unknown[]) => row.slice(0, MAX_COLUMNS).map((cell) => words(cell).slice(0, 2000))),
                columns: sizes(el.columns, MAX_COLUMNS),
                rows: sizes(el.rows, MAX_ROWS),
                head: flag(el.head),
            }),
            ...(href && { href }),
            on: text(el.on, 80),
            signed: flag(el.signed),
            locked: flag(el.locked),
            ...(issue && { linked_issue_id: el.linked_issue_id, issue_key: text(el.issue_key, 40) }),
        };
        return [clean];
    });
}

/** Splits comma, semicolon or tab separated text, with quoted cells, into rows. Empty rows go unless `keepEmpty`. */
export function parseTable(source: string, keepEmpty = false): string[][] {
    const text = source.replace(/^\uFEFF/, '');
    const firstLine = text.slice(0, text.search(/\r?\n|$/));
    const count = (mark: string) => firstLine.split(mark).length;
    const separator = ['\t', ';', ','].reduce((best, mark) => (count(mark) > count(best) ? mark : best), ',');
    const rows: string[][] = [[]];
    let cell = '';
    let quoted = false;
    const endCell = () => {
        rows[rows.length - 1].push(cell.trim());
        cell = '';
    };
    for (let i = 0; i < text.length; i++) {
        const char = text[i];
        if (quoted) {
            if (char === '"' && text[i + 1] === '"') {
                cell += '"';
                i++;
            } else if (char === '"') quoted = false;
            else cell += char;
        } else if (char === '"' && cell.trim() === '') {
            quoted = true;
            cell = '';
        } else if (char === separator) endCell();
        else if (char === '\n') {
            endCell();
            rows.push([]);
        } else if (char !== '\r') cell += char;
    }
    endCell();
    return keepEmpty ? rows : rows.filter((row) => row.some(Boolean));
}

/** A note for every row, laid out as a grid. A table with a "text" column gives only that column. */
export function notesOf(rows: string[][]): WhiteboardElement[] {
    const head = rows[0]?.map((cell) => cell.toLowerCase()) ?? [];
    const textAt = head.indexOf('text');
    const colorAt = textAt >= 0 ? head.indexOf('color') : -1;
    const texts = (textAt >= 0 ? rows.slice(1) : rows)
        .map((row) => ({
            text: (textAt >= 0 ? (row[textAt] ?? '') : row.filter(Boolean).join('\n')).slice(0, 2000),
            color: WHITEBOARD_COLORS.find((color) => color === row[colorAt]) ?? 'yellow',
        }))
        .filter((note) => note.text);
    const columns = Math.max(1, Math.min(8, Math.ceil(Math.sqrt(texts.length))));
    const heights = texts.map(({ text }) => {
        const lines = text.split('\n').reduce((sum, line) => sum + Math.ceil(Math.max(line.length, 1) / 20), 0);
        return Math.max(DEFAULT_SIZE.sticky.h, 24 + lines * 20);
    });
    const tops = [0];
    for (let i = 0; i < texts.length; i += columns)
        tops.push(tops[tops.length - 1] + Math.max(...heights.slice(i, i + columns)) + 20);
    return texts.map(({ text, color }, i) => ({
        id: newId('sticky'),
        type: 'sticky',
        w: DEFAULT_SIZE.sticky.w,
        h: heights[i],
        x: (i % columns) * (DEFAULT_SIZE.sticky.w + 20),
        y: tops[Math.floor(i / columns)],
        text,
        color,
    }));
}

/** The board color closest to a color given as #rrggbb. */
export function nearestColor(value: unknown): WhiteboardColor {
    const match = typeof value === 'string' && value.match(/^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})/i);
    if (!match) return 'gray';
    const [r, g, b] = match.slice(1).map((part) => Number.parseInt(part, 16));
    const max = Math.max(r, g, b);
    const range = max - Math.min(r, g, b);
    if (range < 18) return 'gray';
    const turn = max === r ? ((g - b) / range + 6) % 6 : max === g ? (b - r) / range + 2 : (r - g) / range + 4;
    const hue = turn * 60;
    if (hue < 15 || hue >= 310) return 'pink';
    if (hue < 70) return 'yellow';
    if (hue < 170) return 'green';
    return hue < 245 ? 'blue' : 'purple';
}

function readExcalidraw(data: Raw): Imported {
    const raw = (data.elements as Raw[]).filter((el) => el && typeof el.id === 'string' && el.isDeleted !== true);
    const number = (value: unknown) => (Number.isFinite(value) ? (value as number) : 0);
    const size = (value: unknown): TextSize => {
        const px = number(value) || 16;
        return px < 14 ? 's' : px < 19 ? 'm' : px < 28 ? 'l' : 'xl';
    };
    const labels = new Map(raw.filter((el) => el.type === 'text' && el.containerId).map((el) => [el.containerId, el]));
    const placed = new Set(
        raw
            .filter((el) => ['rectangle', 'ellipse', 'diamond', 'text', 'image'].includes(el.type as string))
            .map((el) => el.id),
    );
    const align = (value: unknown) => TEXT_ALIGNS.find((known) => known === value);
    const elements = raw.flatMap((el, z): WhiteboardElement[] => {
        const box = {
            x: Math.round(number(el.x)),
            y: Math.round(number(el.y)),
            w: Math.round(number(el.width)),
            h: Math.round(number(el.height)),
        };
        const filled = typeof el.backgroundColor === 'string' && el.backgroundColor !== 'transparent';
        const label = labels.get(el.id);
        const common = {
            ...box,
            id: el.id as string,
            z,
            color: nearestColor(filled ? el.backgroundColor : el.strokeColor),
            locked: el.locked === true || undefined,
            group: Array.isArray(el.groupIds) ? (el.groupIds.at(-1) as string | undefined) : undefined,
            dash: (el.strokeStyle !== undefined && el.strokeStyle !== 'solid') || undefined,
        };
        const labelText = label && {
            text: words(label.originalText ?? label.text).slice(0, 2000),
            size: size(label.fontSize),
        };
        const points = Array.isArray(el.points) ? (el.points as [number, number][]) : [];
        switch (el.type) {
            case 'rectangle':
            case 'ellipse':
            case 'diamond':
                return [
                    {
                        ...common,
                        ...labelText,
                        type: 'shape',
                        shape: el.type === 'rectangle' ? 'rect' : el.type,
                        hollow: !filled || undefined,
                        align: align(label?.textAlign),
                    },
                ];
            case 'text':
                if (el.containerId) return [];
                return [
                    {
                        ...common,
                        type: 'text',
                        // Room for the difference between the fonts.
                        w: Math.round(box.w * 1.15) + 12,
                        h: box.h + 8,
                        text: words(el.originalText ?? el.text).slice(0, 2000),
                        size: size(el.fontSize),
                        align: align(el.textAlign),
                        color: common.color === 'gray' ? undefined : common.color,
                    },
                ];
            case 'frame':
            case 'magicframe':
                return [{ ...common, type: 'section', color: 'gray', text: words(el.name) }];
            case 'image':
                return [{ ...common, type: 'image', src: words(el.fileId), color: undefined }];
            case 'freedraw':
                return [strokeOf(common, points, number(el.strokeWidth))];
            case 'line':
            case 'arrow': {
                const bound = (binding: unknown) => {
                    const id = (binding as Raw | null)?.elementId;
                    return typeof id === 'string' && placed.has(id) ? id : undefined;
                };
                const from = bound(el.startBinding);
                const to = bound(el.endBinding);
                // A line with bends that joins nothing keeps its form as a drawing.
                if (el.type === 'line' && points.length > 2) return [strokeOf(common, points, number(el.strokeWidth))];
                const [first, last] = [points[0] ?? [0, 0], points[points.length - 1] ?? [box.w, box.h]];
                const at = ([x, y]: [number, number]) => ({ x: Math.round(box.x + x), y: Math.round(box.y + y) });
                return [
                    {
                        ...common,
                        ...(labelText && { text: labelText.text.slice(0, 80) }),
                        type: 'connector',
                        x: 0,
                        y: 0,
                        w: 0,
                        h: 0,
                        from,
                        to,
                        start: from ? undefined : at(first),
                        end: to ? undefined : at(last),
                        arrows: el.startArrowhead ? 'both' : el.endArrowhead ? 'end' : 'none',
                        route: el.elbowed ? 'elbow' : undefined,
                    },
                ];
            }
            default:
                return [];
        }
    });
    const files = Object.fromEntries(
        Object.entries((data.files as Record<string, Raw>) ?? {}).map(([id, file]) => [id, words(file?.dataURL)]),
    );
    return { elements: copyElements(elements, { x: 0, y: 0 }), files };
}

function strokeOf(
    common: Omit<WhiteboardElement, 'type'>,
    points: [number, number][],
    width: number,
): WhiteboardElement {
    const left = Math.min(0, ...points.map((p) => p[0]));
    const top = Math.min(0, ...points.map((p) => p[1]));
    return {
        ...common,
        type: 'draw',
        x: Math.round(common.x + left),
        y: Math.round(common.y + top),
        w: Math.max(4, common.w),
        h: Math.max(4, common.h),
        points: points.map(([x, y]) => [Math.round(x - left), Math.round(y - top)]),
        stroke: Math.max(2, Math.min(8, Math.round(width * 1.5))),
    };
}
