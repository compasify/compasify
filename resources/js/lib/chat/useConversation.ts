import { useCallback, useEffect, useRef, useState } from 'react';
import { apiRequest } from '@/lib/http';
import { deliver, onDelivered, settle, useOutbox } from './outbox';
import { onChatSignal, patchConversation } from './store';
import { applyChanges, mergeMessages, type Timeline } from './timeline';
import type { ChatDetails, ChatFile, ChatMessage, ChatNode, PendingMessage } from './types';

interface Page {
    messages: ChatMessage[];
    has_older: boolean;
    has_newer: boolean;
    change: number;
    last_seq: number;
    last_read_seq: number | null;
}

interface Replies extends Thread {
    change: number;
}

interface Thread {
    parent: ChatMessage;
    replies: ChatMessage[];
}

const EMPTY: Timeline = { messages: [], hasOlder: false, hasNewer: false };
const RETRY_MS = 1_000;
const MAX_RETRY_MS = 30_000;
const newClientId = () => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 12)}`;

/**
 * One open conversation. Signals only say that something changed; the changes themselves are always
 * asked for by number, which also covers whatever was missed while the connection was down.
 */
export function useConversation(me: number, id: number, aroundMessage: number | null, threadId: number | null) {
    const [details, setDetails] = useState<ChatDetails | null>(null);
    const [detailsFailed, setDetailsFailed] = useState(false);
    const [gone, setGone] = useState(false);
    const [timeline, setTimeline] = useState<Timeline>(EMPTY);
    const [status, setStatus] = useState<'loading' | 'ready' | 'failed'>('loading');
    const [lastSeq, setLastSeq] = useState(0);
    /** Where the person had read to when the conversation was opened. */
    const [readBefore, setReadBefore] = useState<number | null>(null);
    const [thread, setThread] = useState<Thread | null>(null);
    const [threadFailed, setThreadFailed] = useState(false);
    const pending = useOutbox(me, id);

    /** The last change that is certainly shown; null until the first page is there. */
    const change = useRef<number | null>(null);
    /** Counts what arrived outside a page, so a page that was read before it can be told apart. */
    const arrivals = useRef(0);
    const failures = useRef(0);
    const retryTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
    const loads = useRef(0);
    const syncing = useRef<{ again: boolean } | null>(null);
    const loadingMore = useRef(false);
    const threadRef = useRef(threadId);
    threadRef.current = threadId;
    const syncRef = useRef<() => void>(() => {});

    const loadDetails = useCallback(async () => {
        const res = await apiRequest<ChatDetails>(`/chat/${id}/details`);
        setDetailsFailed(!res.ok);
        if (res.ok && res.data) setDetails(res.data);
        else if (res.status === 404 || res.status === 403) setGone(true);
    }, [id]);

    const load = useCallback(
        async (around: number | null = null) => {
            const mine = ++loads.current;
            const before = arrivals.current;
            const res = await apiRequest<Page>(`/chat/${id}/messages${around ? `?around=${around}` : ''}`);
            if (mine !== loads.current) return;
            if (!res.ok || !res.data) {
                // The message of an old link may be gone; the conversation can still be there.
                if (around) return void load();
                setStatus('failed');
                return;
            }
            const page = res.data;
            change.current = page.change;
            setLastSeq(page.last_seq);
            setReadBefore((known) => known ?? page.last_read_seq);
            setTimeline({ messages: page.messages, hasOlder: page.has_older, hasNewer: page.has_newer });
            setStatus('ready');
            settle(
                me,
                id,
                page.messages.map((message) => message.client_id),
            );
            if (arrivals.current !== before) syncRef.current();
        },
        [id, me],
    );

    /** Asks again for what a late page may have been read too early to contain. */
    const recheck = useCallback((before: number, pageChange: number) => {
        if (arrivals.current === before || change.current === null) return;
        change.current = Math.min(change.current, pageChange);
        syncRef.current();
    }, []);

    const absorb = useCallback(
        (messages: ChatMessage[]) => {
            if (messages.length === 0) return;
            arrivals.current++;
            setTimeline((now) => applyChanges(now, messages));
            setLastSeq((now) => Math.max(now, ...messages.map((message) => message.seq)));
            settle(
                me,
                id,
                messages.map((message) => message.client_id),
            );
            setThread((now) => {
                if (!now) return now;
                const parent = messages.find((message) => message.id === now.parent.id) ?? now.parent;
                const replies = mergeMessages(
                    now.replies,
                    messages.filter((message) => message.parent_id === now.parent.id),
                );
                return parent === now.parent && replies === now.replies ? now : { parent, replies };
            });
        },
        [id, me],
    );

    const loadThread = useCallback(
        async (parent: number) => {
            const before = arrivals.current;
            const res = await apiRequest<Replies>(`/chat/messages/${parent}/replies`);
            if (threadRef.current !== parent) return;
            if (res.ok && res.data) {
                setThread({ parent: res.data.parent, replies: res.data.replies });
                recheck(before, res.data.change);
            } else setThreadFailed(true);
        },
        [recheck],
    );

    const sync = useCallback(async () => {
        arrivals.current++;
        // The first page is still on its way, or failed and has its own button.
        if (change.current === null) return;
        if (syncing.current) {
            syncing.current.again = true;
            return;
        }
        const mine = { again: false };
        syncing.current = mine;
        do {
            mine.again = false;
            const load_ = loads.current;
            const after: number = change.current;
            const res = await apiRequest<{ messages: ChatMessage[]; change: number; reset: boolean }>(
                `/chat/${id}/changes?after=${after}`,
            );
            if (res.status === 404 || res.status === 403) {
                setGone(true);
                break;
            }
            if (!res.ok || !res.data) {
                clearTimeout(retryTimer.current);
                retryTimer.current = setTimeout(
                    () => syncRef.current(),
                    Math.min(RETRY_MS * 2 ** failures.current++, MAX_RETRY_MS),
                );
                break;
            }
            failures.current = 0;
            // The list was loaded again in the meantime, so this answer belongs to the old one.
            if (load_ !== loads.current) continue;
            if (res.data.reset) {
                await load();
                if (threadRef.current) await loadThread(threadRef.current);
                continue;
            }
            absorb(res.data.messages);
            // A late page moved the start back, so this answer does not reach far enough.
            if (change.current !== after) mine.again = true;
            else change.current = Math.max(after, res.data.change);
        } while (mine.again);
        syncing.current = null;
    }, [absorb, id, load, loadThread]);
    syncRef.current = () => void sync();

    useEffect(() => () => clearTimeout(retryTimer.current), []);

    useEffect(
        () =>
            onDelivered((message) => {
                if (message.conversation_id === id) absorb([message]);
            }),
        [absorb, id],
    );

    useEffect(() => {
        void loadDetails();
    }, [loadDetails]);

    // Closing a linked message leaves the list where it is.
    const opened = useRef(false);
    useEffect(() => {
        if (opened.current && aroundMessage === null) return;
        opened.current = true;
        void load(aroundMessage);
    }, [aroundMessage, load]);

    useEffect(() => {
        setThread(null);
        setThreadFailed(false);
        if (threadId) void loadThread(threadId);
    }, [loadThread, threadId]);

    useEffect(
        () =>
            onChatSignal((signal) => {
                if (signal && signal.conversation_id !== id) return;
                if (!signal || signal.what === 'conversation') void loadDetails();
                if (!signal || signal.what === 'sent' || signal.what === 'message') void sync();
            }),
        [id, loadDetails, sync],
    );

    const loadMore = useCallback(
        async (direction: 'older' | 'newer') => {
            const edge = direction === 'older' ? timeline.messages[0] : timeline.messages.at(-1);
            const wanted = direction === 'older' ? timeline.hasOlder : timeline.hasNewer;
            if (loadingMore.current || !edge || !wanted) return;
            loadingMore.current = true;
            const mine = loads.current;
            const before = arrivals.current;
            const query = direction === 'older' ? `before=${edge.seq}` : `after=${edge.seq}`;
            const res = await apiRequest<Page>(`/chat/${id}/messages?${query}`);
            loadingMore.current = false;
            if (!res.ok || !res.data || mine !== loads.current) return;
            const page = res.data;
            setTimeline((now) => ({
                messages: mergeMessages(now.messages, page.messages),
                hasOlder: direction === 'older' ? page.has_older : now.hasOlder,
                hasNewer: direction === 'newer' ? page.has_newer : now.hasNewer,
            }));
            recheck(before, page.change);
        },
        [id, recheck, timeline],
    );

    const send = useCallback(
        (body: ChatNode, files: ChatFile[], parentId: number | null) => {
            const message: PendingMessage = {
                client_id: newClientId(),
                parent_id: parentId,
                body,
                files,
                failed: null,
            };
            if (parentId === null && timeline.hasNewer) void load();
            deliver(me, id, message);
        },
        [id, load, me, timeline.hasNewer],
    );

    const retry = useCallback((message: PendingMessage) => deliver(me, id, message), [id, me]);
    const discard = useCallback((message: PendingMessage) => settle(me, id, [message.client_id]), [id, me]);

    const marked = useRef(0);
    /** Tried again once the connection is back. */
    const unsentRead = useRef<number | null>(null);
    const markRead = useCallback(
        (seq: number) => {
            if (seq <= marked.current) return;
            const before = marked.current;
            marked.current = seq;
            patchConversation(id, { unread: 0, mentions: 0, last_read_seq: seq });
            void apiRequest(`/chat/${id}/read`, { method: 'PUT', body: { seq } }).then((res) => {
                if (res.ok || marked.current !== seq) return;
                marked.current = before;
                unsentRead.current = seq;
            });
        },
        [id],
    );
    useEffect(
        () =>
            onChatSignal((signal) => {
                if (signal || unsentRead.current === null) return;
                const seq = unsentRead.current;
                unsentRead.current = null;
                markRead(seq);
            }),
        [markRead],
    );

    const reload = useCallback(
        async (around: number | null = null) => {
            setStatus((now) => (now === 'failed' ? 'loading' : now));
            await load(around);
        },
        [load],
    );

    return {
        details,
        detailsFailed,
        gone,
        status,
        timeline,
        lastSeq,
        readBefore,
        thread,
        threadFailed,
        pending,
        absorb,
        reload,
        reloadDetails: loadDetails,
        loadMore,
        send,
        retry,
        discard,
        markRead,
    };
}

export type Conversation = ReturnType<typeof useConversation>;
