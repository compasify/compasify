import { describe, expect, it } from 'vite-plus/test';
import { plainText, referencesOf } from '../references';
import { afterSignal, waitingCount } from '../store';
import { applyChanges, mergeMessages } from '../timeline';
import type { ChatListItem, ChatMessage, ChatNode, ChatSignal } from '../types';

const message = (id: number, extra: Partial<ChatMessage> = {}) =>
    ({ id, seq: id, change: id, parent_id: null, ...extra }) as ChatMessage;

describe('merging messages', () => {
    it('keeps order, adds new ones and ignores an older copy', () => {
        const known = [message(1, { change: 5 }), message(3)];
        const merged = mergeMessages(known, [message(2), message(1, { change: 4, edited: true })]);
        expect(merged.map((one) => one.id)).toEqual([1, 2, 3]);
        expect(merged[0].edited).toBeUndefined();
        expect(mergeMessages(known, [message(3)])).toBe(known);
    });

    it('does not add messages past a part that is not loaded', () => {
        const timeline = { messages: [message(10), message(11)], hasOlder: true, hasNewer: true };
        const after = applyChanges(timeline, [message(2, { change: 90 }), message(40), message(11, { change: 91 })]);
        expect(after.messages.map((one) => [one.id, one.change])).toEqual([
            [10, 10],
            [11, 91],
        ]);
        const live = applyChanges({ ...timeline, hasNewer: false }, [message(40), message(41, { parent_id: 10 })]);
        expect(live.messages.map((one) => one.id)).toEqual([10, 11, 40]);
    });
});

describe('references', () => {
    const body: ChatNode = {
        type: 'doc',
        content: [
            {
                type: 'paragraph',
                content: [
                    { type: 'text', text: 'See WEB-12, https://app.test/docs/7 and https://other.test/docs/8 ' },
                    { type: 'text', text: 'this', marks: [{ type: 'link', attrs: { href: '/browse/ops-3' } }] },
                    { type: 'text', text: 'UTF-8', marks: [{ type: 'code' }] },
                ],
            },
            { type: 'codeBlock', content: [{ type: 'text', text: 'ABC-1' }] },
        ],
    };

    it('finds issues and pages of this application outside code', () => {
        expect(referencesOf(body, 'https://app.test')).toEqual({ issueKeys: ['WEB-12', 'OPS-3'], pageIds: [7] });
    });

    it('reads the words', () => {
        expect(plainText(body).split('\n').at(-1)).toBe('ABC-1');
    });
});

describe('the conversation list', () => {
    const item = { id: 1, kind: 'public', last_seq: 4, unread: 1, mentions: 0, notify: 'all' } as ChatListItem;
    const signal: ChatSignal = {
        conversation_id: 1,
        what: 'sent',
        change: 9,
        seq: 5,
        parent_id: null,
        author_id: 2,
        mentioned_user_ids: [7],
    };

    it('counts messages of others once and clears when read', () => {
        const [counted] = afterSignal([item], signal, 7)!;
        expect([counted.unread, counted.mentions]).toEqual([2, 1]);
        expect(afterSignal([counted], signal, 7)).toEqual([counted]);
        expect(afterSignal([counted], { ...signal, what: 'read' }, 7)![0].unread).toBe(0);
        expect(afterSignal([item], { ...signal, author_id: 7 }, 7)![0].unread).toBe(0);
    });

    it('asks the server about a conversation it does not know', () => {
        expect(afterSignal([], signal, 7)).toBeNull();
    });

    it('counts direct messages but only mentions in channels', () => {
        expect(waitingCount({ kind: 'public', notify: 'all', unread: 9, mentions: 2 })).toBe(2);
        expect(waitingCount({ kind: 'direct', notify: 'all', unread: 9, mentions: 2 })).toBe(9);
        expect(waitingCount({ kind: 'direct', notify: 'none', unread: 9, mentions: 2 })).toBe(0);
    });
});
