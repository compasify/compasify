import { Link } from '@inertiajs/react';
import { Loader2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { plainText } from '@/lib/chat/references';
import { useChatStore } from '@/lib/chat/store';
import type { ChatMessage } from '@/lib/chat/types';
import { apiRequest } from '@/lib/http';
import { conversationTitle } from './names';
import { SidePanel } from './SidePanel';

interface Answer {
    messages: ChatMessage[];
    /** Names of channels the person is not in. */
    channels?: Record<string, string>;
}

function useMessages(url: string) {
    const [answer, setAnswer] = useState<{ url: string; data: Answer | null } | null>(null);
    useEffect(() => {
        let gone = false;
        void apiRequest<Answer>(url).then((res) => {
            if (!gone) setAnswer({ url, data: res.ok ? res.data : null });
        });
        return () => {
            gone = true;
        };
    }, [url]);
    return answer?.url === url ? answer : null;
}

function Results({
    url,
    empty,
    showPlace,
    onClose,
}: {
    url: string;
    empty: string;
    showPlace: boolean;
    onClose: () => void;
}) {
    const { t, locale } = useTranslation();
    const { conversations } = useChatStore();
    const answer = useMessages(url);
    if (!answer) return <Loader2 className="mx-auto my-6 size-5 animate-spin text-[var(--text-muted)]" />;
    if (!answer.data) return <p className="p-4 text-sm text-[var(--danger-fg)]">{t('chat.loadFailed')}</p>;
    if (answer.data.messages.length === 0) return <p className="p-4 text-sm text-[var(--text-muted)]">{empty}</p>;
    const placeOf = (message: ChatMessage) => {
        const item = conversations?.find((one) => one.id === message.conversation_id);
        return item ? conversationTitle(item, t) : (answer.data?.channels?.[message.conversation_id] ?? '');
    };
    return (
        <ul className="min-h-0 flex-1 divide-y divide-[var(--border-subtle)] overflow-y-auto">
            {answer.data.messages.map((message) => (
                <li key={message.id}>
                    <Link
                        preserveState
                        href={`/chat/${message.conversation_id}?message=${message.id}${message.parent_id ? `&thread=${message.parent_id}` : ''}`}
                        className="block px-4 py-3 hover:bg-[var(--bg-hover)]"
                        data-testid="chat-result"
                        // Where the panel covers the conversation, the message has to be uncovered.
                        onClick={() => !window.matchMedia('(min-width: 80rem)').matches && onClose()}
                    >
                        <span className="flex items-baseline gap-2 text-xs text-[var(--text-muted)]">
                            <span className="truncate font-semibold text-[var(--text-primary)]">
                                {message.author?.name ?? t('chat.formerMember')}
                            </span>
                            {showPlace && <span className="truncate">{placeOf(message)}</span>}
                            <time className="ml-auto shrink-0">
                                {new Date(message.created_at).toLocaleDateString(locale)}
                            </time>
                        </span>
                        <span className="mt-0.5 line-clamp-3 text-sm whitespace-pre-line text-[var(--text-secondary)]">
                            {plainText(message.body) || message.attachments.map((file) => file.filename).join(', ')}
                        </span>
                    </Link>
                </li>
            ))}
        </ul>
    );
}

export function SearchPanel({
    query,
    conversationId,
    conversationName,
    onClose,
}: {
    query: string;
    conversationId: number | null;
    conversationName: string;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const [here, setHere] = useState(false);
    const within = here && conversationId ? `&conversation_id=${conversationId}` : '';
    return (
        <SidePanel title={t('chat.searchResults')} subtitle={query} onClose={onClose}>
            {conversationId !== null && (
                <div className="flex gap-1 border-b border-[var(--border-subtle)] p-2">
                    {[false, true].map((value) => (
                        <Button
                            key={String(value)}
                            type="button"
                            size="sm"
                            variant={here === value ? 'secondary' : 'ghost'}
                            aria-pressed={here === value}
                            className="min-w-0"
                            onClick={() => setHere(value)}
                        >
                            <span className="truncate">{value ? conversationName : t('chat.everywhere')}</span>
                        </Button>
                    ))}
                </div>
            )}
            <Results
                url={`/chat/search?q=${encodeURIComponent(query)}${within}`}
                empty={t('chat.noResults')}
                showPlace
                onClose={onClose}
            />
        </SidePanel>
    );
}

export function PinsPanel({ conversationId, onClose }: { conversationId: number; onClose: () => void }) {
    const { t } = useTranslation();
    return (
        <SidePanel title={t('chat.pinnedMessages')} onClose={onClose}>
            <Results
                url={`/chat/${conversationId}/pins`}
                empty={t('chat.noPins')}
                showPlace={false}
                onClose={onClose}
            />
        </SidePanel>
    );
}
