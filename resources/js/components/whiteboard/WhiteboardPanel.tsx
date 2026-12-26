import { EyeOff, History, type LucideIcon, MessageSquare, TimerIcon, Vote, X } from 'lucide-react';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { WhiteboardRoom } from '@/types/whiteboard';
import { FLOATING_BAR, FloatingButton } from './WhiteboardPalette';

export type PanelName = 'comments' | 'timer' | 'voting' | 'versions';
const PANELS: { name: PanelName; icon: LucideIcon }[] = [
    { name: 'comments', icon: MessageSquare },
    { name: 'timer', icon: TimerIcon },
    { name: 'voting', icon: Vote },
    { name: 'versions', icon: History },
];

/** What people do together on the board, at its right edge. */
export function WhiteboardRail({
    room,
    editable,
    open,
    onOpen,
    onPrivate,
}: {
    room: WhiteboardRoom;
    editable: boolean;
    open: PanelName | null;
    onOpen: (panel: PanelName | null) => void;
    onPrivate: () => void;
}) {
    const { t } = useTranslation();
    const comments = room.comments.filter((comment) => comment.parent_id === null && !comment.resolved).length;
    return (
        <div
            role="toolbar"
            aria-orientation="vertical"
            aria-label={t('whiteboardHub.together')}
            className={cn(FLOATING_BAR, 'absolute top-1/2 right-3 z-10 -translate-y-1/2 flex-col')}
        >
            {PANELS.map(({ name, icon }) => (
                <span key={name} className="relative">
                    <FloatingButton
                        icon={icon}
                        side="left"
                        label={t(`whiteboardHub.panels.${name}`)}
                        active={open === name}
                        aria-pressed={open === name}
                        onClick={() => onOpen(open === name ? null : name)}
                        data-testid={`whiteboard-panel-${name}`}
                    />
                    {name === 'comments' && comments > 0 && (
                        <span className="pointer-events-none absolute -top-0.5 -right-0.5 min-w-4 rounded-full bg-[var(--accent-primary)] px-1 text-center text-[10px] leading-4 font-semibold text-white">
                            {comments}
                        </span>
                    )}
                    {name === 'voting' && room.voting && !room.voting.ended && (
                        <span className="pointer-events-none absolute top-1 right-1 h-2 w-2 rounded-full bg-[var(--accent-primary)]" />
                    )}
                </span>
            ))}
            {editable && (
                <FloatingButton
                    icon={EyeOff}
                    side="left"
                    label={t(room.is_private ? 'whiteboardHub.private.end' : 'whiteboardHub.private.start')}
                    active={room.is_private}
                    aria-pressed={room.is_private}
                    onClick={onPrivate}
                    data-testid="whiteboard-private"
                />
            )}
        </div>
    );
}

export function WhiteboardPanel({
    name,
    onClose,
    children,
}: {
    name: PanelName;
    onClose: () => void;
    children: React.ReactNode;
}) {
    const { t } = useTranslation();
    return (
        <section
            aria-label={t(`whiteboardHub.panels.${name}`)}
            className="absolute top-14 right-16 z-20 flex max-h-[calc(100%-7.5rem)] w-80 flex-col rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] shadow-lg @max-[640px]:inset-x-3 @max-[640px]:top-auto @max-[640px]:bottom-3 @max-[640px]:z-30 @max-[640px]:max-h-[60%] @max-[640px]:w-auto"
            onKeyDown={(event) => event.key === 'Escape' && onClose()}
            data-testid="whiteboard-panel"
        >
            <header className="flex items-center justify-between border-b border-[var(--border-subtle)] py-1 pr-1 pl-3">
                <h2 className="text-sm font-semibold">{t(`whiteboardHub.panels.${name}`)}</h2>
                <FloatingButton icon={X} side="left" label={t('common.close')} onClick={onClose} />
            </header>
            <div className="min-h-0 space-y-3 overflow-y-auto p-3">{children}</div>
        </section>
    );
}
