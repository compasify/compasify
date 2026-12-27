import type { Fill, SceneGraph, SceneNode } from '@open-pencil/scene-graph';
import type { AnimatedLayer } from '@open-pencil/scene-graph/motion';

const RADII = [
    'cornerRadius',
    'topLeftRadius',
    'topRightRadius',
    'bottomLeftRadius',
    'bottomRightRadius',
] as const satisfies readonly (keyof SceneNode)[];
/** Layers whose content is laid out in their box, so the box itself can change size on the way. */
const BOXES: ReadonlySet<string> = new Set(['FRAME', 'RECTANGLE', 'INSTANCE', 'COMPONENT', 'ELLIPSE']);

type Look = Pick<
    SceneNode,
    'type' | 'x' | 'y' | 'width' | 'height' | 'rotation' | 'opacity' | 'fills' | (typeof RADII)[number]
>;
/** How each layer of a frame looks, by its path of names. */
export type Looks = Map<string, Look & { id: string }>;

/** What a frame looks like now. Layers of two frames belong together when their names and places do. */
export function looksOf(graph: SceneGraph, frameId: string): Looks {
    const looks: Looks = new Map();
    const visit = (id: string, path: string) => {
        const node = graph.getNode(id);
        if (!node?.visible) return;
        const { type, x, y, width, height, rotation, opacity, fills } = node;
        const radii = Object.fromEntries(RADII.map((key) => [key, node[key]])) as Pick<
            SceneNode,
            (typeof RADII)[number]
        >;
        looks.set(path, { id, type, x, y, width, height, rotation, opacity, fills, ...radii });
        const counts = new Map<string, number>();
        for (const childId of node.childIds) {
            const name = graph.getNode(childId)?.name ?? '';
            const count = counts.get(name) ?? 0;
            counts.set(name, count + 1);
            visit(childId, `${path}\n${name}\t${count}`);
        }
    };
    visit(frameId, '');
    return looks;
}

const between = (from: number, to: number, at: number) => from + (to - from) * at;

function fillsBetween(from: readonly Fill[], to: readonly Fill[], at: number): Fill[] | null {
    if (from === to || from.length !== to.length) return null;
    if (![...from, ...to].every(({ type }) => type === 'SOLID')) return null;
    return to.map((fill, index) => {
        const before = from[index];
        const mix = (key: 'r' | 'g' | 'b' | 'a') => between(before.color[key], fill.color[key], at);
        return {
            ...fill,
            opacity: between(before.opacity, fill.opacity, at),
            color: { r: mix('r'), g: mix('g'), b: mix('b'), a: mix('a') },
        };
    });
}

/** The layers of the second state, drawn `at` (0 to 1) of the way from the first. */
export function inBetween(from: Looks, to: Looks, at: number): Map<string, AnimatedLayer> {
    const layers = new Map<string, AnimatedLayer>();
    for (const [path, after] of to) {
        const before = from.get(path);
        const still = { x: 0, y: 0, rotation: 0, scaleX: 1, scaleY: 1 };
        if (!before) {
            // Only the outermost new layer fades in; what it holds comes with it.
            const parent = path.slice(0, path.lastIndexOf('\n'));
            if (from.has(parent))
                layers.set(after.id, {
                    fields: { opacity: after.opacity * Math.min(1, Math.max(0, at)) },
                    transform: still,
                });
            continue;
        }
        const fields: Partial<SceneNode> = {};
        const transform = { ...still };
        if (path !== '') {
            const width = between(before.width, after.width, at);
            const height = between(before.height, after.height, at);
            const x = between(before.x, after.x, at);
            const y = between(before.y, after.y, at);
            if (BOXES.has(after.type) && BOXES.has(before.type)) {
                if (x !== after.x) fields.x = x;
                if (y !== after.y) fields.y = y;
                if (width !== after.width) fields.width = Math.max(0, width);
                if (height !== after.height) fields.height = Math.max(0, height);
                for (const key of RADII) {
                    const radius = between(before[key], after[key], at);
                    if (radius !== after[key]) fields[key] = Math.max(0, radius);
                }
            } else if (after.type === 'TEXT') {
                transform.x = x - after.x;
                transform.y = y - after.y;
            } else {
                // A drawn shape keeps its points; it is scaled about its middle instead.
                if (after.width > 0) transform.scaleX = width / after.width;
                if (after.height > 0) transform.scaleY = height / after.height;
                transform.x = x + width / 2 - (after.x + after.width / 2);
                transform.y = y + height / 2 - (after.y + after.height / 2);
            }
            const rotation = between(before.rotation, after.rotation, at);
            if (rotation !== after.rotation) fields.rotation = rotation;
            const opacity = between(before.opacity, after.opacity, at);
            if (opacity !== after.opacity) fields.opacity = Math.min(1, Math.max(0, opacity));
        }
        const fills = fillsBetween(before.fills, after.fills, at);
        if (fills) fields.fills = fills;
        const isMoved = transform.x !== 0 || transform.y !== 0 || transform.scaleX !== 1 || transform.scaleY !== 1;
        if (isMoved || Object.keys(fields).length > 0) layers.set(after.id, { fields, transform });
    }
    return layers;
}
