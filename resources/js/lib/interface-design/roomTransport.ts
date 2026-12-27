import { type CollabRoomTransport, createActionRegistry } from '@open-pencil/collab';
import { mergeUpdatesV2 } from 'yjs';

export interface RoomMessage {
    kind: string;
    /** The only tab it is for; every other one when left out. */
    to?: string;
    body: string;
}
export interface Received {
    id: number;
    sender: string;
    kind: string;
    body: string;
}
export interface Joined {
    room: string;
    after: number;
    version: number;
    editors: string[];
}

/** How a room reaches the server. Each call returns null when the server could not be reached. */
export interface RoomServer {
    join: (options: { fresh: boolean }) => Promise<Joined | null>;
    read: (room: string, after: number) => Promise<{ is_behind: boolean; after: number; messages: Received[] } | null>;
    send: (room: string, messages: RoomMessage[]) => Promise<boolean>;
    /** Says goodbye while the tab closes, without waiting for an answer. */
    leave: (room: string) => void;
}

const EDITOR = 'editor';
const SEND_AFTER = 80;
const RETRY_AFTER = 3000;
const ALIVE_EVERY = 20_000;
/** The server counts a silent tab as gone after the same time. */
const GONE_AFTER = 150_000;
const EDITS = new Set(['yjs-update', 'sync-reply']);
/** What the server passes on; the engine's other channels have no use here. */
const CARRIED = new Set([...EDITS, 'sync-step1', 'awareness']);

export function toBase64(bytes: Uint8Array): string {
    const parts: string[] = [];
    for (let at = 0; at < bytes.length; at += 0x8000)
        parts.push(String.fromCharCode(...bytes.subarray(at, at + 0x8000)));
    return btoa(parts.join(''));
}

export function fromBase64(text: string): Uint8Array {
    return Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));
}

interface Waiting {
    kind: string;
    to?: string;
    data: Uint8Array;
}

/** Later edits join the ones that still wait, and only the last word on where someone points counts. */
function packed(waiting: Waiting[]): RoomMessage[] {
    const out: Waiting[] = [];
    for (const message of waiting) {
        const before = message.to === undefined ? out.findIndex((one) => one.kind === message.kind && !one.to) : -1;
        if (before < 0) out.push({ ...message });
        else if (message.kind === 'yjs-update') out[before].data = mergeUpdatesV2([out[before].data, message.data]);
        else out[before] = { ...message };
    }
    return out.map(({ kind, to, data }) => ({ kind, to, body: toBase64(data) }));
}

/**
 * Carries a room's messages through our server. Who may change the design is kept in the order they
 * came: the first of them writes the file for everyone.
 */
export class RoomTransport implements CollabRoomTransport {
    readonly media = null;
    readonly discoveryMs = 0;
    /** Told when the first in line, or who is in the room, may have changed. */
    onPeople: () => void = () => undefined;
    /** Told when everyone moved to another room, since the design was replaced. */
    onReplaced: () => void = () => undefined;

    private readonly actions = createActionRegistry((kind, data, to) => this.post(kind, data, to));
    private readonly joined = new Set<(peer: string) => void>();
    private readonly left = new Set<(peer: string) => void>();
    /** Everyone else here, by when they last said something. */
    private readonly heard = new Map<string, number>();
    private editors: string[] = [];
    private room: string | null = null;
    private after = 0;
    private waiting: Waiting[] = [];
    private sendTimer: ReturnType<typeof setTimeout> | undefined;
    private readTimer: ReturnType<typeof setTimeout> | undefined;
    private readonly aliveTimer: ReturnType<typeof setInterval>;
    private sending = false;
    private reading = false;
    private readAgain = false;
    private closed = false;

    constructor(
        private readonly me: string,
        private readonly server: RoomServer,
        private readonly options: {
            editable: boolean;
            /** How often to look for messages, for when no live event tells of them. */
            readEvery: () => number;
            /** How long someone listed as present may stay silent after we came. */
            answerWithin: number;
        },
    ) {
        this.aliveTimer = setInterval(() => this.sayAlive(), ALIVE_EVERY);
    }

    /** Enters the room; null when the server could not be reached. */
    async enter(fresh: boolean): Promise<Joined | null> {
        const found = await this.server.join({ fresh });
        if (!found || this.closed) return null;
        this.settle(found);
        this.scheduleRead(this.options.readEvery());
        return found;
    }

    private settle({ room, after, editors }: Joined) {
        this.room = room;
        this.after = after;
        this.editors = [...editors, ...(this.options.editable ? [this.me] : [])];
        for (const editor of editors) this.meet(editor);
        setTimeout(() => {
            // Someone whose tab broke down is listed for a while, but does not answer.
            for (const editor of editors) if (!this.heard.get(editor)) this.lose(editor);
        }, this.options.answerWithin);
        this.onPeople();
    }

    get isIn(): boolean {
        return this.room !== null;
    }

    get isAlone(): boolean {
        return this.heard.size === 0;
    }

    /** Whether this tab writes the file for the room. */
    get isFirst(): boolean {
        return this.isIn && this.options.editable && this.editors[0] === this.me;
    }

    makeAction(kind: string) {
        return this.actions.makeAction(kind);
    }

    onPeerJoin(handler: (peer: string) => void) {
        this.joined.add(handler);
    }

    onPeerLeave(handler: (peer: string) => void) {
        this.left.add(handler);
    }

    signalingConnected() {
        return this.isIn;
    }

    private meet(peer: string) {
        if (this.heard.has(peer)) return;
        this.heard.set(peer, 0);
        this.joined.forEach((handler) => handler(peer));
    }

    private lose(peer: string) {
        if (!this.heard.delete(peer)) return;
        this.editors = this.editors.filter((editor) => editor !== peer);
        this.left.forEach((handler) => handler(peer));
        this.onPeople();
    }

    private post(kind: string, data: Uint8Array, to?: string) {
        if (this.closed || !CARRIED.has(kind)) return;
        if (EDITS.has(kind) && !this.options.editable) return;
        // Whoever comes later is sent the whole design, so nothing is said to an empty room.
        if (this.isAlone) return;
        this.waiting.push({ kind, to, data });
        this.scheduleSend(SEND_AFTER);
    }

    private scheduleSend(delay: number) {
        this.sendTimer ??= setTimeout(() => {
            this.sendTimer = undefined;
            void this.flush();
        }, delay);
    }

    private async flush() {
        if (this.sending || this.closed || !this.room || this.waiting.length === 0) return;
        this.sending = true;
        const taken = this.waiting;
        this.waiting = [];
        const sent = await this.server.send(this.room, packed(taken)).catch(() => false);
        this.sending = false;
        if (this.closed) return;
        if (!sent) this.waiting = [...taken, ...this.waiting];
        if (this.waiting.length > 0) this.scheduleSend(sent ? SEND_AFTER : RETRY_AFTER);
    }

    private sayAlive() {
        const { room } = this;
        if (!room || this.closed) return;
        void this.server.send(room, [{ kind: 'alive', body: this.options.editable ? EDITOR : '' }]).catch(() => false);
        const since = Date.now() - GONE_AFTER;
        for (const [peer, at] of this.heard) if (at > 0 && at < since) this.lose(peer);
    }

    private scheduleRead(delay: number) {
        clearTimeout(this.readTimer);
        this.readTimer = setTimeout(() => void this.read(), delay);
    }

    /** Looks for messages now, as when a live event tells of one. */
    async read(): Promise<void> {
        if (this.closed || !this.room) return;
        if (this.reading) {
            this.readAgain = true;
            return;
        }
        this.reading = true;
        try {
            const { room } = this;
            const found = await this.server.read(room, this.after).catch(() => null);
            if (this.closed || !found) return;
            if (found.is_behind) {
                await this.rejoin(room);
                return;
            }
            this.after = found.after;
            for (const message of found.messages) {
                this.take(message);
                if (this.closed) return;
            }
        } finally {
            this.reading = false;
            if (!this.closed) this.scheduleRead(this.readAgain ? 0 : this.options.readEvery());
            this.readAgain = false;
        }
    }

    private take({ sender, kind, body }: Received) {
        if (kind === 'replaced') {
            this.stop();
            this.onReplaced();
            return;
        }
        if (kind === 'leave') {
            this.lose(sender);
            return;
        }
        this.meet(sender);
        this.heard.set(sender, Date.now());
        const edits = kind === 'join' || kind === 'alive' ? body === EDITOR : EDITS.has(kind);
        if (edits && !this.editors.includes(sender)) {
            // Everyone who came after us was heard coming. Others were here before, however long they were silent.
            if (kind === 'join') this.editors.push(sender);
            else this.editors.unshift(sender);
            this.onPeople();
        }
        if (CARRIED.has(kind)) this.actions.deliver(kind, fromBase64(body), sender);
    }

    /** After a long silence, as when the computer slept. What was missed comes from those still here. */
    private async rejoin(room: string) {
        const found = await this.server.join({ fresh: false }).catch(() => null);
        if (!found || this.closed) return;
        [...this.heard.keys()].forEach((peer) => this.lose(peer));
        if (found.room !== room && found.editors.length > 0) {
            // The others went on without us, from the saved file.
            this.stop();
            this.onReplaced();
            return;
        }
        this.settle(found);
    }

    private stop() {
        this.closed = true;
        clearTimeout(this.sendTimer);
        clearTimeout(this.readTimer);
        clearInterval(this.aliveTimer);
    }

    async leave() {
        const { room } = this;
        if (!this.closed && room) this.server.leave(room);
        this.stop();
        this.actions.clear();
    }
}
