import { Link, router } from '@inertiajs/react';
import { ArrowLeft, Info, Loader2, Pin, Star } from 'lucide-react';
import { useCallback, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { serverMessage } from '@/i18n/server-messages';
import { openIssueCreate } from '@/layouts/AppShell';
import { plainText, withoutMentions } from '@/lib/chat/references';
import { refreshChat } from '@/lib/chat/store';
import type { ChatDetails, ChatMessage } from '@/lib/chat/types';
import { type Conversation, useConversation } from '@/lib/chat/useConversation';
import { usePreviews } from '@/lib/chat/usePreviews';
import { apiRequest } from '@/lib/http';
import { ChatComposer } from './ChatComposer';
import { Confirm } from './Confirm';
import { ConversationIcon } from './ConversationIcon';
import { DetailsPanel } from './DetailsPanel';
import type { MessageActions } from './MessageItem';
import { MessageList } from './MessageList';
import { PinsPanel, SearchPanel } from './MessageResults';
import { conversationTitle } from './names';
import { ThreadPanel } from './ThreadPanel';
import { useTyping } from './useTyping';

const MAX_SUMMARY = 200;

export function ConversationView({
    id,
    me,
    focusId,
    threadId,
    search,
    onCloseSearch,
}: {
    id: number;
    me: number;
    focusId: number | null;
    threadId: number | null;
    search: string | null;
    onCloseSearch: () => void;
}) {
    const { t } = useTranslation();
    // A reply is found in its thread, so the list opens around the message it answers.
    const conversation = useConversation(me, id, focusId && (threadId ?? focusId), threadId);
    const { details, detailsFailed, gone, status, reload, reloadDetails } = conversation;

    if (gone || status === 'failed' || (detailsFailed && !details)) {
        return (
            <div className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center">
                <p className="text-sm text-[var(--text-secondary)]">{t(gone ? 'chat.gone' : 'chat.loadFailed')}</p>
                <div className="flex gap-2">
                    {!gone && (
                        <Button
                            type="button"
                            onClick={() => {
                                void reload();
                                void reloadDetails();
                            }}
                        >
                            {t('chat.retry')}
                        </Button>
                    )}
                    <Button variant="outline" asChild>
                        <Link href="/chat">{t('chat.backToList')}</Link>
                    </Button>
                </div>
            </div>
        );
    }
    if (!details || status === 'loading') {
        return (
            <div className="flex flex-1 items-center justify-center" aria-busy="true">
                <Loader2 className="size-5 animate-spin text-[var(--text-muted)]" />
            </div>
        );
    }
    return (
        <OpenConversation
            conversation={conversation}
            details={details}
            me={me}
            focusId={focusId}
            threadId={threadId}
            search={search}
            onCloseSearch={onCloseSearch}
        />
    );
}

function OpenConversation({
    conversation,
    details,
    me,
    focusId,
    threadId,
    search,
    onCloseSearch,
}: {
    conversation: Conversation;
    details: ChatDetails;
    me: number;
    focusId: number | null;
    threadId: number | null;
    search: string | null;
    onCloseSearch: () => void;
}) {
    const { t, locale } = useTranslation();
    const [panel, setPanel] = useState<'details' | 'pins' | null>(null);
    const [editingId, setEditingId] = useState<number | null>(null);
    const [deleting, setDeleting] = useState<ChatMessage | null>(null);
    const [sharing, setSharing] = useState<ChatMessage | null>(null);
    const { present, typing, sendTyping } = useTyping(details.id, me);
    const { absorb, timeline, thread, reloadDetails } = conversation;

    const people = details.members.filter((member) => member.id !== me);
    const title = conversationTitle({ ...details, people }, t);
    const names = useMemo(() => new Map(details.members.map((member) => [member.id, member.name])), [details.members]);
    const visible = useMemo(
        () => [...timeline.messages, ...(thread ? [thread.parent, ...thread.replies] : [])],
        [thread, timeline.messages],
    );
    const cards = usePreviews(visible);

    const openThread = useCallback(
        (parent: number | null) => {
            setPanel(null);
            onCloseSearch();
            router.visit(`/chat/${details.id}${parent ? `?thread=${parent}` : ''}`, {
                preserveState: true,
                preserveScroll: true,
                replace: parent === null,
            });
        },
        [details.id, onCloseSearch],
    );

    const change = useCallback(
        async (url: string, method: 'PUT' | 'PATCH' | 'DELETE' | 'POST', body?: unknown): Promise<boolean> => {
            const res = await apiRequest<{ message: ChatMessage }>(url, {
                method,
                body,
                fallbackError: t('chat.actionFailed'),
            });
            if (res.ok && res.data) absorb([res.data.message]);
            else toast.error(serverMessage(res.error ?? '', locale));
            return res.ok;
        },
        [absorb, locale, t],
    );

    const startIssue = useCallback(
        (message: ChatMessage) => {
            if (!message.body) return;
            const text = plainText(message.body);
            const [firstLine = ''] = text.split('\n');
            const address = `${window.location.origin}/chat/${message.conversation_id}?message=${message.id}${message.parent_id ? `&thread=${message.parent_id}` : ''}`;
            openIssueCreate({
                projectId: details.project_id ?? undefined,
                summary: firstLine.slice(0, MAX_SUMMARY),
                description_json: {
                    type: 'doc',
                    content: [
                        ...(withoutMentions(message.body).content ?? []),
                        {
                            type: 'paragraph',
                            content: [
                                {
                                    type: 'text',
                                    text: t('chat.fromMessage'),
                                    marks: [{ type: 'link', attrs: { href: address } }],
                                },
                            ],
                        },
                    ],
                },
                redirect_back: true,
                onCreated: (issueId) => {
                    if (issueId) void change(`/chat/messages/${message.id}/issues`, 'POST', { issue_id: issueId });
                },
            });
        },
        [change, details.project_id, t],
    );

    const isRestricted = details.kind === 'private' || details.kind === 'direct' || details.kind === 'group';
    const actions = useMemo<MessageActions>(
        () => ({
            react: (message, emoji, on) => void change(`/chat/messages/${message.id}/reactions`, 'PUT', { emoji, on }),
            edit: (message, body) => change(`/chat/messages/${message.id}`, 'PATCH', { body_json: body }),
            pin: (message, pinned) => void change(`/chat/messages/${message.id}/pin`, 'PUT', { pinned }),
            remove: setDeleting,
            copyLink: (message) => {
                const thread_ = message.parent_id ? `&thread=${message.parent_id}` : '';
                void navigator.clipboard
                    .writeText(
                        `${window.location.origin}/chat/${message.conversation_id}?message=${message.id}${thread_}`,
                    )
                    .then(
                        () => toast.success(t('chat.linkCopied')),
                        () => toast.error(t('chat.actionFailed')),
                    );
            },
            createIssue: (message) => (isRestricted ? setSharing(message) : startIssue(message)),
            openThread: (message) => openThread(message.id),
            startEdit: setEditingId,
        }),
        [change, isRestricted, openThread, startIssue, t],
    );

    const editLast = () => {
        const mine = timeline.messages.findLast((message) => message.author?.id === me && !message.deleted);
        if (mine) setEditingId(mine.id);
        return mine !== undefined;
    };

    async function join() {
        const res = await apiRequest(`/chat/${details.id}/join`, {
            method: 'POST',
            fallbackError: t('chat.actionFailed'),
        });
        if (!res.ok) return toast.error(serverMessage(res.error ?? '', locale));
        void reloadDetails();
        void refreshChat();
    }

    async function star() {
        await apiRequest(`/chat/${details.id}/membership`, {
            method: 'PATCH',
            body: { is_starred: !details.is_starred },
        });
        void reloadDetails();
        void refreshChat();
    }

    const togglePanel = (next: 'details' | 'pins') => {
        onCloseSearch();
        if (threadId) openThread(null);
        setPanel(panel === next ? null : next);
    };

    return (
        <div className="relative flex min-w-0 flex-1">
            <section className="flex min-w-0 flex-1 flex-col" aria-label={title}>
                <header className="flex h-14 shrink-0 items-center gap-2 border-b border-[var(--border-default)] px-3 sm:px-4">
                    <Button variant="ghost" size="icon" asChild className="lg:hidden">
                        <Link href="/chat" preserveState aria-label={t('chat.backToList')}>
                            <ArrowLeft className="size-4" />
                        </Link>
                    </Button>
                    <ConversationIcon kind={details.kind} people={people} />
                    <div className="min-w-0 flex-1">
                        <h2 className="truncate text-sm font-semibold">{title}</h2>
                        {(details.topic || present.length > 0) && (
                            <p className="truncate text-xs text-[var(--text-muted)]">
                                {details.topic ||
                                    t('chat.alsoHere', { names: present.map((one) => one.name).join(', ') })}
                            </p>
                        )}
                    </div>
                    {details.is_member && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            aria-pressed={details.is_starred}
                            aria-label={t('chat.star')}
                            title={t('chat.star')}
                            onClick={() => void star()}
                        >
                            <Star className={details.is_starred ? 'size-4 fill-amber-400 text-amber-400' : 'size-4'} />
                        </Button>
                    )}
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={t('chat.pinnedMessages')}
                        title={t('chat.pinnedMessages')}
                        aria-pressed={panel === 'pins'}
                        onClick={() => togglePanel('pins')}
                    >
                        <Pin className="size-4" />
                    </Button>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={t('chat.details')}
                        title={t('chat.details')}
                        aria-pressed={panel === 'details'}
                        data-testid="chat-details"
                        onClick={() => togglePanel('details')}
                    >
                        <Info className="size-4" />
                    </Button>
                </header>
                <MessageList
                    conversation={conversation}
                    details={details}
                    me={me}
                    names={names}
                    cards={cards}
                    actions={actions}
                    editingId={editingId}
                    focusId={focusId && (threadId ?? focusId)}
                />
                <div className="shrink-0 px-3 pb-2 sm:px-4">
                    {details.can_post ? (
                        <ChatComposer
                            me={me}
                            conversationId={details.id}
                            place={String(details.id)}
                            label={t('chat.writePlaceholder', { name: title })}
                            autoFocus={threadId === null && window.matchMedia('(pointer: fine)').matches}
                            onSend={(body, files) => {
                                sendTyping(false);
                                conversation.send(body, files, null);
                            }}
                            onTyping={() => sendTyping(true)}
                            onEditLast={editLast}
                        />
                    ) : (
                        <div className="flex flex-wrap items-center justify-center gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 text-sm">
                            <span>{t(details.archived ? 'chat.archivedNotice' : 'chat.notJoined')}</span>
                            {!details.archived && (
                                <Button type="button" size="sm" onClick={() => void join()} data-testid="chat-join">
                                    {t('chat.join')}
                                </Button>
                            )}
                        </div>
                    )}
                    <p className="h-5 truncate px-1 pt-1 text-xs text-[var(--text-muted)]" aria-live="polite">
                        {typing.length > 0 &&
                            t(typing.length === 1 ? 'chat.isTyping' : 'chat.areTyping', { names: typing.join(', ') })}
                    </p>
                </div>
            </section>
            {search !== null ? (
                <SearchPanel
                    query={search}
                    conversationId={details.id}
                    conversationName={title}
                    onClose={onCloseSearch}
                />
            ) : threadId !== null ? (
                <ThreadPanel
                    conversation={conversation}
                    details={details}
                    threadId={threadId}
                    me={me}
                    names={names}
                    cards={cards}
                    actions={actions}
                    editingId={editingId}
                    focusId={focusId}
                    onClose={() => openThread(null)}
                />
            ) : panel === 'pins' ? (
                <PinsPanel conversationId={details.id} onClose={() => setPanel(null)} />
            ) : panel === 'details' ? (
                <DetailsPanel
                    key={`${details.name}\n${details.topic}`}
                    details={details}
                    me={me}
                    onChanged={() => void reloadDetails()}
                    onClose={() => setPanel(null)}
                />
            ) : null}
            <Confirm
                open={deleting !== null}
                title={t('chat.deleteTitle')}
                text={t('chat.deleteHelp')}
                action={t('chat.deleteMessage')}
                danger
                onClose={() => setDeleting(null)}
                onConfirm={() => deleting && void change(`/chat/messages/${deleting.id}`, 'DELETE')}
            />
            <Confirm
                open={sharing !== null}
                title={t('chat.shareTitle')}
                text={t('chat.shareHelp')}
                action={t('chat.continue')}
                onClose={() => setSharing(null)}
                onConfirm={() => sharing && startIssue(sharing)}
            />
        </div>
    );
}
