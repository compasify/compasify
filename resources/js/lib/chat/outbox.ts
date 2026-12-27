import { useSyncExternalStore } from 'react';
import { apiRequest } from '@/lib/http';
import type { ChatMessage, PendingMessage } from './types';

/**
 * Messages on their way to the server. They live outside the page and in this browser's storage, so
 * leaving the conversation or closing the tab never loses one. Sending again is safe: the server knows
 * a message by its client id.
 */
const EMPTY: PendingMessage[] = [];
const boxes = new Map<string, PendingMessage[]>();
const sending = new Map<string, Promise<unknown>>();
const listeners = new Set<() => void>();
const deliveredListeners = new Set<(message: ChatMessage) => void>();

const boxOf = (me: number, conversationId: number) => `compasify.chat.unsent.${me}.${conversationId}.`;

function stored(box: string): PendingMessage[] {
    try {
        return Object.keys(localStorage)
            .filter((key) => key.startsWith(box))
            .map((key) => JSON.parse(localStorage.getItem(key) ?? '') as PendingMessage)
            .sort((a, b) => a.client_id.localeCompare(b.client_id));
    } catch {
        return [];
    }
}

function read(box: string): PendingMessage[] {
    let messages = boxes.get(box);
    if (!messages) {
        // Whatever an earlier page left behind did not get an answer, so the person decides about it.
        const left = stored(box).map((message) => ({ ...message, failed: message.failed ?? ' ' }));
        messages = left.length > 0 ? left : EMPTY;
        boxes.set(box, messages);
    }
    return messages;
}

function write(box: string, messages: PendingMessage[]) {
    boxes.set(box, messages);
    for (const listener of listeners) listener();
}

function keep(box: string, message: PendingMessage) {
    try {
        localStorage.setItem(box + message.client_id, JSON.stringify(message));
    } catch {
        // Sending still works without storage.
    }
    const known = read(box);
    write(
        box,
        known.some((one) => one.client_id === message.client_id)
            ? known.map((one) => (one.client_id === message.client_id ? message : one))
            : [...known, message],
    );
}

function remove(box: string, clientIds: Set<string>) {
    const known = read(box);
    if (!known.some((one) => clientIds.has(one.client_id))) return;
    for (const id of clientIds) {
        try {
            localStorage.removeItem(box + id);
        } catch {
            // Nothing was kept without storage.
        }
    }
    write(
        box,
        known.filter((one) => !clientIds.has(one.client_id)),
    );
}

export function useOutbox(me: number, conversationId: number): PendingMessage[] {
    const box = boxOf(me, conversationId);
    return useSyncExternalStore(
        (listener) => {
            listeners.add(listener);
            return () => listeners.delete(listener);
        },
        () => read(box),
    );
}

/** Sends a new message, or tries one again. */
export function deliver(me: number, conversationId: number, message: PendingMessage) {
    const box = boxOf(me, conversationId);
    keep(box, { ...message, failed: null });
    // One after the other, so messages written quickly keep their order.
    const sent = (sending.get(box) ?? Promise.resolve()).then(async () => {
        const res = await apiRequest<{ message: ChatMessage }>(`/chat/${conversationId}/messages`, {
            method: 'POST',
            body: {
                client_id: message.client_id,
                body_json: message.body,
                parent_id: message.parent_id,
                attachment_ids: message.files.map((file) => file.id),
            },
            fallbackError: ' ',
        });
        if (res.ok && res.data) {
            for (const listener of deliveredListeners) listener(res.data.message);
            remove(box, new Set([message.client_id]));
        } else {
            keep(box, { ...message, failed: res.status === 0 ? ' ' : (res.error ?? ' ') });
        }
    });
    sending.set(box, sent);
}

/** Forgets messages that arrived after all, or that the person no longer wants to send. */
export function settle(me: number, conversationId: number, clientIds: string[]) {
    remove(boxOf(me, conversationId), new Set(clientIds));
}

export function onDelivered(listener: (message: ChatMessage) => void): () => void {
    deliveredListeners.add(listener);
    return () => deliveredListeners.delete(listener);
}
