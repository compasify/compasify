import { ChevronLeft, ChevronRight, Pointer, X } from 'lucide-react';
import { useEffect, useRef } from 'react';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { FLOATING_BAR, FloatingButton } from './WhiteboardPalette';

const TRAIL = 700;

/** A red pointer whose trail fades away. It lies over the board and leaves nothing behind. */
function Laser() {
    const canvas = useRef<HTMLCanvasElement>(null);
    useEffect(() => {
        const node = canvas.current;
        const context = node?.getContext('2d');
        if (!node || !context) return;
        let trail: { x: number; y: number; at: number }[] = [];
        let frame = 0;
        const draw = () => {
            const now = performance.now();
            trail = trail.filter((point, i) => now - point.at < TRAIL || i === trail.length - 1);
            const ratio = window.devicePixelRatio || 1;
            const { width, height } = node.getBoundingClientRect();
            node.width = width * ratio;
            node.height = height * ratio;
            context.scale(ratio, ratio);
            context.lineCap = 'round';
            context.strokeStyle = context.fillStyle = '#ef4444';
            for (let i = 1; i < trail.length; i++) {
                const left = Math.max(0, 1 - (now - trail[i].at) / TRAIL);
                context.globalAlpha = left;
                context.lineWidth = 1 + 5 * left;
                context.beginPath();
                context.moveTo(trail[i - 1].x, trail[i - 1].y);
                context.lineTo(trail[i].x, trail[i].y);
                context.stroke();
            }
            const head = trail[trail.length - 1];
            if (head) {
                context.globalAlpha = 1;
                context.beginPath();
                context.arc(head.x, head.y, 5, 0, Math.PI * 2);
                context.fill();
            }
            frame = trail.length > 1 ? requestAnimationFrame(draw) : 0;
        };
        const onMove = (event: PointerEvent) => {
            const rect = node.getBoundingClientRect();
            trail.push({ x: event.clientX - rect.left, y: event.clientY - rect.top, at: performance.now() });
            if (!frame) frame = requestAnimationFrame(draw);
        };
        const onLeave = () => {
            trail = [];
            if (!frame) frame = requestAnimationFrame(draw);
        };
        node.addEventListener('pointermove', onMove);
        node.addEventListener('pointerleave', onLeave);
        return () => {
            cancelAnimationFrame(frame);
            node.removeEventListener('pointermove', onMove);
            node.removeEventListener('pointerleave', onLeave);
        };
    }, []);
    return (
        <canvas
            ref={canvas}
            className="absolute inset-0 h-full w-full cursor-none touch-none"
            data-testid="whiteboard-laser"
        />
    );
}

/** The controls of a presentation, which goes through the sections of the board one by one. */
export function WhiteboardPresenter({
    index,
    count,
    title,
    laser,
    onLaser,
    onGo,
    onExit,
}: {
    index: number;
    count: number;
    title: string;
    laser: boolean;
    onLaser: (laser: boolean) => void;
    onGo: (index: number) => void;
    onExit: () => void;
}) {
    const { t } = useTranslation();
    return (
        <>
            {laser && <Laser />}
            <div
                className={cn(
                    FLOATING_BAR,
                    'absolute bottom-3 left-1/2 z-10 max-w-[calc(100%-1.5rem)] -translate-x-1/2',
                )}
                data-testid="whiteboard-presenter"
            >
                <FloatingButton
                    icon={ChevronLeft}
                    label={t('whiteboardHub.present.previous')}
                    shortcut="←"
                    disabled={index === 0}
                    onClick={() => onGo(index - 1)}
                />
                <span className="min-w-0 truncate px-1 text-xs text-[var(--text-secondary)]">
                    <span className="tabular-nums">
                        {index + 1} / {count}
                    </span>
                    {title && <span className="ml-2 font-medium max-sm:hidden">{title}</span>}
                </span>
                <FloatingButton
                    icon={ChevronRight}
                    label={t('whiteboardHub.present.next')}
                    shortcut="→"
                    disabled={index >= count - 1}
                    onClick={() => onGo(index + 1)}
                />
                <FloatingButton
                    icon={Pointer}
                    label={t('whiteboardHub.present.laser')}
                    shortcut="K"
                    active={laser}
                    aria-pressed={laser}
                    onClick={() => onLaser(!laser)}
                />
                <FloatingButton icon={X} label={t('whiteboardHub.present.exit')} shortcut="Esc" onClick={onExit} />
            </div>
        </>
    );
}
