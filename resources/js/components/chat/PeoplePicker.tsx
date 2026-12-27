import { Check, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import type { ChatPerson } from '@/lib/chat/types';
import { apiRequest } from '@/lib/http';
import { PersonAvatar } from './PersonAvatar';

/** Finds people of the organization by name and keeps the chosen ones on top. */
export function PeoplePicker({
    chosen,
    onChange,
    exclude,
    conversationId,
}: {
    chosen: ChatPerson[];
    onChange: (people: ChatPerson[]) => void;
    exclude?: Set<number>;
    /** Only people who can read this conversation. */
    conversationId?: number;
}) {
    const { t } = useTranslation();
    const [query, setQuery] = useState('');
    const [found, setFound] = useState<ChatPerson[] | null>(null);
    const [failed, setFailed] = useState(false);

    useEffect(() => {
        let gone = false;
        const timer = setTimeout(() => {
            const within = conversationId ? `&conversation_id=${conversationId}` : '';
            void apiRequest<{ people: ChatPerson[] }>(`/chat/people?q=${encodeURIComponent(query)}${within}`).then(
                (res) => {
                    if (gone) return;
                    setFailed(!res.ok);
                    if (res.data) setFound(res.data.people ?? []);
                },
            );
        }, 200);
        return () => {
            gone = true;
            clearTimeout(timer);
        };
    }, [conversationId, query]);

    const isChosen = (person: ChatPerson) => chosen.some((one) => one.id === person.id);
    const toggle = (person: ChatPerson) =>
        onChange(isChosen(person) ? chosen.filter((one) => one.id !== person.id) : [...chosen, person]);
    const shown = found?.filter((person) => !exclude?.has(person.id)) ?? [];

    return (
        <div className="space-y-2">
            {chosen.length > 0 && (
                <ul className="flex flex-wrap gap-1.5">
                    {chosen.map((person) => (
                        <li
                            key={person.id}
                            className="flex items-center gap-1 rounded-full bg-[var(--accent-subtle)] py-0.5 pr-1 pl-2.5 text-xs text-[var(--accent-fg)]"
                        >
                            {person.name}
                            <button
                                type="button"
                                className="cursor-pointer rounded-full p-0.5 hover:bg-[var(--bg-hover)]"
                                aria-label={t('chat.removePerson', { name: person.name })}
                                onClick={() => toggle(person)}
                            >
                                <X className="size-3" />
                            </button>
                        </li>
                    ))}
                </ul>
            )}
            <Input
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder={t('chat.findPeople')}
                aria-label={t('chat.findPeople')}
                data-testid="chat-people-search"
            />
            <ul className="h-56 overflow-y-auto" aria-busy={found === null}>
                {failed && <li className="p-2 text-sm text-[var(--danger-fg)]">{t('chat.loadFailed')}</li>}
                {!failed && found !== null && shown.length === 0 && (
                    <li className="p-2 text-sm text-[var(--text-muted)]">{t('chat.noPeople')}</li>
                )}
                {shown.map((person) => (
                    <li key={person.id}>
                        <button
                            type="button"
                            aria-pressed={isChosen(person)}
                            data-testid="chat-person"
                            onClick={() => toggle(person)}
                            className="flex w-full cursor-pointer items-center gap-2.5 rounded-md px-2 py-1.5 text-left text-sm hover:bg-[var(--bg-hover)]"
                        >
                            <PersonAvatar person={person} className="size-7 text-[10px]" />
                            <span className="min-w-0 flex-1 truncate">
                                {person.name}
                                {person.job_title && (
                                    <span className="ml-2 text-xs text-[var(--text-muted)]">{person.job_title}</span>
                                )}
                            </span>
                            {isChosen(person) && <Check className="size-4 text-[var(--accent-fg)]" />}
                        </button>
                    </li>
                ))}
            </ul>
        </div>
    );
}
