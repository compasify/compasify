import { Bell, BellOff, Pause, Play, Square, TimerIcon } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { WhiteboardTimer } from '@/types/whiteboard';
import type { AskRoom } from './WhiteboardComments';
import { FLOATING_BAR, FloatingButton } from './WhiteboardPalette';

const PRESETS = [1, 3, 5, 10, 15, 30];
const MUTED = 'whiteboard-timer-muted';

const isMuted = () => {
    try {
        return localStorage.getItem(MUTED) === '1';
    } catch {
        return false;
    }
};

const clock = (seconds: number) => {
    const pad = (value: number) => String(value).padStart(2, '0');
    const minutes = Math.floor(seconds / 60);
    return minutes < 60
        ? `${pad(minutes)}:${pad(seconds % 60)}`
        : `${Math.floor(minutes / 60)}:${pad(minutes % 60)}:${pad(seconds % 60)}`;
};

/** Three short tones. Browsers stay silent until the reader has clicked somewhere on the page. */
function ring() {
    try {
        const audio = new AudioContext();
        for (let i = 0; i < 3; i++) {
            const tone = audio.createOscillator();
            const volume = audio.createGain();
            const at = audio.currentTime + i * 0.35;
            tone.frequency.value = 880;
            volume.gain.setValueAtTime(0.2, at);
            volume.gain.exponentialRampToValueAtTime(0.001, at + 0.3);
            tone.connect(volume).connect(audio.destination);
            tone.start(at);
            tone.stop(at + 0.3);
        }
        window.setTimeout(() => void audio.close(), 1500);
    } catch {
        // The countdown on the screen says the same.
    }
}

const leftOf = (timer: WhiteboardTimer) =>
    timer.endsAt === null ? timer.seconds : Math.max(0, Math.ceil((timer.endsAt - Date.now()) / 1000));

/** The seconds left, counting down. */
export function useTimeLeft(timer: WhiteboardTimer | null): number {
    const [, tick] = useState(0);
    const endsAt = timer?.endsAt ?? null;
    useEffect(() => {
        if (endsAt === null) return;
        const every = window.setInterval(() => {
            tick((count) => count + 1);
            if (Date.now() >= endsAt) window.clearInterval(every);
        }, 250);
        return () => window.clearInterval(every);
    }, [endsAt]);
    return timer ? leftOf(timer) : 0;
}

/** The countdown everyone sees over the board. */
export function TimerChip({ timer, onOpen }: { timer: WhiteboardTimer; onOpen: () => void }) {
    const { t } = useTranslation();
    const left = useTimeLeft(timer);
    const before = useRef(left);
    useEffect(() => {
        if (before.current > 0 && left === 0 && timer.endsAt !== null && !isMuted()) ring();
        before.current = left;
    }, [left, timer.endsAt]);
    return (
        <button
            type="button"
            onClick={onOpen}
            aria-label={t('whiteboardHub.timer.title')}
            className={cn(
                FLOATING_BAR,
                'h-9 cursor-pointer gap-1.5 px-3 text-sm font-semibold tabular-nums',
                left === 0 && 'border-[var(--danger-fg)] text-[var(--danger-fg)]',
            )}
            data-testid="whiteboard-timer-chip"
        >
            {timer.endsAt === null && left > 0 ? <Pause className="h-4 w-4" /> : <TimerIcon className="h-4 w-4" />}
            {left === 0 ? t('whiteboardHub.timer.over') : clock(left)}
        </button>
    );
}

export function TimerPanel({
    timer,
    editable,
    ask,
}: {
    timer: WhiteboardTimer | null;
    editable: boolean;
    ask: AskRoom;
}) {
    const { t } = useTranslation();
    const left = useTimeLeft(timer);
    const [minutes, setMinutes] = useState(5);
    const [muted, setMuted] = useState(isMuted);
    const set = (seconds: number | null, running = false) => void ask('PUT', '/timer', { seconds, running });
    const running = timer?.endsAt != null && left > 0;
    const mute = (
        <FloatingButton
            icon={muted ? BellOff : Bell}
            label={t(muted ? 'whiteboardHub.timer.unmute' : 'whiteboardHub.timer.mute')}
            aria-pressed={muted}
            onClick={() => {
                setMuted(!muted);
                try {
                    localStorage.setItem(MUTED, muted ? '0' : '1');
                } catch {
                    // Only a convenience.
                }
            }}
        />
    );
    if (timer) {
        return (
            <div className="space-y-3">
                <p
                    className={cn(
                        'text-center text-4xl font-semibold tabular-nums',
                        left === 0 && 'text-[var(--danger-fg)]',
                    )}
                    role="timer"
                >
                    {clock(left)}
                </p>
                <div className="flex items-center justify-center gap-1">
                    {editable && (
                        <>
                            {left > 0 && (
                                <FloatingButton
                                    icon={running ? Pause : Play}
                                    label={t(running ? 'whiteboardHub.timer.pause' : 'whiteboardHub.timer.resume')}
                                    onClick={() => set(left, !running)}
                                />
                            )}
                            <FloatingButton
                                icon={Square}
                                label={t('whiteboardHub.timer.stop')}
                                onClick={() => set(null)}
                                data-testid="whiteboard-timer-stop"
                            />
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => set(left + 60, running || left === 0)}
                            >
                                {t('whiteboardHub.timer.more')}
                            </Button>
                        </>
                    )}
                    {mute}
                </div>
            </div>
        );
    }
    if (!editable) return <p className="text-sm text-[var(--text-muted)]">{t('whiteboardHub.timer.none')}</p>;
    return (
        <form
            className="space-y-3"
            onSubmit={(event) => {
                event.preventDefault();
                set(Math.round(minutes * 60), true);
            }}
        >
            <p className="text-sm text-[var(--text-muted)]">{t('whiteboardHub.timer.hint')}</p>
            <div className="grid grid-cols-3 gap-1.5">
                {PRESETS.map((preset) => (
                    <Button
                        key={preset}
                        type="button"
                        size="sm"
                        variant="outline"
                        aria-pressed={minutes === preset}
                        className={cn(minutes === preset && 'border-[var(--accent-primary)] text-[var(--accent-fg)]')}
                        onClick={() => setMinutes(preset)}
                    >
                        {t('whiteboardHub.timer.minutes', { count: preset })}
                    </Button>
                ))}
            </div>
            <div className="flex items-center gap-2">
                <Input
                    type="number"
                    min={0.5}
                    max={600}
                    step={0.5}
                    required
                    value={minutes || ''}
                    aria-label={t('whiteboardHub.timer.length')}
                    onChange={(event) => setMinutes(Number(event.target.value))}
                />
                <Button type="submit" size="sm" data-testid="whiteboard-timer-start">
                    <Play className="h-3.5 w-3.5" />
                    {t('whiteboardHub.timer.start')}
                </Button>
                {mute}
            </div>
        </form>
    );
}
