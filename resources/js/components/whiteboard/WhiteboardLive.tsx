import { useEcho, useEchoPresence } from '@laravel/echo-react';
import { MousePointer2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { cn, getInitials } from '@/lib/utils';
import { type Point, toBoard, type View } from '@/lib/whiteboard/elements';
import type { PresenceMember } from '@/types/issue';

const SEND_EVERY = 80;
const HUES = ['#e11d48', '#2563eb', '#059669', '#d97706', '#7c3aed', '#0d9488', '#db2777', '#4f46e5'];
const hueOf = (id: number) => HUES[Math.abs(id) % HUES.length];

interface Cursor {
    id: number;
    /** Where the pointer is on the board; missing once it has left. */
    x?: number;
    y?: number;
}

/** Who else has the board open, where they point, and word of what they changed. */
export function WhiteboardLive({
    roomId,
    me,
    canvas,
    view,
    viewRef,
    showCursors,
    onChanged,
    onShow,
    className,
}: {
    roomId: number;
    me: number;
    canvas: React.RefObject<HTMLDivElement | null>;
    view: View;
    viewRef: React.RefObject<View>;
    showCursors: boolean;
    onChanged: (version: number | null) => void;
    onShow: (at: Point) => void;
    className?: string;
}) {
    const { t } = useTranslation();
    const name = `whiteboard-rooms.${roomId}`;
    const { channel } = useEchoPresence(name);
    const [members, setMembers] = useState<PresenceMember[]>([]);
    const [cursors, setCursors] = useState<Record<number, Point>>({});

    useEcho<{ version: number | null }>(name, 'WhiteboardChanged', (event) => onChanged(event.version), [onChanged]);

    useEffect(() => {
        const joined = channel();
        if (!joined) return;
        const drop = (id: number) =>
            setCursors((now) => {
                const { [id]: _gone, ...rest } = now;
                return rest;
            });
        joined
            .here((list: PresenceMember[]) => setMembers(list))
            .joining((member: PresenceMember) =>
                setMembers((list) => [...list.filter((m) => Number(m.id) !== Number(member.id)), member]),
            )
            .leaving((member: PresenceMember) => {
                setMembers((list) => list.filter((m) => Number(m.id) !== Number(member.id)));
                drop(Number(member.id));
            })
            .listenForWhisper('cursor', ({ id, x, y }: Cursor) => {
                if (typeof id !== 'number') return;
                if (typeof x === 'number' && typeof y === 'number') setCursors((now) => ({ ...now, [id]: { x, y } }));
                else drop(id);
            });
    }, [channel]);

    const others = members.filter((member) => Number(member.id) !== me);
    const alone = others.length === 0;

    useEffect(() => {
        const node = canvas.current;
        if (!node || alone) return;
        let last = 0;
        const send = (at?: Point) => channel()?.whisper('cursor', { id: me, ...at });
        const onMove = (event: PointerEvent) => {
            const now = performance.now();
            if (now - last < SEND_EVERY) return;
            last = now;
            const rect = node.getBoundingClientRect();
            const at = toBoard({ x: event.clientX - rect.left, y: event.clientY - rect.top }, viewRef.current);
            send({ x: Math.round(at.x), y: Math.round(at.y) });
        };
        const onLeave = () => send();
        node.addEventListener('pointermove', onMove);
        node.addEventListener('pointerleave', onLeave);
        return () => {
            node.removeEventListener('pointermove', onMove);
            node.removeEventListener('pointerleave', onLeave);
        };
    }, [alone, canvas, channel, me, viewRef]);

    if (alone) return null;
    return (
        <>
            {showCursors && (
                <div className="pointer-events-none absolute inset-0 z-10 overflow-hidden" aria-hidden="true">
                    {others.map((member) => {
                        const at = cursors[Number(member.id)];
                        if (!at) return null;
                        const color = hueOf(Number(member.id));
                        return (
                            <div
                                key={member.id}
                                className="absolute top-0 left-0 transition-transform duration-100 ease-linear"
                                style={{
                                    transform: `translate(${at.x * view.zoom + view.x}px, ${at.y * view.zoom + view.y}px)`,
                                }}
                                data-testid="whiteboard-cursor"
                            >
                                <MousePointer2 className="h-4 w-4" style={{ color, fill: color }} />
                                <span
                                    className="ml-3 block w-max max-w-40 truncate rounded px-1.5 py-0.5 text-[11px] font-medium text-white"
                                    style={{ background: color }}
                                >
                                    {member.name}
                                </span>
                            </div>
                        );
                    })}
                </div>
            )}
            <div className={cn('flex items-center -space-x-1.5', className)} data-testid="whiteboard-people">
                {others.slice(0, 5).map((member) => {
                    const at = cursors[Number(member.id)];
                    return (
                        <Tooltip key={member.id}>
                            <TooltipTrigger asChild>
                                <button
                                    type="button"
                                    aria-label={member.name}
                                    className={cn('rounded-full', at ? 'cursor-pointer' : 'cursor-default')}
                                    onClick={() => at && onShow(at)}
                                >
                                    <Avatar
                                        className="h-7 w-7 border-2"
                                        style={{ borderColor: hueOf(Number(member.id)) }}
                                    >
                                        {member.avatar_url && <AvatarImage src={member.avatar_url} alt="" />}
                                        <AvatarFallback className="bg-[var(--bg-elevated)] text-[10px] font-semibold">
                                            {getInitials(member.name)}
                                        </AvatarFallback>
                                    </Avatar>
                                </button>
                            </TooltipTrigger>
                            <TooltipContent side="bottom">
                                {at ? t('whiteboardHub.live.goTo', { name: member.name }) : member.name}
                            </TooltipContent>
                        </Tooltip>
                    );
                })}
                {others.length > 5 && (
                    <span className="flex h-7 w-7 items-center justify-center rounded-full border border-[var(--border-default)] bg-[var(--bg-elevated)] text-[10px] font-semibold">
                        +{others.length - 5}
                    </span>
                )}
            </div>
        </>
    );
}
