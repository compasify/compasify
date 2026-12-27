import { type CollabRoom, openCollabRoom } from '@open-pencil/collab';
import { shallowRef, triggerRef } from 'vue';
import { apiRequest, buildJsonHeaders } from '@/lib/http';
import type { InterfaceSession } from './session';
import { type Joined, type RoomServer, RoomTransport } from './roomTransport';

/** Someone else who has the design open. */
export interface Guest {
    client: number;
    name: string;
    color: string;
    /** Where they point, on which page. */
    cursor: { x: number; y: number; page: string } | null;
    selection: string[];
}

function serverOf(pageId: number, me: string, edits: boolean): RoomServer {
    const url = `/docs/${pageId}/interface/room`;
    return {
        join: async ({ fresh }) =>
            (await apiRequest<Joined>(url, { method: 'POST', body: { sender: me, edits, fresh } })).data,
        read: async (room, after) => {
            const query = new URLSearchParams({ room, reader: me, after: String(after) });
            const { ok, data } = await apiRequest<Awaited<ReturnType<RoomServer['read']>>>(`${url}/messages?${query}`);
            return ok ? data : null;
        },
        send: async (room, messages) =>
            (await apiRequest(`${url}/messages`, { method: 'POST', body: { room, sender: me, messages } })).ok,
        leave: (room) => {
            void fetch(`${url}/messages`, {
                method: 'POST',
                keepalive: true,
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ room, sender: me, messages: [{ kind: 'leave' }] }),
            }).catch(() => undefined);
        },
    };
}

function guestOf(client: number, state: Record<string, unknown>): Guest | null {
    const { user, cursor, selection } = state as {
        user?: { name?: unknown; color?: unknown };
        cursor?: { x?: unknown; y?: unknown; page?: unknown };
        selection?: unknown;
    };
    if (typeof user?.name !== 'string') return null;
    const { x, y, page } = cursor ?? {};
    return {
        client,
        name: user.name.slice(0, 80),
        // Comes from another browser and ends up in a style.
        color: typeof user.color === 'string' && /^#[0-9a-f]{6}$/i.test(user.color) ? user.color : '#64748b',
        cursor: typeof x === 'number' && typeof y === 'number' && typeof page === 'string' ? { x, y, page } : null,
        selection: Array.isArray(selection) ? selection.filter((id) => typeof id === 'string').slice(0, 200) : [],
    };
}

const POINT_EVERY = 120;

export interface RoomOptions {
    me: string;
    editable: boolean;
    user: { name: string; color: string };
    /** The version the open design was read from. */
    version: number;
    /** Made here and not saved yet, so the room starts with this design. */
    isNew: boolean;
    /** Whether live events tell of new messages just now; without them the server is asked often. */
    isLive: () => boolean;
    /** The unsaved edits, the people, or who writes the file changed. */
    onChange: () => void;
    /** The design was replaced elsewhere, and is opened again. */
    onReplaced: () => void;
}

/** One design that several people may have open and change at the same time. */
export class DesignRoom {
    /** Everyone else, for engine components that draw them. */
    readonly guests = shallowRef<Guest[]>([]);
    readonly me: string;
    private readonly room: CollabRoom;
    private readonly transport: RoomTransport;
    private readonly stops: (() => void)[] = [];
    private wasTouched = false;
    private isClosed = false;
    private pointTimer: ReturnType<typeof setTimeout> | undefined;
    private pointed: { x: number; y: number } | null = null;

    constructor(
        private readonly session: InterfaceSession,
        private readonly options: RoomOptions,
        server: RoomServer,
    ) {
        this.me = options.me;
        const { editor, state } = session;
        this.transport = new RoomTransport(options.me, server, {
            editable: options.editable,
            readEvery: () => (options.isLive() ? 20_000 : 2000),
            // The others may be the ones without live events, or in a tab the browser slowed down.
            answerWithin: 70_000,
        });
        this.room = openCollabRoom({
            roomId: options.me,
            joinRoom: () => this.transport,
            holdsDocument: true,
            editor: {
                get graph() {
                    return editor.graph;
                },
                isReadOnly: () => !options.editable,
                onEditorEvent: editor.onEditorEvent,
                requestRender: () => editor.requestRender(),
                refreshVariables: (scope) => editor.refreshVariables(scope),
                refreshDocumentSettings: () => editor.refreshDocumentSettings(),
                isPagePending: (id) => editor.isPagePending(id),
                adoptChanges: (apply) => apply(),
                get currentPageId() {
                    return state.currentPageId;
                },
                switchPage: (id) => editor.switchPage(id),
                documentName: '',
                setDocumentName: () => undefined,
                onDocumentRenamed: () => () => undefined,
            },
        });
        const { awareness, saves } = this.room;
        awareness.setLocalStateField('user', options.user);
        const touched = () => {
            this.wasTouched = true;
            options.onChange();
        };
        this.stops.push(
            editor.onEditorEvent('history:changed', touched),
            editor.onEditorEvent('edit:unrecorded', touched),
            editor.onEditorEvent('selection:changed', () => this.publish()),
            saves.onChange(options.onChange),
            this.room.onChange(options.onChange),
            this.room.onPresenceChange(() => {
                this.guests.value = [...awareness.getStates()].flatMap(([client, own]) =>
                    client === awareness.clientID ? [] : (guestOf(client, own) ?? []),
                );
                triggerRef(this.guests);
            }),
        );
        this.transport.onPeople = () => this.lead();
        this.transport.onReplaced = options.onReplaced;
    }

    /** Joins the others. False when the server could not be reached or the open design is not the newest. */
    async enter(fresh: boolean): Promise<'in' | 'outdated' | 'failed'> {
        const found = await this.transport.enter(fresh).catch(() => null);
        if (!found) return 'failed';
        const isOld = found.version !== this.options.version && found.editors.length === 0;
        if (isOld && !this.options.isNew) return 'outdated';
        return 'in';
    }

    /** The first of those who may edit brings the design into the room. */
    private lead() {
        if (this.isClosed) return;
        if (this.transport.isFirst && !this.room.roomHasDocument()) {
            const isUnsaved = this.options.isNew || this.wasTouched;
            this.room.shareDocument();
            this.file.set('version', this.options.version);
            // Sharing writes every layer, none of which is an edit.
            if (!isUnsaved) this.room.saves.markSaved(this.room.saves.counts());
        }
        this.options.onChange();
    }

    private get file() {
        return this.room.ydoc.getMap<number>('file');
    }

    /** Whether everyone's edits are in the saved file. */
    get isSaved(): boolean {
        return this.room.roomHasDocument() ? !this.room.saves.unsaved() : !this.wasTouched && !this.options.isNew;
    }

    /** Whether this tab writes the file, for itself and for the others. */
    get writes(): boolean {
        return this.transport.isFirst && this.room.roomHasDocument();
    }

    /** The version the next save is based on. */
    get version(): number {
        return this.file.get('version') ?? this.options.version;
    }

    /** What the file holds once a save that starts now is done; pass it to `saved`. */
    counts() {
        return this.room.saves.counts();
    }

    saved(counts: ReturnType<DesignRoom['counts']>, version: number) {
        this.file.set('version', version);
        this.room.saves.markSaved(counts);
    }

    /** Looks for what others said, as when a live event tells of it. */
    listen() {
        void this.transport.read();
    }

    /** Shows the others where this person points; null when they left the canvas. */
    point(at: { x: number; y: number } | null) {
        this.pointed = at;
        this.publish();
    }

    private publish() {
        if (this.pointTimer !== undefined || this.isClosed) return;
        this.pointTimer = setTimeout(() => {
            this.pointTimer = undefined;
            const { state } = this.session;
            const { awareness } = this.room;
            awareness.setLocalState({
                ...awareness.getLocalState(),
                cursor: this.pointed && { ...this.pointed, page: state.currentPageId },
                selection: [...state.selectedIds].slice(0, 200),
            });
        }, POINT_EVERY);
    }

    dispose() {
        if (this.isClosed) return;
        this.isClosed = true;
        clearTimeout(this.pointTimer);
        this.stops.forEach((stop) => stop());
        this.room.dispose();
    }
}

export function openRoom(session: InterfaceSession, pageId: number, options: RoomOptions): DesignRoom {
    return new DesignRoom(session, options, serverOf(pageId, options.me, options.editable));
}
