import type { DesignElement } from '@/types/design';

export interface Box {
    x: number;
    y: number;
    w: number;
    h: number;
}
export interface Placed extends Box {
    rotation?: number;
}
export type Handle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w';
export interface Guide {
    axis: 'x' | 'y';
    at: number;
    from: number;
    to: number;
}

const MIN_SIDE = 4;

export function turn(x: number, y: number, degrees = 0): [number, number] {
    const angle = (degrees * Math.PI) / 180;
    const [sin, cos] = [Math.sin(angle), Math.cos(angle)];
    return [x * cos - y * sin, x * sin + y * cos];
}

/** The upright box around a rotated element. */
export function boundsOf(item: Placed): Box {
    if (!item.rotation) return { x: item.x, y: item.y, w: item.w, h: item.h };
    const angle = (item.rotation * Math.PI) / 180;
    const [sin, cos] = [Math.abs(Math.sin(angle)), Math.abs(Math.cos(angle))];
    const w = item.w * cos + item.h * sin;
    const h = item.w * sin + item.h * cos;
    return { x: item.x + item.w / 2 - w / 2, y: item.y + item.h / 2 - h / 2, w, h };
}

export function union(boxes: Box[]): Box {
    const x = Math.min(...boxes.map((box) => box.x));
    const y = Math.min(...boxes.map((box) => box.y));
    return {
        x,
        y,
        w: Math.max(...boxes.map((box) => box.x + box.w)) - x,
        h: Math.max(...boxes.map((box) => box.y + box.h)) - y,
    };
}

export function overlaps(a: Box, b: Box): boolean {
    return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

/** Whether a point of the page lies on the element, with `slack` pixels around thin ones. */
export function hits(item: Placed, x: number, y: number, slack = 0): boolean {
    const [dx, dy] = turn(x - (item.x + item.w / 2), y - (item.y + item.h / 2), -(item.rotation ?? 0));
    return Math.abs(dx) <= Math.max(item.w / 2, slack) && Math.abs(dy) <= Math.max(item.h / 2, slack);
}

/**
 * The box after dragging a handle by `dx`, `dy` on the page. The opposite side stays where it is,
 * also when the element is rotated.
 */
export function resizeBox(
    start: Placed,
    handle: Handle,
    dx: number,
    dy: number,
    options: { keepRatio?: boolean; fromCenter?: boolean } = {},
): Placed {
    const [moveX, moveY] = turn(dx, dy, -(start.rotation ?? 0));
    const sideX = handle.includes('e') ? 1 : handle.includes('w') ? -1 : 0;
    const sideY = handle.includes('s') ? 1 : handle.includes('n') ? -1 : 0;
    const factor = options.fromCenter ? 2 : 1;
    let w = Math.max(MIN_SIDE, start.w + moveX * sideX * factor);
    let h = Math.max(MIN_SIDE, start.h + moveY * sideY * factor);
    if (options.keepRatio && start.w > 0 && start.h > 0) {
        const scale = sideX === 0 ? h / start.h : sideY === 0 ? w / start.w : Math.max(w / start.w, h / start.h);
        w = start.w * scale;
        h = start.h * scale;
    }
    if (options.fromCenter) {
        return { ...start, x: start.x + (start.w - w) / 2, y: start.y + (start.h - h) / 2, w, h };
    }
    const [shiftX, shiftY] = turn(((w - start.w) / 2) * sideX, ((h - start.h) / 2) * sideY, start.rotation);
    const [centerX, centerY] = [start.x + start.w / 2 + shiftX, start.y + start.h / 2 + shiftY];
    return { ...start, x: centerX - w / 2, y: centerY - h / 2, w, h };
}

/** Moves and scales `item` along when the box around a selection changes from `from` to `to`. */
export function fitInto(item: DesignElement, from: Box, to: Box): Partial<DesignElement> {
    const scale = from.w > 0 ? to.w / from.w : to.h / from.h;
    const set: Partial<DesignElement> = {
        x: to.x + (item.x - from.x) * scale,
        y: to.y + (item.y - from.y) * scale,
        w: item.w * scale,
        h: item.h * scale,
    };
    if (item.size) set.size = item.size * scale;
    if (item.radius) set.radius = item.radius * scale;
    if (item.padding) set.padding = item.padding * scale;
    if (item.stroke) set.stroke = { ...item.stroke, width: item.stroke.width * scale };
    if (item.runs?.some((run) => run.size)) {
        set.runs = item.runs.map((run) => (run.size ? { ...run, size: run.size * scale } : run));
    }
    return set;
}

/** How far to move so that edges or centers of `moving` meet those of the page or of other boxes. */
export function snapMove(moving: Box, others: Box[], page: { w: number; h: number }, reach: number) {
    const all = [{ x: 0, y: 0, w: page.w, h: page.h }, ...others];
    const along = (axis: 'x' | 'y') => {
        const side = axis === 'x' ? 'w' : 'h';
        const [cross, crossSide] = axis === 'x' ? (['y', 'h'] as const) : (['x', 'w'] as const);
        let best: { by: number; at: number; box: Box } | null = null;
        for (const box of all) {
            for (const target of [box[axis], box[axis] + box[side] / 2, box[axis] + box[side]]) {
                for (const edge of [moving[axis], moving[axis] + moving[side] / 2, moving[axis] + moving[side]]) {
                    const by = target - edge;
                    if (Math.abs(by) <= reach && (!best || Math.abs(by) < Math.abs(best.by))) {
                        best = { by, at: target, box };
                    }
                }
            }
        }
        if (!best) return { by: 0, guide: null };
        const guide: Guide = {
            axis,
            at: best.at,
            from: Math.min(moving[cross], best.box[cross]),
            to: Math.max(moving[cross] + moving[crossSide], best.box[cross] + best.box[crossSide]),
        };
        return { by: best.by, guide };
    };
    const [x, y] = [along('x'), along('y')];
    return { dx: x.by, dy: y.by, guides: [x.guide, y.guide].filter((guide) => guide !== null) };
}

const PER_UNIT = { px: 1, mm: 96 / 25.4, cm: 96 / 2.54, in: 96 } as const;

export function toUnit(pixels: number, unit: keyof typeof PER_UNIT): number {
    const digits = unit === 'px' || unit === 'mm' ? 1 : 2;
    return Number((pixels / PER_UNIT[unit]).toFixed(digits));
}

/** The side of a page: 794 pixels are meant as 210 mm, not as 210.1. */
export function paperSide(pixels: number, unit: keyof typeof PER_UNIT): number {
    const side = toUnit(pixels, unit);
    const whole = Math.round(side);
    return Math.abs(fromUnit(whole, unit) - pixels) < 0.75 ? whole : side;
}

export function fromUnit(value: number, unit: keyof typeof PER_UNIT): number {
    return Math.round(value * PER_UNIT[unit] * 100) / 100;
}
