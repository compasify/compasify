import type { TranslationKey } from '@/i18n';
import type { ChatPerson, ConversationKind } from '@/lib/chat/types';

type Translate = (key: TranslationKey, params?: Record<string, string | number>) => string;

/** What a conversation is called: a channel by its name, a direct one by who is in it. */
export function conversationTitle(
    conversation: { kind: ConversationKind; name: string; people: ChatPerson[] },
    t: Translate,
): string {
    if (conversation.kind !== 'direct' && conversation.kind !== 'group') return conversation.name;
    return conversation.people.map((person) => person.name).join(', ') || t('chat.notesToSelf');
}
