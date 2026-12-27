import type { ChatNode } from '@/lib/chat/types';

const nameOf = (me: number, place: string) => `compasify.chat.draft.${me}.${place}`;

/** What someone was writing in a conversation or thread stays in this browser until it is sent. */
export function readDraft(me: number, place: string): ChatNode | null {
    try {
        return JSON.parse(localStorage.getItem(nameOf(me, place)) ?? 'null') as ChatNode | null;
    } catch {
        return null;
    }
}

export function saveDraft(me: number, place: string, body: ChatNode | null) {
    try {
        if (body) localStorage.setItem(nameOf(me, place), JSON.stringify(body));
        else localStorage.removeItem(nameOf(me, place));
    } catch {
        // Writing still works without storage.
    }
}
