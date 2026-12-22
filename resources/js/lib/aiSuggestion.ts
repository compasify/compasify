import type { TipTapDoc } from '@/types/docs';

/**
 * Turns an AI rewrite into tracked changes: old words are marked as deletions and new ones as
 * insertions, so the reader accepts or rejects each block instead of losing the original.
 */

interface Mark {
    type: string;
    attrs?: Record<string, unknown>;
}

interface Node {
    type: string;
    text?: string;
    marks?: Mark[];
    attrs?: Record<string, unknown>;
    content?: Node[];
}

export interface SuggestionAuthor {
    author_id: number;
    author_name: string;
    created_at: string;
}

interface Context {
    attrs: SuggestionAuthor;
    nextId: () => string;
}

/** Formatting an AI reply can express; other marks (comments, colors) are not differences. */
const COMPARED_MARKS = new Set(['bold', 'italic', 'strike', 'code', 'link', 'underline']);
const TEXT_BLOCKS = new Set(['paragraph', 'heading']);

function signature(node: Node): string {
    const marks = (node.marks ?? [])
        .filter((mark) => COMPARED_MARKS.has(mark.type))
        .map((mark) => (mark.type === 'link' ? `link:${JSON.stringify(mark.attrs?.href)}` : mark.type))
        .sort();
    return node.type === 'text' ? `${node.text}|${marks.join(',')}` : JSON.stringify([node.type, node.attrs ?? {}]);
}

/** Words, spaces and punctuation become their own runs; inline nodes such as mentions stay whole. */
function tokens(content: Node[] | undefined): Node[] {
    return (content ?? []).flatMap((node) =>
        node.type === 'text'
            ? (node.text ?? '')
                  .split(/(\s+|[.,;:!?()"“”]+(?=\s|$))/)
                  .filter(Boolean)
                  .map((text) => ({ ...node, text }))
            : node,
    );
}

function blockKey(node: Node): string {
    const inner = TEXT_BLOCKS.has(node.type) ? tokens(node.content).map(signature) : (node.content ?? []).map(blockKey);
    const level = node.type === 'heading' ? node.attrs?.level : undefined;
    return JSON.stringify([node.type, level ?? null, node.type === 'text' ? signature(node) : inner]);
}

/** Longest common subsequence, as matching index pairs. */
function align(a: string[], b: string[]): [number, number][] {
    const table = Array.from({ length: a.length + 1 }, () => Array.from<number>({ length: b.length + 1 }).fill(0));
    for (let i = a.length - 1; i >= 0; i--) {
        for (let j = b.length - 1; j >= 0; j--) {
            table[i][j] = a[i] === b[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
        }
    }
    const pairs: [number, number][] = [];
    for (let i = 0, j = 0; i < a.length && j < b.length;) {
        if (a[i] === b[j]) pairs.push([i++, j++]);
        else if (table[i + 1][j] >= table[i][j + 1]) i++;
        else j++;
    }
    return pairs;
}

function withMark(node: Node, type: 'suggestionInsert' | 'suggestionDelete', id: string, context: Context): Node {
    if (node.type !== 'text') return node;
    return { ...node, marks: [...(node.marks ?? []), { type, attrs: { suggestion_id: id, ...context.attrs } }] };
}

/** Marks every word of a block, or returns null when it has no text a decision could act on. */
function markAll(node: Node, type: 'suggestionInsert' | 'suggestionDelete', id: string, context: Context): Node | null {
    // Code blocks cannot carry marks.
    if (node.type === 'codeBlock') return null;
    if (node.type === 'text') return withMark(node, type, id, context);
    if (!node.content?.length) return null;
    let marked = false;
    const content = node.content.map((child) => {
        const next = markAll(child, type, id, context);
        marked ||= next !== null;
        return next ?? child;
    });
    return marked ? { ...node, content } : null;
}

function mergeText(before: Node, after: Node, context: Context): Node {
    const a = tokens(before.content);
    const b = tokens(after.content);
    // A lone space between two changed words would interleave old and new text, so it changes with them.
    const pairs = align(a.map(signature), b.map(signature)).filter(([x, y], index, all) => {
        if (a[x].type !== 'text' || a[x].text?.trim()) return true;
        const previous = all[index - 1];
        const next = all[index + 1];
        const followsKept = previous ? previous[0] === x - 1 && previous[1] === y - 1 : x === 0 && y === 0;
        const leadsKept = next ? next[0] === x + 1 && next[1] === y + 1 : x === a.length - 1 && y === b.length - 1;
        return followsKept || leadsKept;
    });
    const id = context.nextId();
    const content: Node[] = [];
    let i = 0;
    let j = 0;
    for (const [x, y] of [...pairs, [a.length, b.length] as [number, number]]) {
        // Inline nodes other than text cannot be suggested, so the original ones stay.
        content.push(...a.slice(i, x).map((node) => withMark(node, 'suggestionDelete', id, context)));
        content.push(
            ...b
                .slice(j, y)
                .filter((node) => node.type === 'text')
                .map((node) => withMark(node, 'suggestionInsert', id, context)),
        );
        if (x < a.length) content.push(a[x]);
        i = x + 1;
        j = y + 1;
    }
    return { ...before, content: joinRuns(content) };
}

function joinRuns(content: Node[]): Node[] {
    return content.reduce<Node[]>((out, node) => {
        const last = out.at(-1);
        if (
            node.type === 'text' &&
            last?.type === 'text' &&
            JSON.stringify(last.marks) === JSON.stringify(node.marks)
        ) {
            out[out.length - 1] = { ...last, text: `${last.text}${node.text}` };
        } else out.push(node);
        return out;
    }, []);
}

function sameShape(a: Node, b: Node): boolean {
    return a.type === b.type && (a.type !== 'heading' || a.attrs?.level === b.attrs?.level);
}

function mergeBlocks(before: Node[], after: Node[], context: Context): Node[] {
    const pairs = align(before.map(blockKey), after.map(blockKey));
    const out: Node[] = [];
    let i = 0;
    let j = 0;
    for (const [x, y] of [...pairs, [before.length, after.length] as [number, number]]) {
        const removed = before.slice(i, x);
        const added = after.slice(j, y);
        for (const node of removed) {
            const match = added.findIndex((candidate) => sameShape(node, candidate));
            // New blocks that come before the match keep their place ahead of it.
            if (match >= 0) {
                out.push(...inserted(added.splice(0, match), context));
                const next = added.shift() as Node;
                if (node.type === 'codeBlock') out.push(node);
                else if (TEXT_BLOCKS.has(node.type)) out.push(mergeText(node, next, context));
                else out.push({ ...node, content: mergeBlocks(node.content ?? [], next.content ?? [], context) });
            } else {
                out.push(markAll(node, 'suggestionDelete', context.nextId(), context) ?? node);
            }
        }
        out.push(...inserted(added, context));
        if (x < before.length) out.push(before[x]);
        i = x + 1;
        j = y + 1;
    }
    return out;
}

function inserted(nodes: Node[], context: Context): Node[] {
    return nodes.flatMap((node) => markAll(node, 'suggestionInsert', context.nextId(), context) ?? []);
}

/**
 * Proposes `replacement` as the new content of `doc`.
 * Text that did not change keeps its original node, with its comments and colors.
 */
export function suggestRewrite(
    doc: TipTapDoc,
    replacement: TipTapDoc,
    author: SuggestionAuthor,
    nextId: () => string,
): TipTapDoc {
    const blocks = mergeBlocks(
        (doc.content ?? []) as unknown as Node[],
        (replacement.content ?? []) as unknown as Node[],
        { attrs: author, nextId },
    );
    return { ...doc, content: blocks } as TipTapDoc;
}
