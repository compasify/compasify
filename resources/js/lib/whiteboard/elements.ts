/** What a whiteboard holds, and the geometry and merging behind it. Pure, so it can be tested alone. */
import { resizedTable } from './table';

export const WHITEBOARD_COLORS = [
    'yellow',
    'orange',
    'red',
    'pink',
    'purple',
    'blue',
    'teal',
    'green',
    'gray',
] as const;
export type WhiteboardColor = (typeof WHITEBOARD_COLORS)[number];
export const SHAPES = [
    'rect',
    'ellipse',
    'diamond',
    'triangle',
    'parallelogram',
    'hexagon',
    'cylinder',
    'document',
    'star',
    'arrow',
    'pentagon',
    'trapezoid',
    'cross',
    'cloud',
    'bubble',
] as const;
export type ShapeKind = (typeof SHAPES)[number];
export const ELEMENT_TYPES = [
    'sticky',
    'text',
    'shape',
    'section',
    'issue',
    'draw',
    'connector',
    'image',
    'note',
    'table',
    'stamp',
    'link',
] as const;
export type ElementType = (typeof ELEMENT_TYPES)[number];
export const TEXT_SIZES = ['s', 'm', 'l', 'xl'] as const;
export type TextSize = (typeof TEXT_SIZES)[number];
export const TEXT_ALIGNS = ['left', 'center', 'right'] as const;
export type TextAlign = (typeof TEXT_ALIGNS)[number];
export const ROUTES = ['curve', 'elbow', 'straight'] as const;
export type Route = (typeof ROUTES)[number];
export const ARROWS = ['end', 'both', 'none'] as const;
export type Arrows = (typeof ARROWS)[number];
export const STROKES = [2, 4, 8] as const;
export const STAMPS = [
    '👍',
    '❤️',
    '🎉',
    '⭐',
    '✅',
    '❌',
    '❓',
    '💡',
    '🔥',
    '👀',
    '😂',
    '😮',
    '🙏',
    '🚀',
    '⚠️',
] as const;

/** How long the text of an element may be. */
export const textLimit = (type: ElementType) => (type === 'note' ? 10_000 : 2000);

export interface WhiteboardElement {
    id: string;
    type: ElementType;
    x: number;
    y: number;
    w: number;
    h: number;
    /** Stacking order; the higher one covers the other. */
    z?: number;
    text?: string;
    color?: WhiteboardColor;
    shape?: ShapeKind;
    /** Pen stroke, relative to `x` and `y`. */
    points?: [number, number][];
    /** What a connector joins; an end that joins nothing has a place of its own instead. */
    from?: string;
    to?: string;
    start?: Point;
    end?: Point;
    route?: Route;
    arrows?: Arrows;
    dash?: boolean;
    /** Line thickness of pen strokes and connectors. */
    stroke?: number;
    /** A pen stroke that lets what is under it show through. */
    marker?: boolean;
    /** A shape without a filling. */
    hollow?: boolean;
    size?: TextSize;
    bold?: boolean;
    align?: TextAlign;
    /** The rows of a table, with the width of its columns and the height of its rows. */
    cells?: string[][];
    columns?: number[];
    rows?: number[];
    /** The first row of the table names the columns. */
    head?: boolean;
    /** The web page a link card opens. */
    href?: string;
    /** What a stamp was put on; it moves along with it. */
    on?: string;
    /** A note that shows who wrote it. */
    signed?: boolean;
    /** Who added the element, as the server knows it. */
    by?: number;
    /** Added during a private round that is still going on. */
    private?: boolean;
    /** Someone else's private element: only its place is known. */
    hidden?: boolean;
    /** Address of an uploaded picture. */
    src?: string;
    /** Elements with the same group are selected and moved together. */
    group?: string;
    locked?: boolean;
    linked_issue_id?: number;
    issue_key?: string;
}

export interface Point {
    x: number;
    y: number;
}
export interface Box extends Point {
    w: number;
    h: number;
}
export interface View extends Point {
    zoom: number;
}

export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 3;

export const DEFAULT_SIZE: Record<Exclude<ElementType, 'connector' | 'draw' | 'image'>, { w: number; h: number }> = {
    sticky: { w: 180, h: 140 },
    text: { w: 220, h: 36 },
    shape: { w: 160, h: 90 },
    section: { w: 480, h: 320 },
    issue: { w: 240, h: 92 },
    note: { w: 320, h: 260 },
    table: { w: 450, h: 160 },
    stamp: { w: 56, h: 56 },
    link: { w: 260, h: 72 },
};

let lastId = 0;
export function newId(type: ElementType): string {
    lastId += 1;
    return `${type}-${Date.now().toString(36)}-${lastId}-${Math.random().toString(36).slice(2, 6)}`;
}

export const newGroup = () => `group-${Math.random().toString(36).slice(2, 10)}`;

/** Fills in what older boards did not store. */
export function readElements(raw: unknown): WhiteboardElement[] {
    if (!Array.isArray(raw)) return [];
    return raw
        .filter((el): el is WhiteboardElement => !!el && typeof el === 'object' && typeof el.id === 'string')
        .map((el) => {
            const type = el.type ?? 'sticky';
            const size =
                type === 'connector' || type === 'draw' || type === 'image' ? { w: 0, h: 0 } : DEFAULT_SIZE[type];
            return {
                ...el,
                type,
                x: Number(el.x) || 0,
                y: Number(el.y) || 0,
                w: el.w ?? size?.w ?? 0,
                h: el.h ?? size?.h ?? 0,
                ...(el.hidden && { locked: true }),
            };
        });
}

/** Sections lie under everything else, whatever their stacking order. */
export function inPaintOrder(elements: WhiteboardElement[]): WhiteboardElement[] {
    const layer = (el: WhiteboardElement) => (el.type === 'section' ? 0 : 1);
    return [...elements].sort((a, b) => layer(a) - layer(b) || (a.z ?? 0) - (b.z ?? 0));
}

/** The room an element takes; a connector between two elements takes none of its own. */
export function extentOf(el: WhiteboardElement): Box | null {
    if (el.type !== 'connector') return el;
    const ends = [el.start, el.end].filter((end) => end !== undefined);
    if (ends.length === 0) return null;
    const x = Math.min(...ends.map((end) => end.x));
    const y = Math.min(...ends.map((end) => end.y));
    return { x, y, w: Math.max(...ends.map((end) => end.x)) - x, h: Math.max(...ends.map((end) => end.y)) - y };
}

export function unionBox(boxes: Box[]): Box | null {
    if (boxes.length === 0) return null;
    const x = Math.min(...boxes.map((box) => box.x));
    const y = Math.min(...boxes.map((box) => box.y));
    return {
        x,
        y,
        w: Math.max(...boxes.map((box) => box.x + box.w)) - x,
        h: Math.max(...boxes.map((box) => box.y + box.h)) - y,
    };
}

export function boxOf(elements: WhiteboardElement[]): Box | null {
    return unionBox(elements.map(extentOf).filter((box) => box !== null));
}

/** Moves an element; the ends of a connector that join something stay with what they join. */
export function moved(el: WhiteboardElement, dx: number, dy: number): WhiteboardElement {
    const by = (point: Point) => ({ x: Math.round(point.x + dx), y: Math.round(point.y + dy) });
    if (el.type !== 'connector') return { ...el, ...by(el) };
    if (!el.start && !el.end) return el;
    return { ...el, ...(el.start && { start: by(el.start) }), ...(el.end && { end: by(el.end) }) };
}

/** Resizes an element; a pen stroke is stretched along. */
export function resized(el: WhiteboardElement, box: Box): WhiteboardElement {
    if (el.type === 'table') return resizedTable(el, box);
    const next = { ...el, ...box };
    if (el.type !== 'draw' || !el.points) return next;
    const sx = box.w / Math.max(el.w, 1);
    const sy = box.h / Math.max(el.h, 1);
    return { ...next, points: el.points.map(([x, y]) => [Math.round(x * sx), Math.round(y * sy)]) };
}

export function overlaps(a: Box, b: Box): boolean {
    return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

export function contains(outer: Box, inner: Box): boolean {
    return (
        inner.x >= outer.x &&
        inner.y >= outer.y &&
        inner.x + inner.w <= outer.x + outer.w &&
        inner.y + inner.h <= outer.y + outer.h
    );
}

/** The selection plus what moves with it: whatever lies fully inside a selected section, and stamps on anything. */
export function withSectionContents(elements: WhiteboardElement[], ids: Set<string>): Set<string> {
    const sections = elements.filter((el) => el.type === 'section' && ids.has(el.id));
    const all = new Set(ids);
    for (const el of sections.length > 0 ? elements : []) {
        const extent = !el.locked && extentOf(el);
        if (extent && sections.some((s) => s.id !== el.id && contains(s, extent))) all.add(el.id);
    }
    for (const el of elements) {
        if (el.type === 'stamp' && all.has(el.on ?? '')) all.add(el.id);
    }
    return all;
}

/** The selection plus everything grouped with it. */
export function withGroups(elements: WhiteboardElement[], ids: Set<string>): Set<string> {
    const groups = new Set(elements.flatMap((el) => (ids.has(el.id) && el.group ? [el.group] : [])));
    if (groups.size === 0) return ids;
    return new Set([...ids, ...elements.filter((el) => el.group && groups.has(el.group)).map((el) => el.id)]);
}

/** Removes elements together with the connectors that would be left hanging and the stamps on them. */
export function withoutElements(elements: WhiteboardElement[], ids: Set<string>): WhiteboardElement[] {
    return elements.filter(
        (el) =>
            !ids.has(el.id) &&
            !(el.type === 'connector' && (ids.has(el.from ?? '') || ids.has(el.to ?? ''))) &&
            !(el.type === 'stamp' && ids.has(el.on ?? '')),
    );
}

/** Copies elements beside the originals; connectors come along when both of their ends do. */
export function copyElements(elements: WhiteboardElement[], offset: Point): WhiteboardElement[] {
    const ids = new Map(elements.map((el) => [el.id, newId(el.type)]));
    const groups = new Map<string, string>();
    return elements.flatMap((el) => {
        const copy = { ...moved(el, offset.x, offset.y), id: ids.get(el.id) as string };
        // Whoever makes the copy is its author.
        delete copy.by;
        delete copy.private;
        if (el.on) copy.on = ids.get(el.on);
        if (el.group) {
            if (!groups.has(el.group)) groups.set(el.group, newGroup());
            copy.group = groups.get(el.group);
        }
        if (el.type !== 'connector') return [copy];
        const from = ids.get(el.from ?? '');
        const to = ids.get(el.to ?? '');
        if ((!from && !el.start) || (!to && !el.end)) return [];
        return [{ ...copy, from, to }];
    });
}

export function toBoard(point: Point, view: View): Point {
    return { x: (point.x - view.x) / view.zoom, y: (point.y - view.y) / view.zoom };
}

/** Zooms while keeping the board under `at` in place. */
export function zoomAt(view: View, at: Point, zoom: number): View {
    const next = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom));
    const ratio = next / view.zoom;
    return { zoom: next, x: at.x - (at.x - view.x) * ratio, y: at.y - (at.y - view.y) * ratio };
}

/** Shows the whole box, by default never larger than life. */
export function fitView(box: Box | null, width: number, height: number, padding = 72, largest = 1): View {
    if (!box) return { x: width / 2, y: height / 2, zoom: 1 };
    const fit = Math.min(
        (width - padding * 2) / Math.max(box.w, 1),
        (height - padding * 2) / Math.max(box.h, 1),
        largest,
    );
    const zoom = Math.max(MIN_ZOOM, fit);
    return { zoom, x: (width - box.w * zoom) / 2 - box.x * zoom, y: (height - box.h * zoom) / 2 - box.y * zoom };
}

type Side = 'top' | 'right' | 'bottom' | 'left';
export function anchor(box: Box, side: Side): Point {
    if (side === 'top') return { x: box.x + box.w / 2, y: box.y };
    if (side === 'bottom') return { x: box.x + box.w / 2, y: box.y + box.h };
    if (side === 'left') return { x: box.x, y: box.y + box.h / 2 };
    return { x: box.x + box.w, y: box.y + box.h / 2 };
}

export interface Line {
    d: string;
    start: Point;
    end: Point;
    middle: Point;
    /** Directions in which the arrowheads point, in radians. */
    startAngle: number;
    endAngle: number;
}

/** A line between the facing sides of two boxes; a box without size stands for a single point. */
export function connectorPath(from: Box, to: Box, route: Route = 'curve'): Line {
    const dx = to.x + to.w / 2 - (from.x + from.w / 2);
    const dy = to.y + to.h / 2 - (from.y + from.h / 2);
    const gapX = Math.abs(dx) - (from.w + to.w) / 2;
    const gapY = Math.abs(dy) - (from.h + to.h) / 2;
    const sideways = gapX >= gapY;
    // Diagonal neighbours are joined around the corner, which keeps the way back free for another connector.
    const corner = route !== 'straight' && to.w > 0 && Math.min(gapX, gapY) > 24;
    const endSideways = corner ? !sideways : sideways;
    const start = anchor(from, sideways ? (dx >= 0 ? 'right' : 'left') : dy >= 0 ? 'bottom' : 'top');
    const end = anchor(to, endSideways ? (dx >= 0 ? 'left' : 'right') : dy >= 0 ? 'top' : 'bottom');
    const heading = (along: boolean) => (along ? (dx >= 0 ? 0 : Math.PI) : dy >= 0 ? Math.PI / 2 : -Math.PI / 2);
    const angles = { startAngle: heading(sideways) + Math.PI, endAngle: heading(endSideways) };
    const between = (a: Point, b: Point) => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });

    if (route === 'straight') {
        const angle = Math.atan2(end.y - start.y, end.x - start.x);
        return {
            d: `M ${start.x} ${start.y} L ${end.x} ${end.y}`,
            start,
            end,
            middle: between(start, end),
            startAngle: angle + Math.PI,
            endAngle: angle,
        };
    }
    if (route === 'elbow') {
        const half = between(start, end);
        const bends = corner
            ? [sideways ? { x: end.x, y: start.y } : { x: start.x, y: end.y }]
            : sideways
              ? [
                    { x: half.x, y: start.y },
                    { x: half.x, y: end.y },
                ]
              : [
                    { x: start.x, y: half.y },
                    { x: end.x, y: half.y },
                ];
        return {
            d: `M ${[start, ...bends, end].map((p) => `${p.x} ${p.y}`).join(' L ')}`,
            start,
            end,
            middle: corner ? bends[0] : half,
            ...angles,
        };
    }
    const reach = (along: boolean) =>
        Math.max(24, Math.abs(along ? end.x - start.x : end.y - start.y) / (corner ? 1.5 : 2));
    const c1 = sideways
        ? { x: start.x + (dx >= 0 ? 1 : -1) * reach(true), y: start.y }
        : { x: start.x, y: start.y + (dy >= 0 ? 1 : -1) * reach(false) };
    const c2 = endSideways
        ? { x: end.x - (dx >= 0 ? 1 : -1) * reach(true), y: end.y }
        : { x: end.x, y: end.y - (dy >= 0 ? 1 : -1) * reach(false) };
    return {
        d: `M ${start.x} ${start.y} C ${c1.x} ${c1.y}, ${c2.x} ${c2.y}, ${end.x} ${end.y}`,
        start,
        end,
        middle: { x: (start.x + 3 * c1.x + 3 * c2.x + end.x) / 8, y: (start.y + 3 * c1.y + 3 * c2.y + end.y) / 8 },
        ...angles,
    };
}

export const routeOf = (el: WhiteboardElement): Route => el.route ?? (el.start || el.end ? 'straight' : 'curve');

/** The line of a connector, or null when something it joined is gone. */
export function connectorLine(el: WhiteboardElement, byId: Map<string, WhiteboardElement>): Line | null {
    const from = byId.get(el.from ?? '') ?? (el.start && { ...el.start, w: 0, h: 0 });
    const to = byId.get(el.to ?? '') ?? (el.end && { ...el.end, w: 0, h: 0 });
    return from && to ? connectorPath(from, to, routeOf(el)) : null;
}

export function arrowHead(tip: Point, angle: number, stroke: number): string {
    const length = 6 + stroke * 2.5;
    const corner = (side: number) => {
        const back = angle + Math.PI + side * 0.45;
        return `${(tip.x + Math.cos(back) * length).toFixed(1)} ${(tip.y + Math.sin(back) * length).toFixed(1)}`;
    };
    return `M ${tip.x} ${tip.y} L ${corner(1)} L ${corner(-1)} Z`;
}

/** Moves one end of a connector onto an element or to a free place. */
export function withEnd(el: WhiteboardElement, side: 'start' | 'end', at: string | Point): WhiteboardElement {
    const id = typeof at === 'string' ? at : undefined;
    const point = typeof at === 'string' ? undefined : { x: Math.round(at.x), y: Math.round(at.y) };
    return side === 'start' ? { ...el, from: id, start: point } : { ...el, to: id, end: point };
}

/** How single elements went from one state to another; `null` means it was not there. */
export type Changes = Map<string, { before: WhiteboardElement | null; after: WhiteboardElement | null }>;

const same = (a: WhiteboardElement | undefined, b: WhiteboardElement | undefined) =>
    a === b || JSON.stringify(a) === JSON.stringify(b);

export function diffElements(before: WhiteboardElement[], after: WhiteboardElement[]): Changes {
    const old = new Map(before.map((el) => [el.id, el]));
    const now = new Map(after.map((el) => [el.id, el]));
    const changes: Changes = new Map();
    for (const el of after) {
        if (!same(old.get(el.id), el)) changes.set(el.id, { before: old.get(el.id) ?? null, after: el });
    }
    for (const el of before) {
        if (!now.has(el.id)) changes.set(el.id, { before: el, after: null });
    }
    return changes;
}

/** Applies changes to a board that may have moved on: only the elements they name are touched. */
export function applyChanges(
    elements: WhiteboardElement[],
    changes: Changes,
    side: 'before' | 'after' = 'after',
): WhiteboardElement[] {
    const seen = new Set<string>();
    const next = elements.flatMap((el) => {
        const change = changes.get(el.id);
        if (!change) return [el];
        seen.add(el.id);
        const value = change[side];
        if (!value) return [];
        // A note keeps the issue made from it, even when an older state of the note comes back.
        const { linked_issue_id, issue_key } = el;
        return [linked_issue_id && !value.linked_issue_id ? { ...value, linked_issue_id, issue_key } : value];
    });
    for (const [id, change] of changes) {
        const value = change[side];
        if (!seen.has(id) && value) next.push(value);
    }
    return next;
}
