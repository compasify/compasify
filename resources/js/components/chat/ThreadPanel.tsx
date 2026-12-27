import { Loader2 } from 'lucide-react';
import { useEffect, useRef } from 'react';
import { useTranslation } from '@/i18n';
import type { ChatDetails } from '@/lib/chat/types';
import type { Conversation } from '@/lib/chat/useConversation';
import { type Cards } from '@/lib/chat/usePreviews';
import { apiRequest } from '@/lib/http';
import { ChatComposer } from './ChatComposer';
import { type MessageActions, MessageItem, PendingItem } from './MessageItem';
import { SidePanel } from './SidePanel';

export function ThreadPanel({
    conversation,
    details,
    threadId,
    me,
    names,
    cards,
    actions,
    editingId,
    focusId,
    onClose,
}: {
    conversation: Conversation;
    details: ChatDetails;
    threadId: number;
    me: number;
    names: Map<number, string>;
    cards: Cards;
    actions: MessageActions;
    editingId: number | null;
    focusId: number | null;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const box = useRef<HTMLDivElement>(null);
    const { thread, threadFailed } = conversation;
    const waiting = conversation.pending.filter((message) => message.parent_id === threadId);
    const count = (thread?.replies.length ?? 0) + waiting.length;

    useEffect(() => {
        const target = focusId ? document.getElementById(`thread-message-${focusId}`) : null;
        if (target) target.scrollIntoView({ block: 'center' });
        else if (box.current) box.current.scrollTop = box.current.scrollHeight;
    }, [count, focusId]);

    // Someone reading the thread needs no notification about it.
    useEffect(() => {
        if (count > 0 && !document.hidden) {
            void apiRequest(`/chat/${details.id}/read`, { method: 'PUT', body: { thread_id: threadId } });
        }
    }, [count, details.id, threadId]);

    const shared = {
        me,
        names,
        cards,
        actions,
        inThread: true,
        canPost: details.can_post,
        canManage: details.can_manage,
    };

    return (
        <SidePanel title={t('chat.thread')} onClose={onClose}>
            <div ref={box} className="min-h-0 flex-1 overflow-y-auto py-3" data-testid="chat-thread">
                {threadFailed && <p className="px-4 text-sm text-[var(--danger-fg)]">{t('chat.loadFailed')}</p>}
                {!thread && !threadFailed && (
                    <Loader2 className="mx-auto my-6 size-5 animate-spin text-[var(--text-muted)]" />
                )}
                {thread && (
                    <>
                        <MessageItem message={thread.parent} editing={editingId === thread.parent.id} {...shared} />
                        <div className="my-2 border-t border-[var(--border-default)]" />
                        {thread.replies.map((reply) => (
                            <MessageItem
                                key={reply.id}
                                message={reply}
                                highlighted={reply.id === focusId}
                                editing={editingId === reply.id}
                                {...shared}
                            />
                        ))}
                        {waiting.map((message) => (
                            <PendingItem
                                key={message.client_id}
                                message={message}
                                me={me}
                                onRetry={conversation.retry}
                                onDiscard={conversation.discard}
                            />
                        ))}
                    </>
                )}
            </div>
            {thread && !thread.parent.deleted && details.can_post && (
                <div className="p-3">
                    <ChatComposer
                        key={threadId}
                        me={me}
                        conversationId={details.id}
                        place={`${details.id}.${threadId}`}
                        label={t('chat.replyPlaceholder')}
                        autoFocus
                        onSend={(body, files) => conversation.send(body, files, threadId)}
                    />
                </div>
            )}
        </SidePanel>
    );
}
