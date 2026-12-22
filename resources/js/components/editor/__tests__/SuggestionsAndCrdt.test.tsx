import { EditorState, Plugin, TextSelection } from '@tiptap/pm/state';
import { getSchema } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { ySyncPluginKey, yUndoPluginKey } from 'y-prosemirror';
import * as Y from 'yjs';
import { PresenceSyncBar } from '@/components/docs/PresenceSyncBar';
import { PublicDocRenderer } from '@/components/docs/PublicDocRenderer';
import { SuggestionReviewBar } from '@/components/docs/SuggestionReviewBar';
import {
    base64ToBytes,
    bytesToBase64,
    createYjsCollabBridge,
    pickCollabUserColor,
} from '@/components/editor/collab/yjsBridge';
import {
    applySuggestionDecisionToDoc,
    extractSuggestionsFromDoc,
    SuggestingModeExtension,
    SuggestionDeleteMark,
    SuggestionInsertMark,
} from '@/components/editor/extensions/SuggestionMarks';
import { TipTapRenderer } from '@/components/editor/TipTapEditor';
import { TooltipProvider } from '@/components/ui/tooltip';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, className }: { href: string; children: ReactNode; className?: string }) => (
        <a href={href} className={className}>
            {children}
        </a>
    ),
}));

vi.mock('@laravel/echo-react', () => ({
    echoIsConfigured: () => false,
    echo: vi.fn(),
    useEcho: vi.fn(),
    useEchoPresence: () => ({ channel: () => null }),
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        locale: 'en',
        t: (key: string, params?: Record<string, unknown>) => (params ? `${key}:${JSON.stringify(params)}` : key),
    }),
}));

describe('Suggesting Mode & CRDT Collab', () => {
    it('extracts and applies accept/reject replacement decisions cleanly', () => {
        const doc = {
            type: 'doc',
            content: [
                {
                    type: 'paragraph',
                    content: [
                        { type: 'text', text: 'Deploy to ' },
                        {
                            type: 'text',
                            text: 'Heroku',
                            marks: [
                                {
                                    type: 'suggestionDelete',
                                    attrs: {
                                        suggestion_id: 'sug-101',
                                        author_id: 5,
                                        author_name: 'Alice',
                                        created_at: '2026-12-16T00:00:00Z',
                                    },
                                },
                            ],
                        },
                        {
                            type: 'text',
                            text: 'Kubernetes',
                            marks: [
                                {
                                    type: 'suggestionInsert',
                                    attrs: {
                                        suggestion_id: 'sug-101',
                                        author_id: 5,
                                        author_name: 'Alice',
                                        created_at: '2026-12-16T00:00:00Z',
                                    },
                                },
                            ],
                        },
                        { type: 'text', text: ' today.' },
                    ],
                },
            ],
        };

        const summaries = extractSuggestionsFromDoc(doc);
        expect(summaries).toHaveLength(1);
        expect(summaries[0]).toMatchObject({
            suggestion_id: 'sug-101',
            author_id: 5,
            author_name: 'Alice',
            kind: 'replace',
            deleted_text: 'Heroku',
            inserted_text: 'Kubernetes',
        });

        type TestDoc = { content?: Array<{ content?: Array<{ text?: string; marks?: unknown[] }> }> };
        const accepted = applySuggestionDecisionToDoc(doc, 'sug-101', 'accept') as TestDoc;
        expect(accepted.content?.[0]?.content?.[0]?.text).toBe('Deploy to Kubernetes today.');
        expect(accepted.content?.[0]?.content?.[0]?.marks).toBeUndefined();

        const rejected = applySuggestionDecisionToDoc(doc, 'sug-101', 'reject') as TestDoc;
        expect(rejected.content?.[0]?.content?.[0]?.text).toBe('Deploy to Heroku today.');
        expect(rejected.content?.[0]?.content?.[0]?.marks).toBeUndefined();
    });

    it('wraps insertions and preserves deletions in ProseMirror SuggestingModeExtension', () => {
        const schema = getSchema([StarterKit, SuggestionInsertMark, SuggestionDeleteMark]);
        const ext = SuggestingModeExtension.configure({
            isSuggesting: () => true,
            getActor: () => ({ id: 42, name: 'Commenter Bob' }),
        });
        const plugins =
            ext.config.addProseMirrorPlugins?.call({
                name: ext.name,
                options: ext.options,
                storage: {},
                editor: {} as never,
                type: null,
                parent: undefined,
            }) ?? [];

        const initialDoc = schema.node('doc', null, [schema.node('paragraph', null, [schema.text('Hello world')])]);
        let state = EditorState.create({ schema, doc: initialDoc, plugins });

        // Replace "world" (positions 7..12) with "team"
        const tr = state.tr.insertText('team', 7, 12);
        state = state.apply(tr);

        const json = state.doc.toJSON() as Record<string, unknown>;
        const extracted = extractSuggestionsFromDoc(json);
        expect(extracted).toHaveLength(1);
        expect(extracted[0]?.author_id).toBe(42);
        expect(extracted[0]?.deleted_text).toBe('world');
        expect(extracted[0]?.inserted_text).toBe('team');
        expect(extracted[0]?.kind).toBe('replace');

        // Verify TextSelection stays valid after transaction
        expect(state.selection instanceof TextSelection).toBe(true);
    });

    it('renders SuggestionReviewBar modes by permission, PresenceSyncBar collab pill, and safe PublicDocRenderer output', () => {
        const suggestions = [
            {
                suggestion_id: 'sug-1',
                author_id: 2,
                author_name: 'Reviewer',
                created_at: '2026-12-16T00:00:00Z',
                inserted_text: 'new',
                deleted_text: 'old',
                kind: 'replace' as const,
            },
        ];

        const editorBarHtml = renderToStaticMarkup(
            <TooltipProvider>
                <SuggestionReviewBar
                    pageId={10}
                    mode="editing"
                    onModeChange={vi.fn()}
                    canEdit={true}
                    canSuggest={true}
                    suggestions={suggestions}
                />
            </TooltipProvider>,
        );
        expect(editorBarHtml).toContain('data-testid="doc-mode-editing"');
        expect(editorBarHtml).toContain('data-testid="doc-mode-suggesting"');
        expect(editorBarHtml).toContain('data-testid="doc-mode-viewing"');
        expect(editorBarHtml).toContain('data-testid="suggestions-popover-trigger"');

        const commenterBarHtml = renderToStaticMarkup(
            <TooltipProvider>
                <SuggestionReviewBar
                    pageId={10}
                    mode="suggesting"
                    onModeChange={vi.fn()}
                    canEdit={false}
                    canSuggest={true}
                    suggestions={suggestions}
                />
            </TooltipProvider>,
        );
        expect(commenterBarHtml).not.toContain('data-testid="doc-mode-editing"');
        expect(commenterBarHtml).toContain('data-testid="doc-mode-suggesting"');
        expect(commenterBarHtml).toContain('data-testid="doc-mode-viewing"');

        const lockedBarHtml = renderToStaticMarkup(
            <TooltipProvider>
                <SuggestionReviewBar
                    pageId={10}
                    mode="viewing"
                    onModeChange={vi.fn()}
                    canEdit={true}
                    canSuggest={true}
                    isLocked={true}
                    suggestions={[]}
                />
            </TooltipProvider>,
        );
        expect(lockedBarHtml).not.toContain('data-testid="doc-mode-editing"');
        expect(lockedBarHtml).not.toContain('data-testid="doc-mode-suggesting"');

        const presenceHtml = renderToStaticMarkup(
            <TooltipProvider>
                <PresenceSyncBar
                    pageId={10}
                    status="saved"
                    currentUserId={1}
                    collabStatus="connected"
                    editorMode="suggesting"
                    pendingSuggestionsCount={3}
                />
            </TooltipProvider>,
        );
        expect(presenceHtml).toContain('data-testid="doc-collab-status"');
        expect(presenceHtml).toContain('data-collab-status="connected"');
        expect(presenceHtml).toContain('data-testid="doc-suggesting-pill"');
        expect(presenceHtml).toContain('(3)');

        const sugDoc = {
            type: 'doc',
            content: [
                {
                    type: 'paragraph',
                    content: [
                        { type: 'text', text: 'Keep ' },
                        { type: 'text', text: 'RemovedSecret', marks: [{ type: 'suggestionDelete' }] },
                        { type: 'text', text: 'AcceptedText', marks: [{ type: 'suggestionInsert' }] },
                    ],
                },
            ],
        };
        const internalHtml = renderToStaticMarkup(
            <TooltipProvider>
                <TipTapRenderer doc={sugDoc} />
            </TooltipProvider>,
        );
        expect(internalHtml).toContain('data-suggestion-delete="true"');
        expect(internalHtml).toContain('data-suggestion-insert="true"');

        const publicHtml = renderToStaticMarkup(<PublicDocRenderer doc={sugDoc} />);
        expect(publicHtml).toContain('AcceptedText');
        expect(publicHtml).not.toContain('RemovedSecret');
    });

    it('round-trips base64 Yjs updates and converges two Y.Docs cleanly', () => {
        expect(pickCollabUserColor(1)).toMatch(/^#[0-9a-f]{6}$/i);

        const doc1 = new Y.Doc();
        const doc2 = new Y.Doc();
        doc1.getText('shared').insert(0, 'Hello ');
        doc2.getText('shared').insert(0, 'CRDT');

        const u1 = bytesToBase64(Y.encodeStateAsUpdate(doc1));
        const u2 = bytesToBase64(Y.encodeStateAsUpdate(doc2));
        Y.applyUpdate(doc1, base64ToBytes(u2));
        Y.applyUpdate(doc2, base64ToBytes(u1));

        expect(doc1.getText('shared').toJSON()).toBe(doc2.getText('shared').toJSON());
        expect(doc1.getText('shared').toJSON()).toContain('Hello ');
        expect(doc1.getText('shared').toJSON()).toContain('CRDT');
    });

    it('applyFullSnapshot / resync() / reset: true with onPluginsChange does not duplicate content and converges subsequent edits cleanly', async () => {
        const makeDoc = (paragraphs: string[]): Y.Doc => {
            const doc = new Y.Doc();
            const frag = doc.getXmlFragment('prosemirror');
            doc.transact(() => {
                for (const text of paragraphs) {
                    const p = new Y.XmlElement('paragraph');
                    p.insert(0, [new Y.XmlText(text)]);
                    frag.push([p]);
                }
            });
            return doc;
        };

        const initialDoc = makeDoc(['Initial paragraph']);
        const initialSnap = Y.encodeStateAsUpdate(initialDoc);
        const resetSnap = Y.encodeStateAsUpdate(makeDoc(['Initial paragraph', 'Restored paragraph']));

        const advancedServerDoc = new Y.Doc();
        Y.applyUpdate(advancedServerDoc, initialSnap);
        advancedServerDoc.transact(() => {
            const p = new Y.XmlElement('paragraph');
            p.insert(0, [new Y.XmlText('Server addition')]);
            advancedServerDoc.getXmlFragment('prosemirror').push([p]);
        });
        const advancedSnap = Y.encodeStateAsUpdate(advancedServerDoc);

        for (const [label, nextSnap, expectedSecond] of [
            ['fresh-reset', resetSnap, 'Restored paragraph'],
            ['same-doc-resync', advancedSnap, 'Server addition'],
        ] as const) {
            let callCount = 0;
            const fetchSpy = vi.fn().mockImplementation(async (url: string) => {
                if (String(url).includes('/collab/state')) {
                    callCount += 1;
                    const snap = callCount === 1 ? initialSnap : nextSnap;
                    return new Response(
                        JSON.stringify({
                            state_b64: bytesToBase64(snap),
                            content_version: callCount,
                            mode: 'page',
                            read_only: false,
                        }),
                        { status: 200, headers: { 'Content-Type': 'application/json' } },
                    );
                }
                return new Response(JSON.stringify({ ok: true }), {
                    status: 200,
                    headers: { 'Content-Type': 'application/json' },
                });
            });
            vi.stubGlobal('fetch', fetchSpy);

            try {
                const pluginSnapshots: unknown[] = [];
                const bridge = await createYjsCollabBridge({
                    roomMode: 'page',
                    pageId: 42,
                    user: { id: 7, name: 'Critic', avatarUrl: null },
                    readOnly: false,
                    onPluginsChange: (nextPlugins) => {
                        pluginSnapshots.push(nextPlugins);
                    },
                });

                const before = bridge.ydoc.getXmlFragment('prosemirror').toJSON();
                expect(before, label).toContain('Initial paragraph');
                expect(before.match(/Initial paragraph/g)?.length ?? 0).toBe(1);

                await bridge.resync();

                const afterResync = bridge.ydoc.getXmlFragment('prosemirror').toJSON();
                expect(afterResync.match(/Initial paragraph/g)?.length ?? 0, label).toBe(1);
                expect(afterResync.match(new RegExp(expectedSecond, 'g'))?.length ?? 0, label).toBe(1);
                // Only a replaced document rebuilds the editor; otherwise cursor and undo history stay.
                expect(pluginSnapshots.length, label).toBe(label === 'fresh-reset' ? 1 : 0);

                bridge.ydoc.transact(() => {
                    const p = new Y.XmlElement('paragraph');
                    p.insert(0, [new Y.XmlText('Post-resync edit')]);
                    bridge.ydoc.getXmlFragment('prosemirror').push([p]);
                });

                const peerDoc = new Y.Doc();
                Y.applyUpdate(peerDoc, nextSnap);
                peerDoc.transact(() => {
                    const p = new Y.XmlElement('paragraph');
                    p.insert(0, [new Y.XmlText('Peer edit')]);
                    peerDoc.getXmlFragment('prosemirror').push([p]);
                });

                const bridgeState = Y.encodeStateAsUpdate(bridge.ydoc);
                const peerState = Y.encodeStateAsUpdate(peerDoc);
                Y.applyUpdate(peerDoc, bridgeState);
                Y.applyUpdate(bridge.ydoc, peerState);

                const mergedBridge = bridge.ydoc.getXmlFragment('prosemirror').toJSON();
                const mergedPeer = peerDoc.getXmlFragment('prosemirror').toJSON();
                expect(mergedBridge).toBe(mergedPeer);
                expect(mergedBridge.match(/Initial paragraph/g)?.length ?? 0).toBe(1);
                expect(mergedBridge.match(new RegExp(expectedSecond, 'g'))?.length ?? 0).toBe(1);
                expect(mergedBridge).toContain('Post-resync edit');
                expect(mergedBridge).toContain('Peer edit');

                bridge.destroy();
            } finally {
                vi.unstubAllGlobals();
            }
        }
    });

    it('applyFullSnapshot / resync() without onPluginsChange preserves existing content on same-doc resync', async () => {
        const initialDoc = new Y.Doc();
        initialDoc.transact(() => {
            const p = new Y.XmlElement('paragraph');
            p.insert(0, [new Y.XmlText('Initial paragraph')]);
            initialDoc.getXmlFragment('prosemirror').push([p]);
        });
        const initialSnap = Y.encodeStateAsUpdate(initialDoc);

        const advancedServerDoc = new Y.Doc();
        Y.applyUpdate(advancedServerDoc, initialSnap);
        advancedServerDoc.transact(() => {
            const p = new Y.XmlElement('paragraph');
            p.insert(0, [new Y.XmlText('Server addition')]);
            advancedServerDoc.getXmlFragment('prosemirror').push([p]);
        });
        const advancedSnap = Y.encodeStateAsUpdate(advancedServerDoc);

        let callCount = 0;
        const fetchSpy = vi.fn().mockImplementation(async (url: string) => {
            if (String(url).includes('/collab/state')) {
                callCount += 1;
                const snap = callCount === 1 ? initialSnap : advancedSnap;
                return new Response(
                    JSON.stringify({
                        state_b64: bytesToBase64(snap),
                        content_version: callCount,
                        mode: 'page',
                        read_only: false,
                    }),
                    { status: 200, headers: { 'Content-Type': 'application/json' } },
                );
            }
            return new Response(JSON.stringify({ ok: true }), {
                status: 200,
                headers: { 'Content-Type': 'application/json' },
            });
        });
        vi.stubGlobal('fetch', fetchSpy);

        try {
            const bridge = await createYjsCollabBridge({
                roomMode: 'page',
                pageId: 42,
                user: { id: 7, name: 'Critic', avatarUrl: null },
                readOnly: false,
            });
            await bridge.resync();
            const afterResync = bridge.ydoc.getXmlFragment('prosemirror').toJSON();
            expect(afterResync).toContain('Initial paragraph');
            expect(afterResync).toContain('Server addition');
            bridge.destroy();
        } finally {
            vi.unstubAllGlobals();
        }
    });

    it('keeps Yjs UndoManager alive across ProseMirror plugin view teardown and supports undo/redo', async () => {
        const fetchSpy = vi.fn().mockImplementation(async (url: string) => {
            if (String(url).includes('/collab/state')) {
                return new Response(
                    JSON.stringify({ state_b64: '', content_version: 1, mode: 'page', read_only: false }),
                    { status: 200, headers: { 'Content-Type': 'application/json' } },
                );
            }
            return new Response(JSON.stringify({ ok: true }), {
                status: 200,
                headers: { 'Content-Type': 'application/json' },
            });
        });
        vi.stubGlobal('fetch', fetchSpy);

        try {
            const bridge = await createYjsCollabBridge({
                roomMode: 'page',
                pageId: 99,
                user: { id: 1, name: 'Editor', avatarUrl: null },
                readOnly: false,
            });
            const schema = getSchema([StarterKit.configure({ undoRedo: false })]);
            const state = EditorState.create({ schema, plugins: bridge.plugins });
            const undoPlugin = state.plugins.find((p) => p.spec.key === yUndoPluginKey) ?? new Plugin({});
            const fakeView = { state } as never;
            const pluginView = undoPlugin.spec.view?.(fakeView);
            pluginView?.destroy?.();

            const undoState = yUndoPluginKey.getState(state) as { undoManager: Y.UndoManager };
            const mgr = undoState.undoManager;
            expect(mgr.trackedOrigins.has(mgr)).toBe(true);

            bridge.ydoc.transact((tr) => {
                tr.meta.set('addToHistory', true);
                const p = new Y.XmlElement('paragraph');
                p.insert(0, [new Y.XmlText('hello undo')]);
                bridge.fragment.push([p]);
            }, ySyncPluginKey);

            expect(mgr.undoStack.length).toBe(1);
            expect(bridge.undo(fakeView)).toBe(true);
            expect(bridge.fragment.toJSON()).toBe('');
            expect(mgr.redoStack.length).toBe(1);
            expect(bridge.redo(fakeView)).toBe(true);
            expect(bridge.fragment.toJSON()).toContain('hello undo');

            bridge.destroy();
            expect(mgr.trackedOrigins.has(mgr)).toBe(false);
        } finally {
            vi.unstubAllGlobals();
        }
    });
});
