import {
    AlertCircle,
    ListPlus,
    Link2,
    MessageSquareReply,
    MoreHorizontal,
    Pencil,
    Pin,
    PinOff,
    SmilePlus,
    Trash2,
} from 'lucide-react';
import { type ComponentProps, memo, type ReactNode, useMemo, useState } from 'react';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import { serverMessage } from '@/i18n/server-messages';
import { referencesOf } from '@/lib/chat/references';
import type { ChatMessage, ChatNode, PendingMessage } from '@/lib/chat/types';
import { type Cards, cardsOf } from '@/lib/chat/usePreviews';
import { cn } from '@/lib/utils';
import { ChatComposer } from './ChatComposer';
import { EmojiPicker } from './EmojiPicker';
import { MessageBody } from './MessageBody';
import { FileCards, ReferenceCards } from './MessageCards';
import { PersonAvatar } from './PersonAvatar';

const ACTION = 'size-7 rounded';

export interface MessageActions {
    react: (message: ChatMessage, emoji: string, on: boolean) => void;
    edit: (message: ChatMessage, body: ChatNode) => Promise<boolean>;
    pin: (message: ChatMessage, pinned: boolean) => void;
    remove: (message: ChatMessage) => void;
    copyLink: (message: ChatMessage) => void;
    createIssue: (message: ChatMessage) => void;
    openThread: (message: ChatMessage) => void;
    startEdit: (id: number | null) => void;
}

export const MessageItem = memo(function MessageItem({
    message,
    me,
    names,
    compact = false,
    inThread = false,
    highlighted = false,
    editing = false,
    canPost,
    canManage,
    cards,
    actions,
}: {
    message: ChatMessage;
    me: number;
    /** Names of the members, for who reacted. */
    names: Map<number, string>;
    compact?: boolean;
    inThread?: boolean;
    highlighted?: boolean;
    editing?: boolean;
    canPost: boolean;
    canManage: boolean;
    cards: Cards;
    actions: MessageActions;
}) {
    const { t, locale } = useTranslation();
    const [saving, setSaving] = useState(false);
    const references = useMemo(() => referencesOf(message.body, window.location.origin), [message.body]);
    const shown = cardsOf(message, references, cards);
    const time = new Date(message.created_at);
    const clock = time.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' });
    const fullTime = time.toLocaleString(locale);
    const mine = message.author?.id === me;
    const showReplies = !inThread && message.reply_count > 0;

    return (
        <article
            id={`${inThread ? 'thread-' : ''}message-${message.id}`}
            data-testid="chat-message"
            data-message-id={message.id}
            // Touch screens have no hover: a tap focuses the message, which shows its buttons.
            tabIndex={-1}
            aria-label={`${message.author?.name ?? t('chat.formerMember')}, ${fullTime}`}
            className={cn(
                'group relative flex gap-2.5 px-4 outline-none hover:bg-[var(--bg-hover)] focus-within:bg-[var(--bg-hover)]',
                compact ? 'py-0.5' : 'pt-2 pb-0.5',
                highlighted && 'bg-[var(--warning-bg)] hover:bg-[var(--warning-bg)]',
            )}
        >
            <div className="w-9 shrink-0">
                {compact ? (
                    <time
                        dateTime={message.created_at}
                        title={fullTime}
                        className="invisible block pt-0.5 text-right text-[10px] text-[var(--text-muted)] group-hover:visible"
                    >
                        {clock}
                    </time>
                ) : (
                    <PersonAvatar person={message.author} />
                )}
            </div>
            <div className="min-w-0 flex-1">
                {!compact && (
                    <div className="flex items-baseline gap-2">
                        <span className="truncate text-sm font-semibold">
                            {message.author?.name ?? t('chat.formerMember')}
                        </span>
                        <time
                            dateTime={message.created_at}
                            title={fullTime}
                            className="shrink-0 text-xs text-[var(--text-muted)]"
                        >
                            {clock}
                        </time>
                    </div>
                )}
                {message.pinned && (
                    <p className="flex items-center gap-1 text-xs text-[var(--text-muted)]">
                        <Pin className="size-3" /> {t('chat.pinned')}
                    </p>
                )}
                {message.deleted ? (
                    <p className="text-sm text-[var(--text-muted)] italic">{t('chat.deletedMessage')}</p>
                ) : editing ? (
                    <div className="my-1">
                        <ChatComposer
                            me={me}
                            conversationId={message.conversation_id}
                            initial={message.body}
                            label={t('chat.editMessage')}
                            allowFiles={false}
                            autoFocus
                            busy={saving}
                            onCancel={() => actions.startEdit(null)}
                            onSend={(body) => {
                                setSaving(true);
                                void actions.edit(message, body).then((saved) => {
                                    setSaving(false);
                                    if (saved) actions.startEdit(null);
                                });
                            }}
                        />
                    </div>
                ) : (
                    <>
                        {message.body?.content?.some((block) => block.content?.length) && (
                            <MessageBody body={message.body} me={me} />
                        )}
                        {message.edited && (
                            <span className="text-[11px] text-[var(--text-muted)]">{t('chat.edited')}</span>
                        )}
                        <FileCards files={message.attachments} />
                        <ReferenceCards {...shown} />
                    </>
                )}
                {message.reactions.length > 0 && (
                    <div className="mt-1 flex flex-wrap items-center gap-1">
                        {message.reactions.map(({ emoji, user_ids }) => {
                            const on = user_ids.includes(me);
                            const who = user_ids.map((id) => names.get(id) ?? t('chat.formerMember')).join(', ');
                            return (
                                <button
                                    key={emoji}
                                    type="button"
                                    disabled={!canPost}
                                    aria-pressed={on}
                                    aria-label={`${emoji} ${who}`}
                                    title={who}
                                    data-testid="chat-reaction"
                                    onClick={() => actions.react(message, emoji, !on)}
                                    className="flex h-6 cursor-pointer items-center gap-1 rounded-full border border-[var(--border-default)] bg-[var(--bg-surface)] px-2 text-xs hover:border-[var(--border-strong)] disabled:cursor-default aria-pressed:border-[var(--accent-primary)] aria-pressed:bg-[var(--accent-subtle)]"
                                >
                                    <span>{emoji}</span>
                                    <span className="tabular-nums">{user_ids.length}</span>
                                </button>
                            );
                        })}
                    </div>
                )}
                {showReplies && (
                    <button
                        type="button"
                        data-testid="chat-open-thread"
                        className="mt-1 flex cursor-pointer items-center gap-2 rounded py-0.5 text-xs font-medium text-[var(--accent-fg)] hover:underline"
                        onClick={() => actions.openThread(message)}
                    >
                        <MessageSquareReply className="size-3.5" />
                        {t(message.reply_count === 1 ? 'chat.oneReply' : 'chat.replies', {
                            count: message.reply_count,
                        })}
                        {message.last_reply_at && (
                            <span className="font-normal text-[var(--text-muted)]">
                                {new Date(message.last_reply_at).toLocaleString(locale, {
                                    day: 'numeric',
                                    month: 'numeric',
                                    hour: '2-digit',
                                    minute: '2-digit',
                                })}
                            </span>
                        )}
                    </button>
                )}
            </div>
            {!message.deleted && !editing && (
                <div className="absolute -top-3 right-4 z-10 flex rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] p-0.5 opacity-0 shadow-[var(--shadow-sm)] group-focus-within:opacity-100 group-hover:opacity-100 has-data-[state=open]:opacity-100 pointer-coarse:group-not-focus-within:pointer-events-none">
                    {canPost && (
                        <EmojiPicker
                            onPick={(emoji) =>
                                actions.react(
                                    message,
                                    emoji,
                                    !message.reactions.some((one) => one.emoji === emoji && one.user_ids.includes(me)),
                                )
                            }
                        >
                            <Action label={t('chat.addReaction')}>
                                <SmilePlus className="size-4" />
                            </Action>
                        </EmojiPicker>
                    )}
                    {!inThread && (
                        <Action label={t('chat.replyInThread')} onClick={() => actions.openThread(message)}>
                            <MessageSquareReply className="size-4" />
                        </Action>
                    )}
                    {canPost && (
                        <Action label={t('chat.createIssue')} onClick={() => actions.createIssue(message)}>
                            <ListPlus className="size-4" />
                        </Action>
                    )}
                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <Action label={t('chat.moreActions')}>
                                <MoreHorizontal className="size-4" />
                            </Action>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="end">
                            <DropdownMenuItem onSelect={() => actions.copyLink(message)}>
                                <Link2 className="size-4" /> {t('chat.copyLink')}
                            </DropdownMenuItem>
                            {canPost && (
                                <DropdownMenuItem onSelect={() => actions.pin(message, !message.pinned)}>
                                    {message.pinned ? <PinOff className="size-4" /> : <Pin className="size-4" />}
                                    {t(message.pinned ? 'chat.unpin' : 'chat.pin')}
                                </DropdownMenuItem>
                            )}
                            {mine && canPost && (
                                <DropdownMenuItem onSelect={() => actions.startEdit(message.id)}>
                                    <Pencil className="size-4" /> {t('chat.editMessage')}
                                </DropdownMenuItem>
                            )}
                            {(mine || canManage) && (
                                <DropdownMenuItem
                                    className="text-[var(--danger-fg)]"
                                    onSelect={() => actions.remove(message)}
                                >
                                    <Trash2 className="size-4" /> {t('chat.deleteMessage')}
                                </DropdownMenuItem>
                            )}
                        </DropdownMenuContent>
                    </DropdownMenu>
                </div>
            )}
        </article>
    );
});

function Action({ label, children, ...props }: { label: string; children: ReactNode } & ComponentProps<typeof Button>) {
    return (
        <Button
            type="button"
            variant="ghost"
            size="icon"
            className={ACTION}
            aria-label={label}
            title={label}
            {...props}
        >
            {children}
        </Button>
    );
}

export function PendingItem({
    message,
    me,
    onRetry,
    onDiscard,
}: {
    message: PendingMessage;
    me: number;
    onRetry: (message: PendingMessage) => void;
    onDiscard: (message: PendingMessage) => void;
}) {
    const { t, locale } = useTranslation();
    return (
        <div className="px-4 py-1 pl-[3.875rem]" data-testid="chat-pending">
            <div className={cn(message.failed === null && 'opacity-60')}>
                <MessageBody body={message.body} me={me} />
                <FileCards files={message.files} />
            </div>
            {message.failed !== null && (
                <div role="alert" className="mt-1 flex flex-wrap items-center gap-2 text-xs text-[var(--danger-fg)]">
                    <AlertCircle className="size-3.5" />
                    <span>{message.failed.trim() ? serverMessage(message.failed, locale) : t('chat.sendFailed')}</span>
                    <Button type="button" variant="outline" size="sm" onClick={() => onRetry(message)}>
                        {t('chat.retry')}
                    </Button>
                    <Button type="button" variant="ghost" size="sm" onClick={() => onDiscard(message)}>
                        {t('chat.discard')}
                    </Button>
                </div>
            )}
        </div>
    );
}
