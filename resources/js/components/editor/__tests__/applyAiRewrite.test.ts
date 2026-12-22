import type { Editor } from '@tiptap/react';
import { describe, expect, it, vi } from 'vite-plus/test';
import { applyAiRewrite } from '../EditorAssistControls';

describe('applyAiRewrite', () => {
    it('does not call AI while suggestions are waiting for a decision', async () => {
        const fetchSpy = vi.spyOn(globalThis, 'fetch');
        const editor = {
            state: { selection: { from: 1, to: 1, empty: true } },
            getJSON: () => ({
                type: 'doc',
                content: [
                    {
                        type: 'paragraph',
                        content: [
                            {
                                type: 'text',
                                text: 'done',
                                marks: [{ type: 'suggestionInsert', attrs: { suggestion_id: 'sug_1' } }],
                            },
                        ],
                    },
                ],
            }),
        } as unknown as Editor;

        const outcome = await applyAiRewrite({ editor, t: (key) => key, action: 'fix_spelling' });

        expect(outcome).toBe('failed');
        expect(fetchSpy).not.toHaveBeenCalled();
        fetchSpy.mockRestore();
    });
});
