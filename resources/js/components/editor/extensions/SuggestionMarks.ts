import type { Mark as PmMark, Node as PmNode } from '@tiptap/pm/model';
import { Plugin, PluginKey, TextSelection } from '@tiptap/pm/state';
import { ReplaceAroundStep, ReplaceStep } from '@tiptap/pm/transform';
import { Extension, Mark, mergeAttributes } from '@tiptap/react';
import type { TipTapDoc } from '@/types/docs';

export type EditorCollabMode = 'editing' | 'suggesting' | 'viewing';

export interface SuggestionMarkAttrs {
    suggestion_id: string;
    author_id: number;
    author_name: string;
    created_at: string;
}

export interface SuggestionSummary {
    suggestion_id: string;
    author_id: number;
    author_name: string;
    created_at: string;
    inserted_text: string;
    deleted_text: string;
    kind: 'insert' | 'delete' | 'replace';
}

export const SUGGESTING_INTERNAL_META = 'docSuggestingInternal';
const suggestingPluginKey = new PluginKey('docSuggestingMode');

declare module '@tiptap/core' {
    interface Commands<ReturnType> {
        suggestionInsert: {
            setSuggestionInsert: (attrs: SuggestionMarkAttrs) => ReturnType;
            unsetSuggestionInsert: () => ReturnType;
        };
        suggestionDelete: {
            setSuggestionDelete: (attrs: SuggestionMarkAttrs) => ReturnType;
            unsetSuggestionDelete: () => ReturnType;
        };
    }
}

function parseAuthorId(raw: string | null): number {
    if (!raw) return 0;
    const parsed = Number(raw);
    return Number.isFinite(parsed) && parsed > 0 ? parsed : 0;
}

export function createSuggestionId(): string {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
        return `sug-${crypto.randomUUID().slice(0, 12)}`;
    }
    return `sug-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

export const SuggestionInsertMark = Mark.create({
    name: 'suggestionInsert',
    inclusive: false,
    excludes: '',

    addAttributes() {
        return {
            suggestion_id: {
                default: '',
                parseHTML: (el) => el.getAttribute('data-suggestion-id') ?? '',
                renderHTML: (attrs) =>
                    attrs.suggestion_id ? { 'data-suggestion-id': String(attrs.suggestion_id) } : {},
            },
            author_id: {
                default: 0,
                parseHTML: (el) => parseAuthorId(el.getAttribute('data-author-id')),
                renderHTML: (attrs) => (attrs.author_id ? { 'data-author-id': String(attrs.author_id) } : {}),
            },
            author_name: {
                default: '',
                parseHTML: (el) => el.getAttribute('data-author-name') ?? '',
                renderHTML: (attrs) => (attrs.author_name ? { 'data-author-name': String(attrs.author_name) } : {}),
            },
            created_at: {
                default: '',
                parseHTML: (el) => el.getAttribute('data-created-at') ?? '',
                renderHTML: (attrs) => (attrs.created_at ? { 'data-created-at': String(attrs.created_at) } : {}),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'ins[data-suggestion-insert]' }, { tag: 'span[data-suggestion-insert]' }];
    },

    renderHTML({ HTMLAttributes }) {
        return [
            'ins',
            mergeAttributes(
                {
                    'data-suggestion-insert': 'true',
                    class: 'doc-suggestion-insert rounded-[2px] bg-emerald-500/15 text-emerald-800 underline decoration-emerald-500/70 decoration-2 underline-offset-2 dark:bg-emerald-500/20 dark:text-emerald-200',
                },
                HTMLAttributes,
            ),
            0,
        ];
    },

    addCommands() {
        return {
            setSuggestionInsert:
                (attrs) =>
                ({ commands }) =>
                    commands.setMark(this.name, attrs),
            unsetSuggestionInsert:
                () =>
                ({ commands }) =>
                    commands.unsetMark(this.name),
        };
    },
});

export const SuggestionDeleteMark = Mark.create({
    name: 'suggestionDelete',
    inclusive: false,
    excludes: '',

    addAttributes() {
        return {
            suggestion_id: {
                default: '',
                parseHTML: (el) => el.getAttribute('data-suggestion-id') ?? '',
                renderHTML: (attrs) =>
                    attrs.suggestion_id ? { 'data-suggestion-id': String(attrs.suggestion_id) } : {},
            },
            author_id: {
                default: 0,
                parseHTML: (el) => parseAuthorId(el.getAttribute('data-author-id')),
                renderHTML: (attrs) => (attrs.author_id ? { 'data-author-id': String(attrs.author_id) } : {}),
            },
            author_name: {
                default: '',
                parseHTML: (el) => el.getAttribute('data-author-name') ?? '',
                renderHTML: (attrs) => (attrs.author_name ? { 'data-author-name': String(attrs.author_name) } : {}),
            },
            created_at: {
                default: '',
                parseHTML: (el) => el.getAttribute('data-created-at') ?? '',
                renderHTML: (attrs) => (attrs.created_at ? { 'data-created-at': String(attrs.created_at) } : {}),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'del[data-suggestion-delete]' }, { tag: 'span[data-suggestion-delete]' }];
    },

    renderHTML({ HTMLAttributes }) {
        return [
            'del',
            mergeAttributes(
                {
                    'data-suggestion-delete': 'true',
                    class: 'doc-suggestion-delete rounded-[2px] bg-rose-500/15 text-rose-800 line-through decoration-rose-500/80 dark:bg-rose-500/20 dark:text-rose-200',
                },
                HTMLAttributes,
            ),
            0,
        ];
    },

    addCommands() {
        return {
            setSuggestionDelete:
                (attrs) =>
                ({ commands }) =>
                    commands.setMark(this.name, attrs),
            unsetSuggestionDelete:
                () =>
                ({ commands }) =>
                    commands.unsetMark(this.name),
        };
    },
});

export interface SuggestingModeOptions {
    isSuggesting: () => boolean;
    getActor: () => { id: number; name: string };
}

function findAdjacentSuggestionId(doc: PmNode, pos: number, actorId: number): string | null {
    const clamped = Math.max(0, Math.min(pos, doc.content.size));
    const $pos = doc.resolve(clamped);
    const nodeBefore = $pos.nodeBefore;
    if (nodeBefore?.isText) {
        const mark = nodeBefore.marks.find(
            (m) => m.type.name === 'suggestionInsert' && Number(m.attrs.author_id) === actorId && m.attrs.suggestion_id,
        );
        if (mark) return String(mark.attrs.suggestion_id);
    }
    const nodeAfter = $pos.nodeAfter;
    if (nodeAfter?.isText) {
        const mark = nodeAfter.marks.find(
            (m) => m.type.name === 'suggestionInsert' && Number(m.attrs.author_id) === actorId && m.attrs.suggestion_id,
        );
        if (mark) return String(mark.attrs.suggestion_id);
    }
    return null;
}

export const SuggestingModeExtension = Extension.create<SuggestingModeOptions>({
    name: 'docSuggestingMode',

    addOptions() {
        return {
            isSuggesting: () => false,
            getActor: () => ({ id: 0, name: 'Member' }),
        };
    },

    addProseMirrorPlugins() {
        const { isSuggesting, getActor } = this.options;

        return [
            new Plugin({
                key: suggestingPluginKey,
                appendTransaction(transactions, oldState, newState) {
                    if (!isSuggesting()) return null;

                    const hasRelevantDocChange = transactions.some(
                        (tr) =>
                            tr.docChanged &&
                            !tr.getMeta(SUGGESTING_INTERNAL_META) &&
                            !tr.getMeta('y-sync$') &&
                            !tr.getMeta('suggestionDecision'),
                    );
                    if (!hasRelevantDocChange) return null;

                    const actor = getActor();
                    if (!actor.id) return null;

                    const insertMarkType = newState.schema.marks.suggestionInsert;
                    const deleteMarkType = newState.schema.marks.suggestionDelete;
                    if (!insertMarkType || !deleteMarkType) return null;

                    const tr = newState.tr;
                    tr.setMeta(SUGGESTING_INTERNAL_META, true);
                    let touched = false;
                    let sharedSuggestionId: string | null = null;
                    const nowIso = new Date().toISOString();

                    for (const origTr of transactions) {
                        if (
                            !origTr.docChanged ||
                            origTr.getMeta(SUGGESTING_INTERNAL_META) ||
                            origTr.getMeta('y-sync$') ||
                            origTr.getMeta('suggestionDecision')
                        ) {
                            continue;
                        }

                        for (let sIdx = 0; sIdx < origTr.steps.length; sIdx++) {
                            const step = origTr.steps[sIdx];
                            if (!(step instanceof ReplaceStep) && !(step instanceof ReplaceAroundStep)) {
                                continue;
                            }

                            const docBeforeStep = origTr.docs[sIdx] ?? oldState.doc;
                            const deletedStart = step.from;
                            const deletedEnd = step.to;
                            const insertedSize = step instanceof ReplaceStep ? step.slice.size : 0;

                            const mapFromStepEnd = (pos: number, assoc = -1): number => {
                                let mapped = pos;
                                for (let k = sIdx + 1; k < origTr.mapping.maps.length; k++) {
                                    mapped = origTr.mapping.maps[k].map(mapped, assoc);
                                }
                                return tr.mapping.map(mapped, assoc);
                            };

                            const reusedId: string | null =
                                sharedSuggestionId ?? findAdjacentSuggestionId(docBeforeStep, deletedStart, actor.id);
                            const suggestionId: string = reusedId ?? createSuggestionId();
                            sharedSuggestionId = suggestionId;

                            // 1. Mark newly inserted text runs with suggestionInsert.
                            if (insertedSize > 0) {
                                const mappedFrom = mapFromStepEnd(deletedStart, -1);
                                const mappedTo = mapFromStepEnd(deletedStart + insertedSize, 1);
                                if (mappedTo > mappedFrom) {
                                    const insertMark = insertMarkType.create({
                                        suggestion_id: suggestionId,
                                        author_id: actor.id,
                                        author_name: actor.name,
                                        created_at: nowIso,
                                    });
                                    tr.doc.nodesBetween(
                                        Math.max(0, mappedFrom),
                                        Math.min(mappedTo, tr.doc.content.size),
                                        (node, pos) => {
                                            if (!node.isText) return true;
                                            const existingInsert = node.marks.find(
                                                (m) => m.type.name === 'suggestionInsert',
                                            );
                                            if (!existingInsert) {
                                                const start = Math.max(pos, mappedFrom);
                                                const end = Math.min(pos + node.nodeSize, mappedTo);
                                                if (end > start) {
                                                    tr.addMark(start, end, insertMark);
                                                    touched = true;
                                                }
                                            }
                                            return false;
                                        },
                                    );
                                }
                            }

                            // 2. Preserve deleted original text as suggestionDelete.
                            if (deletedEnd > deletedStart) {
                                const preservedNodes: PmNode[] = [];
                                docBeforeStep.nodesBetween(deletedStart, deletedEnd, (node, pos) => {
                                    if (!node.isText || !node.text) return true;
                                    const startOffset = Math.max(0, deletedStart - pos);
                                    const endOffset = Math.min(node.text.length, deletedEnd - pos);
                                    const sliceText = node.text.slice(startOffset, endOffset);
                                    if (!sliceText) return false;

                                    const ownInsertMark = node.marks.find(
                                        (m) =>
                                            m.type.name === 'suggestionInsert' &&
                                            Number(m.attrs.author_id) === actor.id,
                                    );
                                    if (ownInsertMark) {
                                        // Allow deleting user's own uncommitted/pending suggestionInsert text.
                                        return false;
                                    }

                                    const alreadyDeleted = node.marks.some((m) => m.type.name === 'suggestionDelete');
                                    const marks: PmMark[] = alreadyDeleted
                                        ? [...node.marks]
                                        : [
                                              ...node.marks.filter((m) => m.type.name !== 'suggestionInsert'),
                                              deleteMarkType.create({
                                                  suggestion_id: suggestionId,
                                                  author_id: actor.id,
                                                  author_name: actor.name,
                                                  created_at: nowIso,
                                              }),
                                          ];
                                    preservedNodes.push(newState.schema.text(sliceText, marks));
                                    return false;
                                });

                                if (preservedNodes.length > 0) {
                                    const insertAt = Math.max(
                                        0,
                                        Math.min(mapFromStepEnd(deletedStart, -1), tr.doc.content.size),
                                    );
                                    tr.insert(insertAt, preservedNodes);
                                    const preservedLen = preservedNodes.reduce((sum, n) => sum + n.nodeSize, 0);
                                    // Place selection after the restored deletion when replacing with text,
                                    // or right before the deletion on pure backspace/delete.
                                    if (insertedSize === 0) {
                                        const caretPos = Math.max(0, Math.min(insertAt, tr.doc.content.size));
                                        tr.setSelection(TextSelection.near(tr.doc.resolve(caretPos)));
                                    } else {
                                        const caretPos = Math.max(
                                            0,
                                            Math.min(insertAt + preservedLen + insertedSize, tr.doc.content.size),
                                        );
                                        tr.setSelection(TextSelection.near(tr.doc.resolve(caretPos)));
                                    }
                                    touched = true;
                                }
                            }
                        }
                    }

                    return touched ? tr : null;
                },
            }),
        ];
    },
});

export function extractSuggestionsFromDoc(doc: TipTapDoc | null | undefined): SuggestionSummary[] {
    if (!doc || typeof doc !== 'object') return [];
    const byId = new Map<string, SuggestionSummary>();

    const walk = (node: unknown) => {
        if (!node || typeof node !== 'object') return;
        const rec = node as Record<string, unknown>;
        if (rec.type === 'text' && typeof rec.text === 'string' && Array.isArray(rec.marks)) {
            for (const rawMark of rec.marks) {
                if (!rawMark || typeof rawMark !== 'object') continue;
                const mark = rawMark as Record<string, unknown>;
                const mType = mark.type;
                if (mType !== 'suggestionInsert' && mType !== 'suggestionDelete') continue;
                const attrs = (mark.attrs && typeof mark.attrs === 'object' ? mark.attrs : {}) as Record<
                    string,
                    unknown
                >;
                const sid = typeof attrs.suggestion_id === 'string' ? attrs.suggestion_id.trim() : '';
                if (!sid) continue;
                const authorId = Number(attrs.author_id ?? 0);
                const authorName = typeof attrs.author_name === 'string' ? attrs.author_name : 'Member';
                const createdAt = typeof attrs.created_at === 'string' ? attrs.created_at : '';

                const existing = byId.get(sid) ?? {
                    suggestion_id: sid,
                    author_id: Number.isFinite(authorId) ? authorId : 0,
                    author_name: authorName,
                    created_at: createdAt,
                    inserted_text: '',
                    deleted_text: '',
                    kind: 'insert' as const,
                };
                if (mType === 'suggestionInsert') {
                    existing.inserted_text += rec.text;
                } else {
                    existing.deleted_text += rec.text;
                }
                existing.kind =
                    existing.inserted_text && existing.deleted_text
                        ? 'replace'
                        : existing.inserted_text
                          ? 'insert'
                          : 'delete';
                byId.set(sid, existing);
            }
        }
        if (Array.isArray(rec.content)) {
            for (const child of rec.content) walk(child);
        }
    };

    walk(doc);
    return Array.from(byId.values());
}

export function applySuggestionDecisionToDoc(
    doc: TipTapDoc,
    suggestionId: string,
    decision: 'accept' | 'reject',
): TipTapDoc {
    const transform = (node: unknown): unknown => {
        if (!node || typeof node !== 'object') return node;
        const rec = node as Record<string, unknown>;

        if (rec.type === 'text') {
            const marks = Array.isArray(rec.marks) ? (rec.marks as Array<Record<string, unknown>>) : [];
            const matches = (mType: string) =>
                marks.some(
                    (m) =>
                        m.type === mType &&
                        m.attrs &&
                        typeof m.attrs === 'object' &&
                        (m.attrs as Record<string, unknown>).suggestion_id === suggestionId,
                );
            if (decision === 'accept' && matches('suggestionDelete')) return null;
            if (decision === 'reject' && matches('suggestionInsert')) return null;

            const unwrapType = decision === 'accept' ? 'suggestionInsert' : 'suggestionDelete';
            const nextMarks = marks.filter(
                (m) =>
                    !(
                        m.type === unwrapType &&
                        m.attrs &&
                        typeof m.attrs === 'object' &&
                        (m.attrs as Record<string, unknown>).suggestion_id === suggestionId
                    ),
            );
            const next: Record<string, unknown> = { type: 'text', text: rec.text };
            if (nextMarks.length > 0) next.marks = nextMarks;
            return next;
        }

        const out: Record<string, unknown> = { ...rec };
        if (Array.isArray(rec.content)) {
            const rawChildren = rec.content.map(transform).filter((c) => c !== null);
            const merged: Array<Record<string, unknown>> = [];
            for (const item of rawChildren) {
                if (!item || typeof item !== 'object') continue;
                const child = item as Record<string, unknown>;
                const prev = merged[merged.length - 1];
                if (
                    child.type === 'text' &&
                    prev?.type === 'text' &&
                    JSON.stringify(prev.marks ?? []) === JSON.stringify(child.marks ?? [])
                ) {
                    const prevText = typeof prev.text === 'string' ? prev.text : '';
                    const childText = typeof child.text === 'string' ? child.text : '';
                    prev.text = `${prevText}${childText}`;
                } else {
                    merged.push({ ...child });
                }
            }
            if (merged.length === 0 && rec.type === 'doc') {
                out.content = [{ type: 'paragraph' }];
            } else if (merged.length === 0) {
                // A block the decision emptied goes with it; table cells stay so rows keep their shape.
                if (rec.content.length > 0 && rec.type !== 'tableCell' && rec.type !== 'tableHeader') return null;
                delete out.content;
            } else {
                out.content = merged;
            }
        }
        return out;
    };

    return (transform(doc) as TipTapDoc) ?? { type: 'doc', content: [{ type: 'paragraph' }] };
}
