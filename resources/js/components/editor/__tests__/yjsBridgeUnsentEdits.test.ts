import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import * as Y from 'yjs';
import {
    base64ToBytes,
    bytesToBase64,
    createYjsCollabBridge,
    type YjsBridgeOptions,
} from '@/components/editor/collab/yjsBridge';
import { resumeUnsentEdits } from '@/components/editor/collab/unsentEditsDelivery';

const socket = vi.hoisted(() => ({
    configured: false,
    onChange: null as ((status: string) => void) | null,
}));
vi.mock('@laravel/echo-react', () => {
    const channel = { listen: () => channel, stopListening: () => channel };
    return {
        echoIsConfigured: () => socket.configured,
        echo: () => ({
            private: () => channel,
            connector: {
                onConnectionChange: (callback: (status: string) => void) => {
                    socket.onChange = callback;
                    return () => {};
                },
            },
        }),
    };
});

/** Stands in for the browser database, which this test environment does not have. */
const device = vi.hoisted(() => new Map<string, { key: string; userId: number }>());
vi.mock('@/components/editor/collab/unsentEditsStore', () => ({
    saveUnsentEdits: async (edits: { key: string; userId: number }) => Boolean(device.set(edits.key, edits)),
    removeUnsentEdits: async (keys: Iterable<string>) => {
        for (const key of keys) device.delete(key);
    },
    loadUnsentEdits: async (userId: number) => [...device.values()].filter((edits) => edits.userId === userId),
    markUnsent: () => {},
    hasUnsentEdits: () => device.size > 0,
    allowUnsentEdits: () => {},
}));

const json = (body: unknown, status = 200) =>
    new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });

const addParagraph = (doc: Y.Doc, value: string) => {
    doc.transact(() => {
        const p = new Y.XmlElement('paragraph');
        p.insert(0, [new Y.XmlText(value)]);
        doc.getXmlFragment('prosemirror').push([p]);
    });
};
const paragraphsOf = (doc: Y.Doc) =>
    doc
        .getXmlFragment('prosemirror')
        .toArray()
        .map((node) => ((node as Y.XmlElement).get(0) as Y.XmlText).toJSON());
/** What a full save does on the server: same page, unrelated Yjs history. */
const replacePage = (server: { doc: Y.Doc }, paragraphs: string[]) => {
    server.doc = new Y.Doc();
    for (const value of paragraphs) addParagraph(server.doc, value);
};
const contentOf = (doc: Y.Doc) => doc.getXmlFragment('prosemirror').toJSON();

/** A collab server whose delta endpoint can go offline or reject updates. */
function stubServer(rejectWith: number | null = null) {
    const server = { doc: new Y.Doc(), online: true, rejectWith, holdDeltas: null as Promise<void> | null };
    addParagraph(server.doc, 'Initial');
    vi.stubGlobal(
        'fetch',
        vi.fn(async (url: string, init?: RequestInit) => {
            if (String(url).endsWith('/collab/state')) {
                return json({ state_b64: bytesToBase64(Y.encodeStateAsUpdate(server.doc)), content_version: 1 });
            }
            if (!String(url).endsWith('/collab/delta')) return json({});
            await server.holdDeltas;
            if (!server.online) throw new TypeError('Failed to fetch');
            if (server.rejectWith) return json({ message: 'Rejected' }, server.rejectWith);
            const { update_b64 } = JSON.parse(init?.body as string) as { update_b64: string };
            const candidate = new Y.Doc();
            Y.applyUpdate(candidate, Y.encodeStateAsUpdate(server.doc));
            Y.applyUpdate(candidate, base64ToBytes(update_b64));
            if (candidate.store.pendingStructs || candidate.store.pendingDs) {
                return json({ resync_required: true }, 409);
            }
            server.doc = candidate;
            return json({ content_version: 2 });
        }),
    );
    return server;
}

let nextPageId = 900;
const openBridge = (options: Partial<YjsBridgeOptions> = {}) =>
    createYjsCollabBridge({
        pageId: nextPageId++,
        user: { id: 7, name: 'Linh', avatarUrl: null },
        flushDelayMs: 5,
        onPluginsChange: () => {},
        ...options,
    });

describe('Realtime bridge unsent edits', () => {
    afterEach(() => {
        vi.unstubAllGlobals();
        device.clear();
        socket.configured = false;
    });

    it('reports edits as unsent until the server accepts them', async () => {
        const server = stubServer();
        const onUnsentChange = vi.fn();
        const bridge = await openBridge({ onUnsentChange });
        server.online = false;

        addParagraph(bridge.ydoc, 'Offline text');
        await bridge.flushNow();
        expect(bridge.hasUnsent()).toBe(true);
        expect(bridge.getStatus()).toBe('offline');
        expect(onUnsentChange.mock.calls).toEqual([[true]]);

        server.online = true;
        await bridge.flushNow();
        expect(bridge.hasUnsent()).toBe(false);
        expect(onUnsentChange.mock.calls).toEqual([[true], [false]]);
        expect(contentOf(server.doc)).toContain('Offline text');
        bridge.destroy();
    });

    it('gathers edits made during a request into one later request, unless asked to send everything', async () => {
        const server = stubServer();
        const bridge = await openBridge({ flushDelayMs: 60 });
        const deltaCount = () =>
            vi.mocked(fetch).mock.calls.filter(([url]) => (url as string).endsWith('/collab/delta')).length;
        let release = () => {};
        server.holdDeltas = new Promise((resolve) => (release = resolve));

        addParagraph(bridge.ydoc, 'One');
        await vi.waitFor(() => expect(deltaCount()).toBe(1));
        addParagraph(bridge.ydoc, 'Two');
        addParagraph(bridge.ydoc, 'Three');
        release();
        await vi.waitFor(() => expect(contentOf(server.doc)).toContain('One'));
        expect(deltaCount()).toBe(1);
        await vi.waitFor(() => expect(bridge.hasUnsent()).toBe(false));
        expect(deltaCount()).toBe(2);
        expect(contentOf(server.doc)).toContain('Three');

        server.holdDeltas = new Promise((resolve) => (release = resolve));
        addParagraph(bridge.ydoc, 'Four');
        await vi.waitFor(() => expect(deltaCount()).toBe(3));
        addParagraph(bridge.ydoc, 'Five');
        const saved = bridge.flushNow();
        release();
        await saved;
        expect(bridge.hasUnsent()).toBe(false);
        expect(contentOf(server.doc)).toContain('Five');
        bridge.destroy();
    });

    it('delivers edits after the page closes offline', async () => {
        const server = stubServer();
        const bridge = await openBridge();
        server.online = false;
        addParagraph(bridge.ydoc, 'Left behind');
        await bridge.flushNow();
        bridge.destroy();

        server.online = true;
        await vi.waitFor(() => expect(contentOf(server.doc)).toContain('Left behind'), { timeout: 3000 });
        expect(contentOf(server.doc).match(/Left behind/g)).toHaveLength(1);
    });

    it('restores kept edits when the same page is reopened', async () => {
        const server = stubServer();
        const pageId = nextPageId++;
        const first = await openBridge({ pageId });
        server.online = false;
        addParagraph(first.ydoc, 'Kept text');
        first.destroy();

        const second = await openBridge({ pageId });
        expect(contentOf(second.ydoc)).toContain('Kept text');
        expect(second.hasUnsent()).toBe(true);

        server.online = true;
        await second.flushNow();
        expect(contentOf(server.doc).match(/Kept text/g)).toHaveLength(1);
        second.destroy();
    });

    it('keeps queued and in-flight edits through a resync', async () => {
        const server = stubServer();
        const bridge = await openBridge();
        let release = () => {};
        server.holdDeltas = new Promise((resolve) => (release = resolve));

        addParagraph(bridge.ydoc, 'In flight');
        const sending = bridge.flushNow();
        addParagraph(bridge.ydoc, 'Queued');
        await bridge.resync();
        expect(contentOf(bridge.ydoc)).toContain('In flight');
        expect(contentOf(bridge.ydoc)).toContain('Queued');

        release();
        await sending;
        await bridge.flushNow();
        expect(bridge.hasUnsent()).toBe(false);
        expect(contentOf(server.doc)).toBe(contentOf(bridge.ydoc));
        bridge.destroy();
    });

    it('merges edits onto a page that was replaced in the meantime', async () => {
        const server = stubServer();
        addParagraph(server.doc, 'Shared');
        const bridge = await openBridge();
        addParagraph(bridge.ydoc, 'Mine');

        replacePage(server, ['Initial', 'Shared', 'Theirs']);
        await bridge.flushNow();

        expect(paragraphsOf(server.doc)).toEqual(['Initial', 'Shared', 'Theirs', 'Mine']);
        expect(contentOf(bridge.ydoc)).toBe(contentOf(server.doc));
        expect(bridge.hasUnsent()).toBe(false);
        bridge.destroy();
    });

    it('delivers edits of a closed page that was replaced in the meantime', async () => {
        const server = stubServer();
        const bridge = await openBridge();
        addParagraph(bridge.ydoc, 'Mine');
        replacePage(server, ['Initial', 'Theirs']);
        bridge.destroy();

        await vi.waitFor(() => expect(paragraphsOf(server.doc)).toEqual(['Initial', 'Theirs', 'Mine']), {
            timeout: 3000,
        });
        await vi.waitFor(() => expect(device.size).toBe(0));
    });

    it('keeps offline edits on the device until they are sent', async () => {
        const server = stubServer();
        const bridge = await openBridge();
        server.online = false;
        addParagraph(bridge.ydoc, 'Offline text');
        await bridge.flushNow();
        expect(device.size).toBe(1);

        server.online = true;
        await bridge.flushNow();
        expect(device.size).toBe(0);
        bridge.destroy();
    });

    it('sends edits that an earlier visit left on the device', async () => {
        const server = stubServer();
        const base = Y.encodeStateAsUpdate(server.doc);
        const local = new Y.Doc();
        Y.applyUpdate(local, base);
        addParagraph(local, 'Before the crash');
        const left = (pageId: number) => ({
            key: `7:${pageId}`,
            userId: 7,
            stateEndpoint: `/docs/${pageId}/collab/state`,
            deltaEndpoint: `/docs/${pageId}/collab/delta`,
            base,
            update: Y.encodeStateAsUpdate(local, Y.encodeStateVectorFromUpdate(base)),
        });

        const pageId = nextPageId++;
        device.set(`7:${pageId}`, left(pageId));
        const bridge = await openBridge({ pageId });
        expect(paragraphsOf(bridge.ydoc)).toEqual(['Initial', 'Before the crash']);
        await bridge.flushNow();
        expect(paragraphsOf(server.doc)).toEqual(['Initial', 'Before the crash']);
        expect(device.size).toBe(0);
        bridge.destroy();

        const closedPage = nextPageId++;
        device.set(`7:${closedPage}`, left(closedPage));
        await resumeUnsentEdits(8, null, vi.fn());
        expect(device.size).toBe(1);
        await resumeUnsentEdits(7, null, vi.fn());
        await vi.waitFor(() => expect(device.size).toBe(0));
    });

    it('loads what was missed after the socket reconnects', async () => {
        socket.configured = true;
        const server = stubServer();
        const onPluginsChange = vi.fn();
        const bridge = await openBridge({ onPluginsChange });
        addParagraph(server.doc, 'Missed');

        socket.onChange?.('reconnecting');
        socket.onChange?.('connected');
        await vi.waitFor(() => expect(paragraphsOf(bridge.ydoc)).toEqual(['Initial', 'Missed']));
        expect(onPluginsChange).not.toHaveBeenCalled();
        bridge.destroy();
    });

    it('keeps typing that continues while a suggestion is being saved', async () => {
        const server = stubServer();
        const bridge = await openBridge({ readOnly: true });
        addParagraph(bridge.ydoc, 'Suggested');
        expect(bridge.hasLocalOnlyEdits()).toBe(true);
        const sent = bridge.captureSent();
        addParagraph(bridge.ydoc, 'Typed later');

        replacePage(server, ['Initial', 'Suggested']);
        await bridge.acknowledgeSent(sent);

        expect(paragraphsOf(bridge.ydoc)).toEqual(['Initial', 'Suggested', 'Typed later']);
        expect(bridge.hasLocalOnlyEdits()).toBe(true);
        bridge.destroy();
    });

    it('says so when the server refuses edits from a closed page', async () => {
        stubServer(403);
        const onUnsentDropped = vi.fn();
        const bridge = await openBridge({ onUnsentDropped });
        addParagraph(bridge.ydoc, 'Refused');
        bridge.destroy();

        await vi.waitFor(() => expect(onUnsentDropped).toHaveBeenCalledWith('Refused'));
    });
});
