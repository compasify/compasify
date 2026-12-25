/** What a project whiteboard holds, and the geometry and merging behind it. Pure, so it can be tested alone. */

export const WHITEBOARD_COLORS = ['yellow', 'blue', 'green', 'pink', 'purple', 'gray'] as const;
export type WhiteboardColor = (typeof WHITEBOARD_COLORS)[number];
export type ShapeKind = 'rect' | 'ellipse' | 'diamond';
export type ElementType = 'sticky' | 'text' | 'shape' | 'section' | 'issue' | 'draw' | 'connector';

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
    from?: string;
    to?: string;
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

export const DEFAULT_SIZE: Record<Exclude<ElementType, 'connector' | 'draw'>, { w: number; h: number }> = {
    sticky: { w: 180, h: 140 },
    text: { w: 220, h: 36 },
    shape: { w: 160, h: 90 },
    section: { w: 480, h: 320 },
    issue: { w: 240, h: 92 },
};

let lastId = 0;
export function newId(type: ElementType): string {
    lastId += 1;
    return `${type}-${Date.now().toString(36)}-${lastId}-${Math.random().toString(36).slice(2, 6)}`;
}

/** Fills in what older boards did not store. */
export function readElements(raw: unknown): WhiteboardElement[] {
    if (!Array.isArray(raw)) return [];
    return raw
        .filter((el): el is WhiteboardElement => !!el && typeof el === 'object' && typeof el.id === 'string')
        .map((el) => {
            const type = el.type ?? 'sticky';
            const size = type === 'connector' || type === 'draw' ? { w: 0, h: 0 } : DEFAULT_SIZE[type];
            return {
                ...el,
                type,
                x: Number(el.x) || 0,
                y: Number(el.y) || 0,
                w: el.w ?? size?.w ?? 0,
                h: el.h ?? size?.h ?? 0,
            };
        });
}

/** Sections lie under everything else, whatever their stacking order. */
export function inPaintOrder(elements: WhiteboardElement[]): WhiteboardElement[] {
    const layer = (el: WhiteboardElement) => (el.type === 'section' ? 0 : 1);
    return [...elements].sort((a, b) => layer(a) - layer(b) || (a.z ?? 0) - (b.z ?? 0));
}

export function boxOf(elements: WhiteboardElement[]): Box | null {
    const placed = elements.filter((el) => el.type !== 'connector');
    if (placed.length === 0) return null;
    const x = Math.min(...placed.map((el) => el.x));
    const y = Math.min(...placed.map((el) => el.y));
    return {
        x,
        y,
        w: Math.max(...placed.map((el) => el.x + el.w)) - x,
        h: Math.max(...placed.map((el) => el.y + el.h)) - y,
    };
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

/** The selection plus whatever lies fully inside a selected section, which moves with it. */
export function withSectionContents(elements: WhiteboardElement[], ids: Set<string>): Set<string> {
    const sections = elements.filter((el) => el.type === 'section' && ids.has(el.id));
    if (sections.length === 0) return ids;
    const all = new Set(ids);
    for (const el of elements) {
        if (el.type !== 'connector' && sections.some((s) => s.id !== el.id && contains(s, el))) all.add(el.id);
    }
    return all;
}

/** Removes elements together with the connectors that would be left hanging. */
export function withoutElements(elements: WhiteboardElement[], ids: Set<string>): WhiteboardElement[] {
    return elements.filter(
        (el) => !ids.has(el.id) && !(el.type === 'connector' && (ids.has(el.from ?? '') || ids.has(el.to ?? ''))),
    );
}

/** Copies elements beside the originals; connectors come along when both of their ends do. */
export function copyElements(elements: WhiteboardElement[], offset: Point): WhiteboardElement[] {
    const ids = new Map(elements.map((el) => [el.id, newId(el.type)]));
    return elements.flatMap((el) => {
        const copy = { ...el, id: ids.get(el.id) as string, x: el.x + offset.x, y: el.y + offset.y };
        if (el.type !== 'connector') return [copy];
        const from = ids.get(el.from ?? '');
        const to = ids.get(el.to ?? '');
        return from && to ? [{ ...copy, x: 0, y: 0, from, to }] : [];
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

/** Shows the whole box, never larger than life. */
export function fitView(box: Box | null, width: number, height: number, padding = 72): View {
    if (!box) return { x: width / 2, y: height / 2, zoom: 1 };
    const fit = Math.min((width - padding * 2) / Math.max(box.w, 1), (height - padding * 2) / Math.max(box.h, 1), 1);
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

/** A curve between the facing sides of two boxes; a box without size stands for the pointer. */
export function connectorPath(from: Box, to: Box): { d: string; middle: Point } {
    const dx = to.x + to.w / 2 - (from.x + from.w / 2);
    const dy = to.y + to.h / 2 - (from.y + from.h / 2);
    const gapX = Math.abs(dx) - (from.w + to.w) / 2;
    const gapY = Math.abs(dy) - (from.h + to.h) / 2;
    const sideways = gapX >= gapY;
    // Diagonal neighbours are joined around the corner, which keeps the way back free for another connector.
    const corner = to.w > 0 && Math.min(gapX, gapY) > 24;
    const endSideways = corner ? !sideways : sideways;
    const start = anchor(from, sideways ? (dx >= 0 ? 'right' : 'left') : dy >= 0 ? 'bottom' : 'top');
    const end = anchor(to, endSideways ? (dx >= 0 ? 'left' : 'right') : dy >= 0 ? 'top' : 'bottom');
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
        middle: { x: (start.x + 3 * c1.x + 3 * c2.x + end.x) / 8, y: (start.y + 3 * c1.y + 3 * c2.y + end.y) / 8 },
    };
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

export type TemplateText =
    | 'flowStart'
    | 'flowStep'
    | 'flowDecision'
    | 'flowRework'
    | 'flowEnd'
    | 'flowYes'
    | 'flowNo'
    | 'retroGood'
    | 'retroImprove'
    | 'retroActions'
    | 'brainstormIdeas'
    | 'brainstormQuestions'
    | 'brainstormNext';
export type WhiteboardTemplate = 'blank' | 'brainstorm' | 'retro' | 'flow';

/** Starting content; `label` turns a key into text in the reader's language. */
export function templateElements(
    template: WhiteboardTemplate,
    label: (key: TemplateText) => string,
): WhiteboardElement[] {
    const make = (type: 'sticky' | 'shape' | 'section', values: Partial<WhiteboardElement>): WhiteboardElement => ({
        id: newId(type),
        type,
        x: 0,
        y: 0,
        ...DEFAULT_SIZE[type],
        ...values,
    });
    if (template === 'blank') return [];
    if (template === 'flow') {
        const steps: Partial<WhiteboardElement>[] = [
            { shape: 'ellipse', color: 'green', text: label('flowStart'), x: 0, y: 15 },
            { shape: 'rect', color: 'blue', text: label('flowStep'), x: 240, y: 15 },
            { shape: 'diamond', color: 'yellow', text: label('flowDecision'), x: 480, y: 0, w: 180, h: 120 },
            { shape: 'rect', color: 'blue', text: label('flowRework'), x: 240, y: 210 },
            { shape: 'ellipse', color: 'pink', text: label('flowEnd'), x: 740, y: 15 },
        ];
        const nodes = steps.map((step) => make('shape', step));
        const link = (from: number, to: number, text?: string): WhiteboardElement => ({
            id: newId('connector'),
            type: 'connector',
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            from: nodes[from].id,
            to: nodes[to].id,
            text,
        });
        return [
            ...nodes,
            link(0, 1),
            link(1, 2),
            link(2, 4, label('flowYes')),
            link(2, 3, label('flowNo')),
            link(3, 1),
        ];
    }
    const columns: [TemplateText, WhiteboardColor][] =
        template === 'retro'
            ? [
                  ['retroGood', 'green'],
                  ['retroImprove', 'pink'],
                  ['retroActions', 'blue'],
              ]
            : [
                  ['brainstormIdeas', 'yellow'],
                  ['brainstormQuestions', 'purple'],
                  ['brainstormNext', 'green'],
              ];
    return columns.flatMap(([key, color], i) => [
        make('section', { text: label(key), color, x: i * 460, y: 0, w: 430, h: 480 }),
        make('sticky', { text: '', color, x: i * 460 + 24, y: 60 }),
        make('sticky', { text: '', color, x: i * 460 + 224, y: 60 }),
    ]);
}
