import { describe, expect, it } from 'vite-plus/test';
import {
    applySuggestionDecisionToDoc,
    extractSuggestionsFromDoc,
} from '@/components/editor/extensions/SuggestionMarks';
import { suggestRewrite } from '@/lib/aiSuggestion';
import { markdownToTipTap, tipTapToMarkdown } from '@/lib/markdownAst';
import type { TipTapDoc } from '@/types/docs';

const author = { author_id: 7, author_name: 'AI', created_at: '2026-01-01T00:00:00Z' };

function propose(before: string, after: string): TipTapDoc {
    let n = 0;
    return suggestRewrite(markdownToTipTap(before), markdownToTipTap(after), author, () => `sug-test-${++n}`);
}

function decide(doc: TipTapDoc, decision: 'accept' | 'reject'): string {
    const result = extractSuggestionsFromDoc(doc).reduce(
        (next, item) => applySuggestionDecisionToDoc(next, item.suggestion_id, decision),
        doc,
    );
    return tipTapToMarkdown(result).trim();
}

describe('suggestRewrite', () => {
    const cases: [string, string, string][] = [
        ['changes words', 'The team ship on Monday.', 'The team ships on Friday.'],
        ['adds a block', '# Plan\n\nFirst step.', '# Plan\n\nWhy we do this.\n\nFirst step.'],
        ['removes a block', 'Keep this.\n\nDrop this.', 'Keep this.'],
        ['edits a list', '- one\n- two\n- three', '- one\n- 2\n- three\n- four'],
        ['changes block type', 'Summary\n\nBody text.', '## Summary\n\nBody text.'],
        ['changes formatting', 'This is important.', 'This is **important**.'],
    ];

    it.each(cases)('%s so that accepting gives the rewrite and rejecting the original', (_name, before, after) => {
        const doc = propose(before, after);

        expect(extractSuggestionsFromDoc(doc).length).toBeGreaterThan(0);
        expect(decide(doc, 'accept')).toBe(tipTapToMarkdown(markdownToTipTap(after)).trim());
        expect(decide(doc, 'reject')).toBe(tipTapToMarkdown(markdownToTipTap(before)).trim());
    });

    it('shows neighbouring changed words as one old phrase and one new phrase', () => {
        const doc = propose('We se ship on friday now.', 'We will release on friday now.');
        const [block] = (doc.content ?? []) as { content: { text: string; marks?: unknown[] }[] }[];
        const changed = block.content.filter((node) => node.marks?.length).map((node) => node.text);

        expect(changed).toEqual(['se ship', 'will release']);
    });

    it('keeps a word that only gained or lost the full stop after it', () => {
        const doc = propose('Tracked in PROJ-1 and not usable.', 'Tracked in PROJ-1.');
        const [block] = (doc.content ?? []) as { content: { text: string; marks?: unknown[] }[] }[];
        const changed = block.content.filter((node) => node.marks?.length).map((node) => node.text);

        expect(changed).toEqual([' and not usable']);
    });

    it('copies clean Markdown as last approved', () => {
        const doc = propose('Export is planned.', 'Export is done.');

        expect(tipTapToMarkdown(doc, { clean: true }).trim()).toBe('Export is planned.');
    });

    it('proposes nothing when the rewrite says the same', () => {
        expect(extractSuggestionsFromDoc(propose('Same text.\n\n- a', 'Same text.\n\n- a'))).toEqual([]);
    });

    it('keeps blocks a suggestion cannot express', () => {
        const doc = propose('Intro\n\n```js\nrun();\n```', 'Intro\n\nNo code now.');

        expect(decide(doc, 'accept')).toContain('run();');
    });
});
