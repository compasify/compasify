import { Schema } from '@tiptap/pm/model';
import { describe, expect, it } from 'vite-plus/test';
import { caretAfterReplace } from '@/components/editor/collab/caretAfterReplace';

const schema = new Schema({
    nodes: { doc: { content: 'paragraph+' }, paragraph: { content: 'text*' }, text: {} },
});
const doc = (...paragraphs: string[]) =>
    schema.node(
        'doc',
        null,
        paragraphs.map((value) => schema.node('paragraph', null, value ? [schema.text(value)] : [])),
    );

describe('Caret after the page is replaced', () => {
    it('stays put when nothing or only later text changed', () => {
        expect(caretAfterReplace(doc('One', 'Two'), doc('One', 'Two'), 4)).toBe(4);
        expect(caretAfterReplace(doc('One', 'Two'), doc('One', 'Two and more'), 2)).toBe(2);
    });

    it('follows its text when something above changed', () => {
        // The end of "Two" moves by the size of the new paragraph.
        expect(caretAfterReplace(doc('One', 'Two'), doc('New', 'One', 'Two'), 9)).toBe(14);
    });

    it('stays inside a shorter page', () => {
        const shorter = doc('A');
        expect(caretAfterReplace(doc('One', 'Two'), shorter, 7)).toBeLessThanOrEqual(shorter.content.size);
    });
});
