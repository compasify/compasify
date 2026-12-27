import { Link } from '@inertiajs/react';
import { Bell, Compass, PenSquare, Plus, Search } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/i18n';
import { waitingCount } from '@/lib/chat/store';
import type { ChatListItem } from '@/lib/chat/types';
import { cn } from '@/lib/utils';
import { ConversationIcon } from './ConversationIcon';
import { conversationTitle } from './names';

export function ChatSidebar({
    conversations,
    currentId,
    onNewChannel,
    onNewMessage,
    onBrowse,
    onSearch,
    onOpen,
    className,
}: {
    conversations: ChatListItem[] | null;
    currentId: number | null;
    onNewChannel: () => void;
    onNewMessage: () => void;
    onBrowse: () => void;
    onSearch: (query: string) => void;
    onOpen: () => void;
    className?: string;
}) {
    const { t } = useTranslation();
    const [query, setQuery] = useState('');
    const [canAsk, setCanAsk] = useState(() => 'Notification' in window && Notification.permission === 'default');
    const list = conversations ?? [];
    const starred = list.filter((item) => item.is_starred);
    const isDirect = (item: ChatListItem) => item.kind === 'direct' || item.kind === 'group';
    // Channels keep their place by name; direct messages show the latest first.
    const channels = list
        .filter((item) => !item.is_starred && !isDirect(item))
        .sort((a, b) => a.name.localeCompare(b.name));
    const direct = list.filter((item) => !item.is_starred && isDirect(item));

    function submit(event: FormEvent) {
        event.preventDefault();
        if (query.trim()) onSearch(query.trim());
    }

    const row = (item: ChatListItem) => {
        const count = waitingCount(item);
        const unread = item.unread > 0 && item.notify !== 'none';
        return (
            <li key={item.id}>
                <Link
                    onClick={onOpen}
                    href={`/chat/${item.id}`}
                    preserveState
                    data-testid={`chat-conversation-${item.id}`}
                    aria-current={item.id === currentId ? 'page' : undefined}
                    className={cn(
                        'flex h-9 items-center gap-2 rounded-md px-2 text-sm text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] aria-[current=page]:bg-[var(--accent-subtle)] aria-[current=page]:text-[var(--accent-fg)]',
                        unread && 'font-semibold text-[var(--text-primary)]',
                    )}
                >
                    <ConversationIcon kind={item.kind} people={item.people} />
                    <span className="min-w-0 flex-1 truncate">{conversationTitle(item, t)}</span>
                    {count > 0 ? (
                        <span
                            data-testid="chat-unread"
                            className="rounded-full bg-[var(--accent-primary)] px-1.5 text-[11px] font-semibold text-white"
                        >
                            <span aria-hidden="true">{count > 99 ? '99+' : count}</span>
                            <span className="sr-only">{t('chat.unreadCount', { count })}</span>
                        </span>
                    ) : (
                        unread && <span className="sr-only">{t('chat.hasUnread')}</span>
                    )}
                </Link>
            </li>
        );
    };

    return (
        <nav
            aria-label={t('chat.conversations')}
            className={cn(
                'flex min-h-0 flex-col border-r border-[var(--border-default)] bg-[var(--bg-surface)]',
                className,
            )}
        >
            <div className="space-y-2 p-3">
                <div className="flex items-center justify-between gap-2">
                    <h1 className="text-base font-semibold">{t('chat.title')}</h1>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        onClick={onNewMessage}
                        aria-label={t('chat.newMessage')}
                        title={t('chat.newMessage')}
                        data-testid="chat-new-message"
                    >
                        <PenSquare className="size-4" />
                    </Button>
                </div>
                <form onSubmit={submit} role="search" className="relative">
                    <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                    <Input
                        value={query}
                        onChange={(event) => setQuery(event.target.value)}
                        placeholder={t('chat.searchMessages')}
                        aria-label={t('chat.searchMessages')}
                        className="pl-8"
                        data-testid="chat-search-input"
                    />
                </form>
            </div>
            <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-2 pb-3">
                {conversations === null ? (
                    <div className="space-y-2 px-2" aria-busy="true">
                        <Skeleton className="h-6" />
                        <Skeleton className="h-6" />
                        <Skeleton className="h-6" />
                    </div>
                ) : (
                    <>
                        {starred.length > 0 && (
                            <section>
                                <Heading>{t('chat.starred')}</Heading>
                                <ul>{starred.map(row)}</ul>
                            </section>
                        )}
                        <section>
                            <Heading action={{ label: t('chat.newChannel'), run: onNewChannel }}>
                                {t('chat.channels')}
                            </Heading>
                            <ul>{channels.map(row)}</ul>
                            <button
                                type="button"
                                onClick={onBrowse}
                                data-testid="chat-browse"
                                className="flex h-9 w-full cursor-pointer items-center gap-2 rounded-md px-2 text-sm text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
                            >
                                <Compass className="size-4" /> {t('chat.browseChannels')}
                            </button>
                        </section>
                        <section>
                            <Heading action={{ label: t('chat.newMessage'), run: onNewMessage }}>
                                {t('chat.directMessages')}
                            </Heading>
                            <ul>{direct.map(row)}</ul>
                        </section>
                    </>
                )}
            </div>
            {canAsk && (
                <button
                    type="button"
                    className="flex cursor-pointer items-center gap-2 border-t border-[var(--border-default)] px-4 py-2.5 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                    onClick={() => void Notification.requestPermission().then(() => setCanAsk(false))}
                >
                    <Bell className="size-4 shrink-0" /> {t('chat.enableNotifications')}
                </button>
            )}
        </nav>
    );
}

function Heading({ children, action }: { children: string; action?: { label: string; run: () => void } }) {
    return (
        <div className="flex h-7 items-center justify-between px-2">
            <h2 className="text-xs font-medium text-[var(--text-muted)]">{children}</h2>
            {action && (
                <button
                    type="button"
                    className="cursor-pointer rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    aria-label={action.label}
                    title={action.label}
                    onClick={action.run}
                >
                    <Plus className="size-4" />
                </button>
            )}
        </div>
    );
}
