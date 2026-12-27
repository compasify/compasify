import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { readFigFile } from '@open-pencil/core/io/formats/fig';
import { readPublishedLibraryRevision } from '@open-pencil/core/library';
import { DesignLibraries, libraryIdOf } from '../libraries';
import { DesignRoom } from '../room';
import type { Received, RoomServer } from '../roomTransport';
import { type InterfaceSession, openSession } from '../session';

vi.mock('@open-pencil/core/runtime-assets/install', () => ({}));

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

/** The server's queue of messages, as `docs_interface_rooms` keeps it. */
function queue() {
    let id = 0;
    let room = 'room-1';
    const said: (Received & { room: string; to?: string })[] = [];
    const say = (sender: string, kind: string, body = '', to?: string) =>
        said.push({ id: ++id, room, sender, kind, body, to });
    const server = (me: string, edits = true): RoomServer => ({
        join: async ({ fresh }) => {
            const here = said.filter((one) => one.room === room);
            const gone = new Set(here.filter(({ kind }) => kind === 'leave').map(({ sender }) => sender));
            let editors = here
                .filter(({ kind, body, sender }) => kind === 'join' && body === 'editor' && !gone.has(sender))
                .map(({ sender }) => sender);
            if (fresh) {
                say(me, 'replaced');
                room = `room-${id}`;
                editors = [];
            }
            say(me, 'join', edits ? 'editor' : '');
            return { room, after: id, version: 1, editors };
        },
        read: async (from, after) => ({
            is_behind: false,
            after: id,
            messages: said.filter(
                (one) => one.room === from && one.id > after && one.sender !== me && (!one.to || one.to === me),
            ),
        }),
        send: async (to, messages) => {
            for (const message of messages)
                said.push({ id: ++id, room: to, sender: me, kind: message.kind, body: message.body, to: message.to });
            return true;
        },
        leave: () => say(me, 'leave'),
    });
    return { server, said };
}

async function person(name: string, server: RoomServer, { editable = true, file = null as File | null } = {}) {
    const session = await openSession(file, { editable, userName: name, fonts: [] });
    const replaced = vi.fn();
    const room = new DesignRoom(
        session,
        {
            me: name,
            editable,
            user: { name, color: '#336699' },
            version: 1,
            isNew: false,
            isLive: () => false,
            onChange: () => undefined,
            onReplaced: replaced,
        },
        server,
    );
    return { session, room, replaced };
}
const names = ({ editor: { graph } }: InterfaceSession, page = 0) =>
    (graph.getPages()[page]?.childIds ?? [])
        .map((id) => graph.getNode(id)?.name)
        .sort((a, b) => (a ?? '').localeCompare(b ?? ''));
const show = ({ editor }: InterfaceSession, page = 0) => editor.switchPage(editor.graph.getPages()[page]!.id);
const settle = () => vi.advanceTimersByTimeAsync(9000);

test('people who open the same file see one another’s edits, and one of them saves', async () => {
    const { server } = queue();
    const writer = await openSession(null, { editable: true, userName: '', fonts: [] });
    writer.editor.createShape('FRAME', 0, 0, 100, 100, undefined, 'Screen');
    writer.editor.addPage('Second');
    await show(writer, 1);
    writer.editor.createShape('FRAME', 0, 0, 100, 100, undefined, 'Later screen');
    const file = new File([await writer.write('Design')], 'design.fig');

    const an = await person('An', server('An'), { file });
    await show(an.session);
    expect(await an.room.enter(false)).toBe('in');
    expect(an.room.isSaved).toBe(true);
    expect(an.room.writes).toBe(true);

    const binh = await person('Bình', server('Bình'), { file });
    await show(binh.session);
    await binh.room.enter(false);
    await settle();
    expect(names(binh.session)).toEqual(['Screen']);
    expect(binh.room.writes).toBe(false);
    expect(an.room.guests.value.map((guest) => guest.name)).toEqual(['Bình']);

    binh.session.editor.createShape('RECTANGLE', 10, 10, 20, 20, undefined, 'Button');
    await settle();
    expect(names(an.session)).toEqual(['Button', 'Screen']);
    expect(an.room.isSaved).toBe(false);

    an.room.saved(an.room.counts(), 2);
    await settle();
    expect(binh.room.isSaved).toBe(true);
    expect(binh.room.version).toBe(2);

    // Whoever is left takes over the saving.
    an.room.dispose();
    await settle();
    expect(binh.room.writes).toBe(true);
    expect(binh.room.guests.value).toEqual([]);

    // A page nobody has looked at yet is still in the file that person writes.
    const saved = new File([await binh.session.write('Design')], 'design.fig');
    const reader = await openSession(saved, { editable: true, userName: '', fonts: [] });
    await show(reader, 1);
    expect(names(reader, 1)).toEqual(['Later screen']);
    await show(reader);
    expect(names(reader)).toEqual(['Button', 'Screen']);
    await show(binh.session, 1);
    expect(names(binh.session, 1)).toEqual(['Later screen']);
    binh.room.dispose();
});

test('someone who may only look changes nothing for the others', async () => {
    const { server, said } = queue();
    const an = await person('An', server('An'));
    await an.room.enter(false);
    const guest = await person('Guest', server('Guest', false), { editable: false });
    await guest.room.enter(false);
    await settle();
    an.session.editor.createShape('FRAME', 0, 0, 100, 100, undefined, 'Screen');
    await settle();
    expect(names(guest.session)).toEqual(['Screen']);
    expect(guest.room.writes).toBe(false);
    expect(said.filter(({ sender, kind }) => sender === 'Guest' && /yjs|reply/.test(kind))).toEqual([]);
    an.room.dispose();
    guest.room.dispose();
});

test('replacing the design sends everyone to the new one', async () => {
    const { server } = queue();
    const an = await person('An', server('An'));
    await an.room.enter(false);
    const binh = await person('Bình', server('Bình'));
    await binh.room.enter(true);
    await settle();
    expect(an.replaced).toHaveBeenCalledOnce();
    expect(binh.room.writes).toBe(true);
    an.room.dispose();
    binh.room.dispose();
});

/** A component with a layer inside, and a copy of it. */
function addButton({ editor }: InterfaceSession) {
    const { graph } = editor;
    const button = graph.createNode('COMPONENT', editor.state.currentPageId, { name: 'Button', width: 80, height: 40 });
    graph.createNode('RECTANGLE', button.id, { name: 'Face', width: 40, height: 20 });
    return button.id;
}
const reopen = async (session: InterfaceSession) => {
    const reader = await openSession(new File([await session.write('Design')], 'design.fig'), {
        editable: true,
        userName: '',
        fonts: [],
    });
    await show(reader);
    return reader;
};

test('copies of components stay whole while people edit together', async () => {
    const { server } = queue();
    const writer = await openSession(null, { editable: true, userName: '', fonts: [] });
    const button = addButton(writer);
    writer.editor.createInstanceFromComponent(button, 200, 0);
    const file = new File([await writer.write('Design')], 'design.fig');

    const an = await person('An', server('An'), { file });
    await show(an.session);
    await an.room.enter(false);
    const own = an.session.editor.graph.getAllNodes();
    const source = [...own].find(({ type }) => type === 'COMPONENT')!;
    an.session.editor.createInstanceFromComponent(source.id, 400, 0);
    // The other opens what was saved after that.
    const later = new File([await an.session.write('Design')], 'design.fig');
    const binh = await person('Bình', server('Bình'), { file: later });
    await show(binh.session);
    await binh.room.enter(false);
    await settle();
    binh.session.editor.createShape('RECTANGLE', 10, 10, 20, 20, undefined, 'Box');
    await settle();
    for (const { session } of [an, binh]) {
        const reader = await reopen(session);
        expect(names(reader)).toEqual(['Box', 'Button', 'Button', 'Button']);
        const { graph } = reader.editor;
        const copies = [...graph.getAllNodes()].filter(({ type }) => type === 'INSTANCE');
        expect(copies.map(({ childIds }) => childIds.map((id) => graph.getNode(id)?.name))).toEqual([
            ['Face'],
            ['Face'],
        ]);
    }
    an.room.dispose();
    binh.room.dispose();
});

test('two people who each took the lead come together without breaking copies', async () => {
    const { server } = queue();
    const an = await person('An', server('An'));
    await an.room.enter(false);
    const button = addButton(an.session);
    an.session.editor.createInstanceFromComponent(button, 200, 0);
    an.room.saved(an.room.counts(), 1);
    const file = new File([await an.session.write('Design')], 'design.fig');

    // Bình is told of nobody, and starts a design of their own from the file.
    const own = server('Bình');
    const binh = await person(
        'Bình',
        { ...own, join: async (options) => ({ ...(await own.join(options))!, editors: [] }) },
        { file },
    );
    await show(binh.session);
    await binh.room.enter(false);
    expect(binh.room.writes).toBe(true);
    await settle();
    binh.session.editor.createShape('RECTANGLE', 10, 10, 20, 20, undefined, 'Box');
    await settle();
    for (const { session } of [an, binh]) expect(names(await reopen(session))).toEqual(['Box', 'Button', 'Button']);
    expect([an, binh].filter(({ room }) => room.writes)).toHaveLength(1);
    an.room.dispose();
    binh.room.dispose();
});

test.each([false, true])('a copy from a library stays whole when others join (both led: %s)', async (bothLed) => {
    const { server } = queue();
    const kit = await openSession(null, { editable: true, userName: '', fonts: [] });
    addButton(kit);
    await kit.libraries.publish(7, 'Kit');
    const published = new File([await kit.write('Kit')], 'kit.fig');

    const an = await person('An', server('An'));
    await an.room.enter(false);
    const libraries = new DesignLibraries(an.session.editor, async () =>
        readPublishedLibraryRevision(await readFigFile(published, { populate: 'none' })),
    );
    await libraries.enable(libraryIdOf(7));
    const revision = libraries.list()[0]!;
    libraries.place(revision, libraries.components(revision)[0]!.key, { x: 0, y: 0 });
    const file = new File([await an.session.write('Design')], 'design.fig');
    an.room.saved(an.room.counts(), 1);

    const own = server('Bình');
    const alone = { ...own, join: async (o: { fresh: boolean }) => ({ ...(await own.join(o))!, editors: [] }) };
    const binh = await person('Bình', bothLed ? alone : own, { file });
    await show(binh.session);
    // What the copy is made of must be read before others can send their own version of it.
    const { editor } = binh.session;
    expect(editor.graph.getPages(true).filter(({ id }) => editor.isPagePending(id))).toEqual([]);
    await binh.room.enter(false);
    await settle();
    binh.session.editor.createShape('RECTANGLE', 10, 10, 20, 20, undefined, 'Box');
    await settle();
    for (const { session } of [an, binh]) {
        const reader = await reopen(session);
        expect(names(reader)).toEqual(['Box', 'Button']);
        const { graph } = reader.editor;
        const copy = [...graph.getAllNodes()].find(({ type }) => type === 'INSTANCE');
        expect(copy?.childIds.map((id) => graph.getNode(id)?.name)).toEqual(['Face']);
    }
    an.room.dispose();
    binh.room.dispose();
});
