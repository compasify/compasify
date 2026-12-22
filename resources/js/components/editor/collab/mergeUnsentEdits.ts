import * as Y from 'yjs';

type Block = Y.XmlElement | Y.XmlText | Y.XmlHook;

const FRAGMENT = 'prosemirror';

export interface UnsentUpdate {
    /** Full server state the update was made on. */
    base: Uint8Array;
    update: Uint8Array;
}

function docFrom(...updates: Uint8Array[]): Y.Doc {
    const doc = new Y.Doc();
    for (const update of updates) Y.applyUpdate(doc, update);
    return doc;
}

function clientsOf(state: Uint8Array): number[] {
    return [...Y.decodeStateVector(Y.encodeStateVectorFromUpdate(state)).keys()];
}

/**
 * Full saves on the server rebuild the document under a new client id. Two states with no client in
 * common are therefore unrelated, and Yjs would duplicate or ignore content instead of merging it.
 */
export function sharesHistory(a: Uint8Array, b: Uint8Array): boolean {
    const clientsA = new Set(clientsOf(a));
    const clientsB = clientsOf(b);
    return clientsA.size === 0 || clientsB.length === 0 || clientsB.some((client) => clientsA.has(client));
}

/** The server and the editor write the same block with different key order, integer types and nulls. */
function canonicalValue(_key: string, value: unknown): unknown {
    if (typeof value === 'bigint') return Number(value);
    if (!value || typeof value !== 'object' || Array.isArray(value)) return value;
    return Object.fromEntries(
        Object.entries(value)
            .filter(([, item]) => item !== null && item !== undefined)
            .sort(([a], [b]) => (a < b ? -1 : 1)),
    );
}

type TextRun = { insert?: unknown; attributes?: Record<string, unknown> };

/** y-prosemirror adds a hash to the name of marks that may overlap, such as comments; the server does not. */
const markName = (key: string) => key.replace(/--[a-zA-Z0-9+/=]{8}$/, '');

/** The editor and the server split the same text into different pieces, so equal neighbours are joined. */
function describeChildren(children: unknown[]): unknown[] {
    const described: unknown[] = [];
    let lastMarks: string | null = null;
    for (const child of children) {
        if (!(child instanceof Y.XmlText)) {
            described.push(child instanceof Y.XmlElement ? describe(child) : JSON.stringify(child));
            lastMarks = null;
            continue;
        }
        for (const run of child.toDelta() as TextRun[]) {
            const marks = Object.entries(run.attributes ?? {})
                .map(([key, value]) => JSON.stringify([markName(key), value ?? {}], canonicalValue))
                .sort()
                .join();
            if (marks === lastMarks && typeof run.insert === 'string') {
                const last = described[described.length - 1] as [string, string];
                last[1] += run.insert;
            } else {
                described.push([marks, run.insert]);
                lastMarks = typeof run.insert === 'string' ? marks : null;
            }
        }
    }
    return described;
}

function describe(node: unknown): unknown {
    if (node instanceof Y.XmlElement) {
        return [node.nodeName, node.getAttributes(), describeChildren(node.toArray())];
    }
    return describeChildren([node]);
}

const blockKey = (block: Block) => JSON.stringify(describe(block), canonicalValue);

function plainText(node: unknown): string {
    if (node instanceof Y.XmlText) {
        return (node.toDelta() as Array<{ insert?: unknown }>)
            .map((op) => (typeof op.insert === 'string' ? op.insert : ''))
            .join('');
    }
    if (node instanceof Y.XmlElement) return node.toArray().map(plainText).filter(Boolean).join('\n');
    return '';
}

/** Index in `next` of each unchanged `base` block, or -1. */
function matchBlocks(base: string[], next: string[]): number[] {
    const matches = base.map(() => -1);
    let start = 0;
    while (start < base.length && start < next.length && base[start] === next[start]) {
        matches[start] = start;
        start++;
    }
    let baseEnd = base.length;
    let nextEnd = next.length;
    while (baseEnd > start && nextEnd > start && base[baseEnd - 1] === next[nextEnd - 1]) {
        matches[--baseEnd] = --nextEnd;
    }

    const rows = baseEnd - start;
    const cols = nextEnd - start;
    const lengths = Array.from({ length: rows + 1 }, () => new Uint32Array(cols + 1));
    for (let i = rows - 1; i >= 0; i--) {
        for (let j = cols - 1; j >= 0; j--) {
            lengths[i][j] =
                base[start + i] === next[start + j]
                    ? lengths[i + 1][j + 1] + 1
                    : Math.max(lengths[i + 1][j], lengths[i][j + 1]);
        }
    }
    for (let i = 0, j = 0; i < rows && j < cols;) {
        if (base[start + i] === next[start + j]) matches[start + i++] = start + j++;
        else if (lengths[i + 1][j] >= lengths[i][j + 1]) i++;
        else j++;
    }
    return matches;
}

function mergeBlocks(target: Y.XmlFragment, baseKeys: string[], local: Block[]): void {
    const localKeys = local.map(blockKey);
    const targetKeys = (target.toArray() as Block[]).map(blockKey);
    const inLocal = matchBlocks(baseKeys, localKeys);
    const inTarget = matchBlocks(baseKeys, targetKeys);

    const changes: Array<{ from: number; to: number; localFrom: number; localTo: number }> = [];
    let from = 0;
    let localFrom = 0;
    for (let i = 0; i <= baseKeys.length; i++) {
        const localTo = i === baseKeys.length ? local.length : inLocal[i];
        if (localTo === -1) continue;
        if (i > from || localTo > localFrom) changes.push({ from, to: i, localFrom, localTo });
        from = i + 1;
        localFrom = localTo + 1;
    }

    // Last change first, so earlier positions stay valid.
    for (const change of changes.reverse()) {
        let previous = change.from - 1;
        while (previous >= 0 && inTarget[previous] === -1) previous--;
        let following = change.to;
        while (following < baseKeys.length && inTarget[following] === -1) following++;
        const regionStart = previous < 0 ? 0 : inTarget[previous] + 1;
        const regionEnd = following >= baseKeys.length ? targetKeys.length : inTarget[following];

        const present = new Set(targetKeys.slice(regionStart, regionEnd));
        const additions = local
            .slice(change.localFrom, change.localTo)
            .filter((_, offset) => !present.has(localKeys[change.localFrom + offset]))
            .map((block) => block.clone() as Y.XmlElement);

        const replaced = inTarget.slice(change.from, change.to);
        // When the server also changed these blocks, both versions stay so nobody's text disappears.
        const untouched = replaced.every((index) => index !== -1);
        if (additions.length > 0) target.insert(untouched && replaced.length > 0 ? replaced[0] : regionEnd, additions);
        if (untouched) {
            for (const index of replaced.reverse()) target.delete(index + additions.length, 1);
        }
    }
}

/** Returns an update that carries the unsent edits and can be applied to `serverState`. */
export function rebaseUnsent({ base, update }: UnsentUpdate, serverState: Uint8Array): Uint8Array {
    if (sharesHistory(base, serverState)) return update;

    const baseDoc = docFrom(base);
    const localDoc = docFrom(base, update);
    const target = docFrom(serverState);
    try {
        const before = Y.encodeStateVector(target);
        const baseKeys = (baseDoc.getXmlFragment(FRAGMENT).toArray() as Block[]).map(blockKey);
        const local = localDoc.getXmlFragment(FRAGMENT).toArray() as Block[];
        target.transact(() => mergeBlocks(target.getXmlFragment(FRAGMENT), baseKeys, local));
        return Y.encodeStateAsUpdate(target, before);
    } finally {
        baseDoc.destroy();
        localDoc.destroy();
        target.destroy();
    }
}

/** Plain text of the blocks the unsent edits added or changed. */
export function unsentText({ base, update }: UnsentUpdate): string {
    const baseDoc = docFrom(base);
    const localDoc = docFrom(base, update);
    try {
        const known = new Set((baseDoc.getXmlFragment(FRAGMENT).toArray() as Block[]).map(blockKey));
        return (localDoc.getXmlFragment(FRAGMENT).toArray() as Block[])
            .filter((block) => !known.has(blockKey(block)))
            .map(plainText)
            .filter((value) => value.trim())
            .join('\n\n');
    } finally {
        baseDoc.destroy();
        localDoc.destroy();
    }
}
