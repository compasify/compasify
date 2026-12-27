import type { ChatMessage } from './types';

export interface Timeline {
    messages: ChatMessage[];
    hasOlder: boolean;
    /** The newest messages are not loaded, because the list was opened around an older one. */
    hasNewer: boolean;
}

/** Puts changed messages in their place. An older copy never replaces a newer one. */
export function mergeMessages(known: ChatMessage[], incoming: ChatMessage[]): ChatMessage[] {
    const byId = new Map(known.map((message) => [message.id, message]));
    let changed = false;
    for (const message of incoming) {
        const current = byId.get(message.id);
        if (current && current.change >= message.change) continue;
        byId.set(message.id, message);
        changed = true;
    }
    return changed ? [...byId.values()].sort((a, b) => a.seq - b.seq) : known;
}

/**
 * Applies changes to the part of the conversation that is loaded. A message outside that part is left
 * out: it arrives when its page is loaded, and adding it now would hide the gap in between.
 */
export function applyChanges(timeline: Timeline, changes: ChatMessage[]): Timeline {
    const first = timeline.messages[0]?.seq ?? 0;
    const last = timeline.messages.at(-1)?.seq ?? 0;
    const relevant = changes.filter(
        (message) =>
            message.parent_id === null &&
            !(timeline.hasOlder && message.seq < first) &&
            !(timeline.hasNewer && message.seq > last),
    );
    const messages = mergeMessages(timeline.messages, relevant);
    return messages === timeline.messages ? timeline : { ...timeline, messages };
}

const GROUP_MS = 5 * 60_000;

/** Whether a message continues the one above it, so its author is not repeated. */
export function continues(previous: ChatMessage | undefined, message: ChatMessage): boolean {
    return (
        previous !== undefined &&
        !previous.deleted &&
        !message.deleted &&
        previous.author !== null &&
        previous.author.id === message.author?.id &&
        sameDay(previous.created_at, message.created_at) &&
        Date.parse(message.created_at) - Date.parse(previous.created_at) < GROUP_MS
    );
}

export function sameDay(a: string, b: string): boolean {
    return new Date(a).toDateString() === new Date(b).toDateString();
}
