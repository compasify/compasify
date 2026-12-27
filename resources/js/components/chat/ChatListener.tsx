import { usePage } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import { useEffect, useRef } from 'react';
import { useTranslation } from '@/i18n';
import { receiveSignal, refreshStaleChat, useChatStore } from '@/lib/chat/store';
import type { ChatListItem, ChatSignal } from '@/lib/chat/types';
import type { SharedPageProps } from '@/types/auth';
import { conversationTitle } from './names';

/** Keeps the conversation list current on every page and announces messages while the tab is hidden. */
export function ChatListener() {
    const { auth } = usePage<SharedPageProps>().props;
    const me = auth?.user?.id ?? null;
    const organizationId = auth?.activeOrganization?.id ?? null;
    if (me === null || organizationId === null || auth?.isGuest === true) return null;
    return <Listener key={`${me}:${organizationId}`} me={me} organizationId={organizationId} />;
}

function Listener({ me, organizationId }: { me: number; organizationId: number }) {
    const { t } = useTranslation();
    const { conversations } = useChatStore();
    const known = useRef<ChatListItem[] | null>(null);
    known.current = conversations;

    useEffect(() => refreshStaleChat(organizationId), [organizationId]);

    const { channel } = useEcho<ChatSignal>(
        `users.${me}`,
        'ChatChanged',
        (signal) => {
            receiveSignal(signal, me);
            if (signal.what === 'sent' && signal.author_id !== me) announce(signal);
        },
        [me, t],
    );

    function announce(signal: ChatSignal) {
        if (!document.hidden || !('Notification' in window) || Notification.permission !== 'granted') return;
        const item = known.current?.find((one) => one.id === signal.conversation_id);
        const mentioned = signal.mentioned_user_ids.includes(me);
        const direct = item?.kind === 'direct' || item?.kind === 'group';
        if (!item || item.notify === 'none' || !(mentioned || (direct && item.notify === 'all'))) return;
        const name = conversationTitle(item, t);
        // The tag keeps several open tabs from showing the same message more than once.
        const shown = new Notification(t(mentioned ? 'chat.notifyMention' : 'chat.notifyMessage', { name }), {
            tag: `chat-${signal.conversation_id}-${signal.seq}`,
        });
        shown.onclick = () => {
            window.focus();
            window.location.assign(`/chat/${signal.conversation_id}`);
        };
    }

    // Signals sent before the channel is joined are lost: on every page, and again after each lost
    // connection. So everything is asked for once it is joined, not when the connection is back.
    useEffect(() => {
        channel()?.subscribed(() => receiveSignal(null, me));
    }, [channel, me]);

    useEffect(() => {
        const catchUp = () => receiveSignal(null, me);
        const onVisible = () => {
            if (!document.hidden) catchUp();
        };
        document.addEventListener('visibilitychange', onVisible);
        window.addEventListener('online', catchUp);
        return () => {
            document.removeEventListener('visibilitychange', onVisible);
            window.removeEventListener('online', catchUp);
        };
    }, [me]);

    return null;
}
