import { useEchoPresence } from '@laravel/echo-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { PresenceMember } from '@/types/issue';

const SEND_EVERY_MS = 2_000;
const SHOWN_FOR_MS = 4_000;

/** Who else has the conversation open and who is writing. Nothing here is stored. */
export function useTyping(conversationId: number, me: number) {
    const { channel } = useEchoPresence(`chat.${conversationId}`);
    const [present, setPresent] = useState<PresenceMember[]>([]);
    const [writing, setWriting] = useState<number[]>([]);
    const lastSent = useRef(0);

    useEffect(() => {
        const joined = channel();
        if (!joined) return;
        const timers = new Map<number, ReturnType<typeof setTimeout>>();
        const stop = (id: number) => {
            clearTimeout(timers.get(id));
            timers.delete(id);
            setWriting((now) => now.filter((one) => one !== id));
        };
        joined
            .here((list: PresenceMember[]) => setPresent(list))
            .joining((member: PresenceMember) =>
                setPresent((list) => [...list.filter((one) => Number(one.id) !== Number(member.id)), member]),
            )
            .leaving((member: PresenceMember) => {
                setPresent((list) => list.filter((one) => Number(one.id) !== Number(member.id)));
                stop(Number(member.id));
            })
            .listenForWhisper('typing', ({ id, on }: { id?: unknown; on?: unknown }) => {
                if (typeof id !== 'number') return;
                if (on === false) return stop(id);
                clearTimeout(timers.get(id));
                timers.set(
                    id,
                    setTimeout(() => stop(id), SHOWN_FOR_MS),
                );
                setWriting((now) => (now.includes(id) ? now : [...now, id]));
            });
        return () => {
            for (const timer of timers.values()) clearTimeout(timer);
            setWriting([]);
            setPresent([]);
        };
    }, [channel]);

    const sendTyping = useCallback(
        (on: boolean) => {
            const now = Date.now();
            if (on && now - lastSent.current < SEND_EVERY_MS) return;
            lastSent.current = on ? now : 0;
            channel()?.whisper('typing', { id: me, on });
        },
        [channel, me],
    );

    const others = present.filter((member) => Number(member.id) !== me);
    return {
        present: others,
        // Names come from the server's member list, not from what another browser claims.
        typing: others.filter((member) => writing.includes(Number(member.id))).map((member) => member.name),
        sendTyping,
    };
}
