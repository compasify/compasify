import type { ShapeKind, WhiteboardElement } from './elements';

/** The outline of a shape in a box of the given size, shared by the board and its exports. */
export function shapePath(shape: ShapeKind, width: number, height: number): string {
    const w = Math.max(width - 2, 2);
    const h = Math.max(height - 2, 2);
    const at = (x: number, y: number) => `${round(1 + x * w)} ${round(1 + y * h)}`;
    const polygon = (...points: [number, number][]) => `M ${points.map(([x, y]) => at(x, y)).join(' L ')} Z`;
    switch (shape) {
        case 'ellipse':
            return `M ${at(0, 0.5)} A ${w / 2} ${h / 2} 0 1 1 ${at(1, 0.5)} A ${w / 2} ${h / 2} 0 1 1 ${at(0, 0.5)} Z`;
        case 'diamond':
            return polygon([0.5, 0], [1, 0.5], [0.5, 1], [0, 0.5]);
        case 'triangle':
            return polygon([0.5, 0], [1, 1], [0, 1]);
        case 'parallelogram':
            return polygon([0.18, 0], [1, 0], [0.82, 1], [0, 1]);
        case 'hexagon':
            return polygon([0.18, 0], [0.82, 0], [1, 0.5], [0.82, 1], [0.18, 1], [0, 0.5]);
        case 'arrow':
            return polygon([0, 0.22], [0.65, 0.22], [0.65, 0], [1, 0.5], [0.65, 1], [0.65, 0.78], [0, 0.78]);
        case 'star':
            return polygon(
                ...Array.from({ length: 10 }, (_, i): [number, number] => {
                    const angle = (i * Math.PI) / 5 - Math.PI / 2;
                    const reach = i % 2 === 0 ? 0.5 : 0.22;
                    return [0.5 + Math.cos(angle) * reach, 0.5 + Math.sin(angle) * reach];
                }),
            );
        case 'cylinder': {
            const arc = `A ${w / 2} ${round(h * 0.12)} 0 0`;
            return `M ${at(0, 0.12)} ${arc} 1 ${at(1, 0.12)} L ${at(1, 0.88)} ${arc} 1 ${at(0, 0.88)} Z M ${at(1, 0.12)} ${arc} 1 ${at(0, 0.12)}`;
        }
        case 'pentagon':
            return polygon([0.5, 0], [1, 0.4], [0.81, 1], [0.19, 1], [0, 0.4]);
        case 'trapezoid':
            return polygon([0, 0], [1, 0], [0.82, 1], [0.18, 1]);
        case 'cross':
            return polygon(
                ...([
                    [0.33, 0],
                    [0.67, 0],
                    [0.67, 0.33],
                    [1, 0.33],
                    [1, 0.67],
                    [0.67, 0.67],
                    [0.67, 1],
                    [0.33, 1],
                    [0.33, 0.67],
                    [0, 0.67],
                    [0, 0.33],
                    [0.33, 0.33],
                ] as [number, number][]),
            );
        case 'cloud':
            return `M ${at(0.22, 0.92)} C ${at(-0.06, 0.95)}, ${at(-0.06, 0.5)}, ${at(0.15, 0.46)} C ${at(0.12, 0.14)}, ${at(0.36, 0.02)}, ${at(0.45, 0.2)} C ${at(0.55, -0.1)}, ${at(0.85, 0.02)}, ${at(0.81, 0.36)} C ${at(1.06, 0.4)}, ${at(1.06, 0.92)}, ${at(0.8, 0.92)} Z`;
        case 'bubble':
            return `M ${at(0.06, 0)} L ${at(0.94, 0)} Q ${at(1, 0)} ${at(1, 0.1)} L ${at(1, 0.7)} Q ${at(1, 0.8)} ${at(0.94, 0.8)} L ${at(0.38, 0.8)} L ${at(0.2, 1)} L ${at(0.2, 0.8)} L ${at(0.06, 0.8)} Q ${at(0, 0.8)} ${at(0, 0.7)} L ${at(0, 0.1)} Q ${at(0, 0)} ${at(0.06, 0)} Z`;
        case 'document':
            return `M ${at(0, 0)} L ${at(1, 0)} L ${at(1, 0.86)} C ${at(0.75, 0.7)}, ${at(0.25, 1.12)}, ${at(0, 0.9)} Z`;
        default: {
            const r = Math.min(8, w / 2, h / 2);
            return `M ${1 + r} 1 H ${1 + w - r} Q ${1 + w} 1 ${1 + w} ${1 + r} V ${1 + h - r} Q ${1 + w} ${1 + h} ${1 + w - r} ${1 + h} H ${1 + r} Q 1 ${1 + h} 1 ${1 + h - r} V ${1 + r} Q 1 1 ${1 + r} 1 Z`;
        }
    }
}

const round = (value: number) => Math.round(value * 10) / 10;

/** A pen stroke, rounded off between the points the pointer went through. */
export function strokePath(points: [number, number][]): string {
    if (points.length < 3) return points.map(([x, y], i) => `${i === 0 ? 'M' : 'L'} ${x} ${y}`).join(' ');
    const [first, ...rest] = points;
    const last = rest[rest.length - 1];
    const curves = rest.slice(0, -1).map(([x, y], i) => {
        const [nextX, nextY] = rest[i + 1];
        return `Q ${x} ${y} ${round((x + nextX) / 2)} ${round((y + nextY) / 2)}`;
    });
    return `M ${first[0]} ${first[1]} ${curves.join(' ')} L ${last[0]} ${last[1]}`;
}

export const strokeWidth = (el: WhiteboardElement) => (el.stroke ?? (el.type === 'draw' ? 3 : 2)) * (el.marker ? 4 : 1);

/** Text size in pixels. */
export function fontSize(el: WhiteboardElement): number {
    const normal = el.type === 'text' || el.type === 'section' ? 16 : 14;
    return { s: 12, m: normal, l: 20, xl: 32 }[el.size ?? 'm'];
}
