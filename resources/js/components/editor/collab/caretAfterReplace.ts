import type { Node as PmNode } from '@tiptap/pm/model';

/** Where a caret at `pos` belongs once `before` has been replaced by `after`. */
export function caretAfterReplace(before: PmNode, after: PmNode, pos: number): number {
    const start = before.content.findDiffStart(after.content);
    const end = before.content.findDiffEnd(after.content);
    let next = pos;
    if (start !== null && end && pos > start && pos >= end.a) next = pos + end.b - end.a;
    return Math.max(0, Math.min(next, after.content.size));
}
