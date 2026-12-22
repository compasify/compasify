import { describe, expect, it } from 'vite-plus/test';
import * as Y from 'yjs';
import { rebaseUnsent, sharesHistory, unsentText } from '@/components/editor/collab/mergeUnsentEdits';

const page = (...paragraphs: string[]) => {
    const doc = new Y.Doc();
    const blocks = paragraphs.map((value) => {
        const p = new Y.XmlElement('paragraph');
        p.insert(0, [new Y.XmlText(value)]);
        return p;
    });
    doc.getXmlFragment('prosemirror').push(blocks);
    return doc;
};
const paragraphsOf = (doc: Y.Doc) =>
    doc
        .getXmlFragment('prosemirror')
        .toArray()
        .map((node) => ((node as Y.XmlElement).get(0) as Y.XmlText).toJSON());

/** Edits `base` locally, then merges the edit onto an unrelated copy of the page. */
function merge(base: string[], edit: (fragment: Y.XmlFragment) => void, server: string[]) {
    const original = page(...base);
    const baseState = Y.encodeStateAsUpdate(original);
    const local = new Y.Doc();
    Y.applyUpdate(local, baseState);
    edit(local.getXmlFragment('prosemirror'));
    const unsent = { base: baseState, update: Y.encodeStateAsUpdate(local, Y.encodeStateVector(original)) };

    const target = page(...server);
    Y.applyUpdate(target, rebaseUnsent(unsent, Y.encodeStateAsUpdate(target)));
    expect(target.store.pendingStructs).toBeNull();
    return { result: paragraphsOf(target), unsent };
}
const typeInto = (fragment: Y.XmlFragment, index: number, value: string) => {
    const paragraph = fragment.get(index) as Y.XmlElement;
    const content = paragraph.get(0) as Y.XmlText;
    content.insert(content.length, value);
};

describe('Merging unsent edits onto a replaced page', () => {
    it('applies an edit to a block the server left alone', () => {
        const { result, unsent } = merge(['A', 'B', 'C'], (f) => typeInto(f, 1, '!'), ['A new', 'B', 'C', 'D']);
        expect(result).toEqual(['A new', 'B!', 'C', 'D']);
        expect(unsentText(unsent)).toBe('B!');
    });

    it('keeps both versions when both sides changed a block', () => {
        const { result } = merge(['A', 'B', 'C'], (f) => typeInto(f, 1, ' mine'), ['A', 'B theirs', 'C']);
        expect(result).toEqual(['A', 'B theirs', 'B mine', 'C']);
    });

    it('does not repeat an edit the server already has', () => {
        const { result } = merge(['A', 'B'], (f) => typeInto(f, 1, '!'), ['A', 'B!']);
        expect(result).toEqual(['A', 'B!']);
    });

    it('treats the editor and server encodings of the same text as equal', () => {
        const suggestion = { suggestion_id: 's-1', author_id: 5 };
        const editorPage = page('Text');
        const editorText = (editorPage.getXmlFragment('prosemirror').get(0) as Y.XmlElement).get(0) as Y.XmlText;
        editorText.insert(4, ' new', { 'suggestionInsert--AbCdEf12': suggestion });
        const base = Y.encodeStateAsUpdate(editorPage);
        const before = Y.encodeStateVector(editorPage);
        editorText.insert(8, ' more', { 'suggestionInsert--AbCdEf12': suggestion });
        const update = Y.encodeStateAsUpdate(editorPage, before);

        const serverPage = page('Text');
        const paragraph = serverPage.getXmlFragment('prosemirror').get(0) as Y.XmlElement;
        const marked = new Y.XmlText();
        marked.insert(0, ' new', { suggestionInsert: { author_id: 5, suggestion_id: 's-1', created_at: null } });
        paragraph.insert(1, [marked]);

        Y.applyUpdate(serverPage, rebaseUnsent({ base, update }, Y.encodeStateAsUpdate(serverPage)));
        const merged = serverPage.getXmlFragment('prosemirror');
        expect(merged.length).toBe(1);
        expect(merged.toJSON()).toContain(' new more');
    });

    it('deletes only blocks the server left alone', () => {
        const removeTwo = (f: Y.XmlFragment) => f.delete(1, 1);
        expect(merge(['A', 'B', 'C'], removeTwo, ['A', 'B', 'C', 'D']).result).toEqual(['A', 'C', 'D']);
        expect(merge(['A', 'B', 'C'], removeTwo, ['A', 'B theirs', 'C']).result).toEqual(['A', 'B theirs', 'C']);
    });

    it('recognises states of the same document', () => {
        const original = page('A');
        const state = Y.encodeStateAsUpdate(original);
        const copy = new Y.Doc();
        Y.applyUpdate(copy, state);
        typeInto(copy.getXmlFragment('prosemirror'), 0, '!');

        expect(sharesHistory(state, Y.encodeStateAsUpdate(copy))).toBe(true);
        expect(sharesHistory(state, Y.encodeStateAsUpdate(page('A')))).toBe(false);
    });
});
