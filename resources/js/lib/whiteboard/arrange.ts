import { type Box, contains, extentOf, moved, type Point, unionBox, type WhiteboardElement } from './elements';

export type Arrangement = 'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom' | 'spreadX' | 'spreadY' | 'tidy';

interface Unit {
    box: Box;
    ids: Set<string>;
}

/** What moves as one: a group, a section with its contents, or a single element. */
function unitsOf(elements: WhiteboardElement[], ids: Set<string>): Unit[] {
    const chosen = elements.filter((el) => ids.has(el.id) && el.type !== 'connector' && !el.locked);
    const sections = chosen.filter((el) => el.type === 'section');
    const units = new Map<string, WhiteboardElement[]>();
    for (const el of chosen) {
        if (sections.some((section) => section.id !== el.id && contains(section, el))) continue;
        const key = el.group ?? el.id;
        units.set(key, [...(units.get(key) ?? []), el]);
    }
    return [...units.values()].map((members) => {
        const inside = elements.filter(
            (el) =>
                !el.locked &&
                members.some((m) => {
                    const extent = extentOf(el);
                    return m.type === 'section' && m.id !== el.id && extent && contains(m, extent);
                }),
        );
        return { box: unionBox(members) as Box, ids: new Set([...members, ...inside].map((el) => el.id)) };
    });
}

export function countUnits(elements: WhiteboardElement[], ids: Set<string>): number {
    return unitsOf(elements, ids).length;
}

export function arrange(elements: WhiteboardElement[], ids: Set<string>, how: Arrangement): WhiteboardElement[] {
    const units = unitsOf(elements, ids);
    const all = unionBox(units.map((unit) => unit.box));
    if (!all || units.length < 2) return elements;

    const targets = new Map<Unit, Point>();
    if (how === 'spreadX' || how === 'spreadY') {
        const [from, length] = how === 'spreadX' ? (['x', 'w'] as const) : (['y', 'h'] as const);
        const sorted = [...units].sort((a, b) => a.box[from] - b.box[from]);
        const used = sorted.reduce((sum, unit) => sum + unit.box[length], 0);
        const gap = (all[length] - used) / (sorted.length - 1);
        let next = all[from];
        for (const unit of sorted) {
            targets.set(unit, { ...unit.box, [from]: next });
            next += unit.box[length] + gap;
        }
    } else if (how === 'tidy') {
        const w = Math.max(...units.map((unit) => unit.box.w)) + 20;
        const h = Math.max(...units.map((unit) => unit.box.h)) + 20;
        const row = (unit: Unit) => Math.round((unit.box.y - all.y) / h);
        const sorted = [...units].sort((a, b) => row(a) - row(b) || a.box.x - b.box.x);
        const columns = Math.ceil(Math.sqrt(sorted.length));
        sorted.forEach((unit, i) =>
            targets.set(unit, { x: all.x + (i % columns) * w, y: all.y + Math.floor(i / columns) * h }),
        );
    } else {
        for (const unit of units) {
            const { x, y, w, h } = unit.box;
            targets.set(unit, {
                x: { left: all.x, center: all.x + (all.w - w) / 2, right: all.x + all.w - w }[how as string] ?? x,
                y: { top: all.y, middle: all.y + (all.h - h) / 2, bottom: all.y + all.h - h }[how as string] ?? y,
            });
        }
    }
    const shift = new Map<string, Point>();
    for (const [unit, at] of targets) {
        for (const id of unit.ids) shift.set(id, { x: at.x - unit.box.x, y: at.y - unit.box.y });
    }
    return elements.map((el) => {
        const by = shift.get(el.id);
        return by && (by.x !== 0 || by.y !== 0) ? moved(el, by.x, by.y) : el;
    });
}

export interface Guide {
    axis: 'x' | 'y';
    at: number;
    from: number;
    to: number;
}

/** How far to nudge a box being moved so that it lines up with one of the others. */
export function snap(box: Box, others: Box[], tolerance: number): { dx: number; dy: number; guides: Guide[] } {
    const guides: Guide[] = [];
    const nudge = (axis: 'x' | 'y') => {
        const [size, across, breadth] = axis === 'x' ? (['w', 'y', 'h'] as const) : (['h', 'x', 'w'] as const);
        let best: { by: number; at: number; other: Box } | null = null;
        for (const other of others) {
            for (const line of [0, 0.5, 1]) {
                for (const mine of [0, 0.5, 1]) {
                    // Middles only line up with middles.
                    if ((line === 0.5) !== (mine === 0.5)) continue;
                    const at = other[axis] + other[size] * line;
                    const by = at - (box[axis] + box[size] * mine);
                    if (Math.abs(by) <= tolerance && (!best || Math.abs(by) < Math.abs(best.by)))
                        best = { by, at, other };
                }
            }
        }
        if (!best) return 0;
        const { other } = best;
        guides.push({
            axis,
            at: best.at,
            from: Math.min(box[across], other[across]),
            to: Math.max(box[across] + box[breadth], other[across] + other[breadth]),
        });
        return best.by;
    };
    return { dx: nudge('x'), dy: nudge('y'), guides };
}

/** Rows from top to bottom, and from left to right inside a row. */
export function inReadingOrder<T extends Box>(boxes: T[]): T[] {
    const rows: T[][] = [];
    for (const box of [...boxes].sort((a, b) => a.y - b.y)) {
        const row = rows[rows.length - 1];
        if (row && box.y < row[0].y + row[0].h / 2) row.push(box);
        else rows.push([box]);
    }
    return rows.flatMap((row) => row.sort((a, b) => a.x - b.x));
}
