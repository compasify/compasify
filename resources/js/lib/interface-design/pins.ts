import type { SceneGraph, SceneNode } from '@open-pencil/scene-graph';

interface Point {
    x: number;
    y: number;
}

/** Where a comment points: a place in a layer, so it moves along, and the same place on the page. */
export interface Pin {
    page: string;
    layer: string | null;
    inLayer: Point;
    onPage: Point;
}

const PREFIX = 'pin:';
/** Layers are numbered anew each time a file opens; the name they carry in the file stays. */
const nameOf = (node: SceneNode) => node.source.id ?? node.id;

function find(graph: SceneGraph, name: string): SceneNode | undefined {
    for (const node of graph.nodes.values()) if (node.source.id === name) return node;
    return graph.getNode(name);
}

/** The layer a comment at this place is about. What lies in an instance belongs to its component. */
export function layerAt(graph: SceneGraph, pageId: string, { x, y }: Point): SceneNode | null {
    // A screen's background is often locked, and people still comment on it.
    let found =
        graph.hitTestDeep(x, y, pageId) ?? graph.hitTestSelectable(x, y, pageId, new Set<string>(), { locked: true });
    for (let node = found; node?.parentId; node = graph.getNode(node.parentId) ?? null)
        if (node.type === 'INSTANCE') found = node;
    return found && found.id !== pageId ? found : null;
}

export function pinText(graph: SceneGraph, pageId: string, at: Point, layer: SceneNode | null): string {
    const page = graph.getNode(pageId);
    const corner = layer ? graph.getAbsolutePosition(layer.id) : { x: 0, y: 0 };
    const numbers = [at.x - corner.x, at.y - corner.y, at.x, at.y].map(Math.round).join(',');
    const unique = Math.random().toString(36).slice(2, 8);
    return `${PREFIX}${page ? nameOf(page) : ''}|${layer ? nameOf(layer) : ''}|${numbers}|${unique}`;
}

export function isPin(anchor: string | null | undefined): anchor is string {
    return anchor?.startsWith(PREFIX) ?? false;
}

export function readPin(anchor: string): Pin | null {
    if (!isPin(anchor)) return null;
    const [page = '', layer = '', numbers = ''] = anchor.slice(PREFIX.length).split('|');
    const [inX, inY, x, y] = numbers.split(',').map(Number);
    if (![inX, inY, x, y].every(Number.isFinite)) return null;
    return { page, layer: layer || null, inLayer: { x: inX, y: inY }, onPage: { x, y } };
}

/** Where a pin is now, or null when its page is gone. */
export function placeOf(graph: SceneGraph, pin: Pin): (Point & { pageId: string }) | null {
    const page = graph.getPages().find((page) => nameOf(page) === pin.page || page.id === pin.page);
    if (!page) return null;
    const layer = pin.layer ? find(graph, pin.layer) : undefined;
    if (!layer || !graph.isDescendant(layer.id, page.id)) return { ...pin.onPage, pageId: page.id };
    const corner = graph.getAbsolutePosition(layer.id);
    return { x: corner.x + pin.inLayer.x, y: corner.y + pin.inLayer.y, pageId: page.id };
}
