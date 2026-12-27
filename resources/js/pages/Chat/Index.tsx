import { Head, router, usePage } from '@inertiajs/react';
import { MessagesSquare } from 'lucide-react';
import { useCallback, useState } from 'react';
import { BrowseChannelsDialog, NewChannelDialog, NewMessageDialog } from '@/components/chat/ChatDialogs';
import { ChatSidebar } from '@/components/chat/ChatSidebar';
import { ConversationView } from '@/components/chat/ConversationView';
import { SearchPanel } from '@/components/chat/MessageResults';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { useChatStore } from '@/lib/chat/store';
import { cn } from '@/lib/utils';
import type { SharedPageProps } from '@/types/auth';

const idIn = (params: URLSearchParams, name: string) => Number(params.get(name)) || null;

export default function ChatIndex({ conversationId }: { conversationId: number | null }) {
    const { t } = useTranslation();
    const page = usePage<SharedPageProps>();
    const { conversations } = useChatStore();
    const me = page.props.auth?.user?.id ?? 0;
    const params = new URLSearchParams(page.url.split('?')[1] ?? '');
    const [dialog, setDialog] = useState<'channel' | 'message' | 'browse' | null>(null);
    const [search, setSearch] = useState<string | null>(null);
    const closeSearch = useCallback(() => setSearch(null), []);

    const open = (id: number) => {
        setDialog(null);
        setSearch(null);
        router.visit(`/chat/${id}`, { preserveState: true });
    };
    const dialogProps = { onClose: () => setDialog(null), onOpen: open };

    return (
        <AppShell fullBleed="viewport">
            <Head title={t('chat.title')} />
            <main className="relative flex min-h-0 min-w-0 flex-1">
                <ChatSidebar
                    conversations={conversations}
                    currentId={conversationId}
                    onNewChannel={() => setDialog('channel')}
                    onNewMessage={() => setDialog('message')}
                    onBrowse={() => setDialog('browse')}
                    onSearch={setSearch}
                    onOpen={closeSearch}
                    className={cn('w-full shrink-0 lg:flex lg:w-64', conversationId !== null && 'hidden')}
                />
                {conversationId !== null ? (
                    <ConversationView
                        key={conversationId}
                        id={conversationId}
                        me={me}
                        focusId={idIn(params, 'message')}
                        threadId={idIn(params, 'thread')}
                        search={search}
                        onCloseSearch={closeSearch}
                    />
                ) : (
                    <div className="hidden flex-1 flex-col items-center justify-center gap-3 p-6 text-center lg:flex">
                        <MessagesSquare className="size-8 text-[var(--text-muted)]" />
                        <h2 className="text-base font-semibold">{t('chat.welcome')}</h2>
                        <p className="max-w-sm text-sm text-[var(--text-secondary)]">{t('chat.welcomeHelp')}</p>
                        <div className="flex gap-2">
                            <Button type="button" onClick={() => setDialog('message')}>
                                {t('chat.newMessage')}
                            </Button>
                            <Button type="button" variant="outline" onClick={() => setDialog('browse')}>
                                {t('chat.browseChannels')}
                            </Button>
                        </div>
                    </div>
                )}
                {conversationId === null && search !== null && (
                    <SearchPanel query={search} conversationId={null} conversationName="" onClose={closeSearch} />
                )}
            </main>
            {dialog === 'channel' && <NewChannelDialog {...dialogProps} />}
            {dialog === 'message' && <NewMessageDialog {...dialogProps} />}
            {dialog === 'browse' && <BrowseChannelsDialog {...dialogProps} />}
        </AppShell>
    );
}
