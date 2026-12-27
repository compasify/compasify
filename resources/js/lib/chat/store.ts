import { useSyncExternalStore } from 'react';
import { apiRequest } from '@/lib/http';
import type { ChatListItem, ChatSignal } from './types';

/**
 * The conversations of the person, shared by the menu badge and the chat page. It lives outside React
 * because the shell is rebuilt on every page.
 */
interface ChatState {
    organizationId: number | null;
    conversations: ChatListItem[] | null;
}

const MAX_AGE_MS = 15_000;
let state: ChatState = { organizationId: null, conversations: null };
let loadedAt = 0;
let asking: { organizationId: number; again: boolean } | null = null;
const listeners = new Set<() => void>();
const signalListeners = new Set<(signal: ChatSignal | null) => void>();

function set(conversations: ChatListItem[] | null, organizationId = state.organizationId) {
    state = { organizationId, conversations };
    for (const listener of listeners) listener();
}

export function useChatStore(): ChatState {
    return useSyncExternalStore(
        (listener) => {
            listeners.add(listener);
            return () => listeners.delete(listener);
        },
        () => state,
        () => state,
    );
}

/** Loads the list again. A change that arrives meanwhile is asked for once more afterwards. */
export async function refreshChat(organizationId = state.organizationId): Promise<void> {
    if (organizationId === null) return;
    if (organizationId !== state.organizationId) set(null, organizationId);
    if (asking?.organizationId === organizationId) {
        asking.again = true;
        return;
    }
    const mine = { organizationId, again: false };
    asking = mine;
    const res = await apiRequest<{ conversations: ChatListItem[] }>('/chat/conversations');
    if (asking !== mine) return;
    asking = null;
    if (res.ok && res.data && state.organizationId === organizationId) {
        loadedAt = Date.now();
        set(res.data.conversations);
    }
    if (mine.again) void refreshChat(organizationId);
}

export function refreshStaleChat(organizationId: number) {
    if (organizationId !== state.organizationId || Date.now() - loadedAt > MAX_AGE_MS) void refreshChat(organizationId);
}

export function patchConversation(id: number, change: Partial<ChatListItem>) {
    // A list on its way was read before this, and would undo it.
    if (asking) asking.again = true;
    if (!state.conversations?.some((item) => item.id === id)) return;
    set(state.conversations.map((item) => (item.id === id ? { ...item, ...change } : item)));
}

/** The list after a signal, or null when only the server can tell. */
export function afterSignal(list: ChatListItem[], signal: ChatSignal, me: number): ChatListItem[] | null {
    const item = list.find((one) => one.id === signal.conversation_id);
    if (signal.what === 'message') return list;
    if (signal.what === 'conversation' || !item) return null;
    if (signal.what === 'read') {
        if (signal.seq < item.last_seq) return null;
        return list.map((one) => (one === item ? { ...one, unread: 0, mentions: 0, last_read_seq: signal.seq } : one));
    }
    if (signal.parent_id !== null || signal.seq <= item.last_seq) return list;
    const mine = signal.author_id === me;
    const updated: ChatListItem = {
        ...item,
        last_seq: signal.seq,
        last_message_at: new Date().toISOString(),
        unread: mine ? 0 : item.unread + 1,
        mentions: mine ? 0 : item.mentions + (signal.mentioned_user_ids.includes(me) ? 1 : 0),
    };
    return [updated, ...list.filter((one) => one !== item)];
}

let reading: (() => number | null) | null = null;

/** The conversation whose newest message is on screen; what arrives there is not counted as unread. */
export function setReading(now: (() => number | null) | null) {
    reading = now;
}

/** A null signal means some may have been missed, so whoever shows messages should ask again. */
export function receiveSignal(signal: ChatSignal | null, me: number) {
    if (signal === null) {
        void refreshChat();
    } else if (state.conversations === null) {
        void refreshChat();
    } else {
        if (asking) asking.again = true;
        const seen = !document.hidden && reading?.() === signal.conversation_id;
        const next = afterSignal(state.conversations, seen ? { ...signal, author_id: me } : signal, me);
        if (next === null) void refreshChat();
        else if (next !== state.conversations) set(next);
    }
    for (const listener of signalListeners) listener(signal);
}

export function onChatSignal(listener: (signal: ChatSignal | null) => void): () => void {
    signalListeners.add(listener);
    return () => signalListeners.delete(listener);
}

/** What the menu counts: every direct message, but only mentions in channels. */
export function waitingCount(item: Pick<ChatListItem, 'kind' | 'notify' | 'unread' | 'mentions'>): number {
    if (item.notify === 'none') return 0;
    const direct = item.kind === 'direct' || item.kind === 'group';
    return direct && item.notify === 'all' ? item.unread : item.mentions;
}

export function useChatWaiting(organizationId: number | null): number {
    const { organizationId: known, conversations } = useChatStore();
    if (known !== organizationId || !conversations) return 0;
    return conversations.reduce((sum, item) => sum + waitingCount(item), 0);
}
