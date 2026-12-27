import { ArrowDown, Loader2 } from 'lucide-react';
import { Fragment, type ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { continues, sameDay } from '@/lib/chat/timeline';
import { setReading } from '@/lib/chat/store';
import type { ChatDetails, ChatMessage } from '@/lib/chat/types';
import type { Conversation } from '@/lib/chat/useConversation';
import type { Cards } from '@/lib/chat/usePreviews';
import { type MessageActions, MessageItem, PendingItem } from './MessageItem';

const NEAR_BOTTOM = 80;
const LOAD_MORE_AT = 400;

export function MessageList({
    conversation,
    details,
    me,
    names,
    cards,
    actions,
    editingId,
    focusId,
}: {
    conversation: Conversation;
    details: ChatDetails;
    me: number;
    names: Map<number, string>;
    cards: Cards;
    actions: MessageActions;
    editingId: number | null;
    /** The message the address points at. */
    focusId: number | null;
}) {
    const { t, locale } = useTranslation();
    const { timeline, pending, readBefore, lastSeq, loadMore, markRead, reload } = conversation;
    const { messages, hasOlder, hasNewer } = timeline;
    const box = useRef<HTMLDivElement>(null);
    const content = useRef<HTMLDivElement>(null);
    const atBottom = useRef(focusId === null);
    const before = useRef<{ first: number | undefined; height: number }>({ first: undefined, height: 0 });
    const focused = useRef<number | null>(null);
    const [showJump, setShowJump] = useState(false);
    const waiting = pending.filter((message) => message.parent_id === null);

    // Older messages go in above: the ones being read stay where they are.
    useLayoutEffect(() => {
        const node = box.current;
        if (!node) return;
        const first = messages[0]?.id;
        if (focusId !== null && focused.current !== focusId && messages.length > 0) {
            const target = document.getElementById(`message-${focusId}`);
            if (target) {
                focused.current = focusId;
                atBottom.current = false;
                target.scrollIntoView({ block: 'center' });
            } else if (before.current.first === undefined) {
                // The linked message is gone, so the list opens like any other.
                atBottom.current = true;
            }
        } else if (before.current.first !== undefined && first !== before.current.first && !atBottom.current) {
            node.scrollTop += node.scrollHeight - before.current.height;
        }
        if (atBottom.current && !hasNewer) node.scrollTop = node.scrollHeight;
        before.current = { first, height: node.scrollHeight };
    }, [focusId, hasNewer, messages, waiting.length]);

    useEffect(() => {
        setReading(() => (atBottom.current ? details.id : null));
        return () => setReading(null);
    }, [details.id]);

    const readIfSeen = useCallback(() => {
        if (document.hidden || !atBottom.current || hasNewer || !details.is_member) return;
        if (lastSeq > (details.last_read_seq ?? 0)) markRead(lastSeq);
    }, [details.is_member, details.last_read_seq, hasNewer, lastSeq, markRead]);

    // Waits a moment, so a burst of messages is marked once.
    useEffect(() => {
        const timer = setTimeout(readIfSeen, 400);
        document.addEventListener('visibilitychange', readIfSeen);
        return () => {
            clearTimeout(timer);
            document.removeEventListener('visibilitychange', readIfSeen);
        };
    }, [readIfSeen]);

    // Cards and pictures that load later must not push the newest message out of view.
    useEffect(() => {
        const node = box.current;
        const inner = content.current;
        if (!node || !inner) return;
        const observer = new ResizeObserver(() => {
            if (atBottom.current && !hasNewer) node.scrollTop = node.scrollHeight;
        });
        observer.observe(inner);
        observer.observe(node);
        return () => observer.disconnect();
    }, [hasNewer]);

    const onScroll = () => {
        const node = box.current;
        if (!node) return;
        const fromBottom = node.scrollHeight - node.scrollTop - node.clientHeight;
        const was = atBottom.current;
        atBottom.current = fromBottom < NEAR_BOTTOM && !hasNewer;
        setShowJump(!atBottom.current && (hasNewer || fromBottom > node.clientHeight));
        if (!was && atBottom.current) readIfSeen();
        if (node.scrollTop < LOAD_MORE_AT && hasOlder) void loadMore('older');
        if (fromBottom < LOAD_MORE_AT && hasNewer) void loadMore('newer');
    };

    const toLatest = async () => {
        atBottom.current = true;
        if (hasNewer) await reload();
        if (box.current) box.current.scrollTop = box.current.scrollHeight;
        setShowJump(false);
    };

    const firstNew =
        readBefore === null
            ? undefined
            : messages.find((message) => message.seq > readBefore && message.author?.id !== me && !message.deleted);

    return (
        <div className="relative min-h-0 flex-1">
            <div
                ref={box}
                onScroll={onScroll}
                className="h-full overflow-y-auto overscroll-contain [overflow-anchor:none]"
                data-testid="chat-messages"
                role="log"
                aria-label={t('chat.messages')}
                tabIndex={0}
            >
                <div ref={content} className="flex min-h-full flex-col justify-end py-4">
                    {hasOlder ? (
                        <Loader2
                            className="mx-auto my-3 size-4 animate-spin text-[var(--text-muted)]"
                            aria-hidden="true"
                        />
                    ) : (
                        <p className="px-4 pb-4 text-sm text-[var(--text-muted)]">
                            {t(messages.length === 0 ? 'chat.emptyConversation' : 'chat.conversationStart')}
                        </p>
                    )}
                    {messages.map((message, index) => {
                        const previous: ChatMessage | undefined = messages[index - 1];
                        const newDay = !previous || !sameDay(previous.created_at, message.created_at);
                        const isFirstNew = message === firstNew;
                        return (
                            <Fragment key={message.id}>
                                {newDay && (
                                    <Divider>
                                        {new Date(message.created_at).toLocaleDateString(locale, {
                                            weekday: 'long',
                                            day: 'numeric',
                                            month: 'long',
                                            year: 'numeric',
                                        })}
                                    </Divider>
                                )}
                                {isFirstNew && <Divider danger>{t('chat.newMessages')}</Divider>}
                                <MessageItem
                                    message={message}
                                    me={me}
                                    names={names}
                                    compact={!newDay && !isFirstNew && continues(previous, message)}
                                    highlighted={message.id === focusId}
                                    editing={message.id === editingId}
                                    canPost={details.can_post}
                                    canManage={details.can_manage}
                                    cards={cards}
                                    actions={actions}
                                />
                            </Fragment>
                        );
                    })}
                    {!hasNewer &&
                        waiting.map((message) => (
                            <PendingItem
                                key={message.client_id}
                                message={message}
                                me={me}
                                onRetry={conversation.retry}
                                onDiscard={conversation.discard}
                            />
                        ))}
                </div>
            </div>
            {showJump && (
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="absolute bottom-3 left-1/2 -translate-x-1/2 rounded-full"
                    onClick={() => void toLatest()}
                >
                    <ArrowDown className="size-4" /> {t('chat.jumpToLatest')}
                </Button>
            )}
        </div>
    );
}

function Divider({ danger = false, children }: { danger?: boolean; children: ReactNode }) {
    const line = danger ? 'bg-[var(--danger-fg)]' : 'bg-[var(--border-default)]';
    return (
        <div className="my-2 flex items-center gap-3 px-4" role="separator">
            <span className={`h-px flex-1 ${line}`} />
            <span className={`text-xs font-medium ${danger ? 'text-[var(--danger-fg)]' : 'text-[var(--text-muted)]'}`}>
                {children}
            </span>
            <span className={`h-px flex-1 ${line}`} />
        </div>
    );
}
