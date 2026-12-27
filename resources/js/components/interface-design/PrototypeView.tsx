import { ArrowLeft, Maximize, RotateCcw, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from '@/i18n';
import { Player } from '@/lib/interface-design/player';
import type { Prototype } from '@/lib/interface-design/prototype';
import { Choose, IconButton } from './fields';

/** Plays a prototype over the whole window. `prototype` must be a copy: playing changes its layers. */
export function PrototypeView({
    prototype,
    pageId,
    startId,
    title,
    onClose,
}: {
    prototype: Prototype;
    pageId: string;
    startId: string;
    title: string;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const root = useRef<HTMLDivElement>(null);
    const host = useRef<HTMLDivElement>(null);
    const player = useRef<Player | null>(null);
    const [state, setState] = useState<'opening' | 'ready' | 'failed'>('opening');
    const [start, setStart] = useState(startId);
    const [screen, setScreen] = useState({ name: '', canGoBack: false });
    const flows = prototype.flows(pageId);
    const close = useRef(onClose);
    close.current = onClose;

    useEffect(() => {
        const element = host.current;
        if (!element) return;
        let isGone = false;
        let opened: Player | null = null;
        const before = document.activeElement;
        root.current?.focus();
        const onScreen = (id: string) => {
            // Read once the player has settled, so its history is complete.
            queueMicrotask(() =>
                setScreen({
                    name: prototype.graph.getNode(id)?.name ?? '',
                    canGoBack: player.current?.canGoBack ?? false,
                }),
            );
        };
        Player.open(element, prototype, pageId, startId, { onScreen }).then(
            (made) => {
                if (isGone) {
                    made.dispose();
                    return;
                }
                opened = made;
                player.current = made;
                setState('ready');
            },
            (reason: unknown) => {
                console.error(reason);
                if (!isGone) setState('failed');
            },
        );
        const leave = (event: KeyboardEvent) => {
            if (event.key === 'Escape' && !event.defaultPrevented) close.current();
        };
        window.addEventListener('keydown', leave);
        return () => {
            isGone = true;
            window.removeEventListener('keydown', leave);
            opened?.dispose();
            player.current = null;
            if (document.fullscreenElement) void document.exitFullscreen().catch(() => undefined);
            if (before instanceof HTMLElement) before.focus();
        };
    }, [prototype, pageId, startId]);

    const restart = (id: string) => {
        setStart(id);
        player.current?.start(id);
    };
    return createPortal(
        <div
            ref={root}
            role="dialog"
            aria-modal="true"
            aria-label={t('interface.prototype.playing', { name: title })}
            tabIndex={-1}
            data-testid="prototype-view"
            className="fixed inset-0 z-50 flex flex-col bg-[var(--bg-subtle)] outline-none"
        >
            <header className="flex h-11 shrink-0 items-center gap-1 border-b border-[var(--border-default)] bg-[var(--bg-elevated)] px-2">
                <IconButton icon={X} label={t('common.close')} shortcut="Esc" onClick={onClose} />
                <IconButton
                    icon={ArrowLeft}
                    label={t('interface.prototype.goBack')}
                    disabled={!screen.canGoBack}
                    onClick={() => player.current?.back()}
                />
                <IconButton icon={RotateCcw} label={t('interface.prototype.restart')} onClick={() => restart(start)} />
                <p className="min-w-0 flex-1 truncate px-2 text-center text-sm text-[var(--text-primary)]">
                    {title}
                    {screen.name && <span className="text-[var(--text-muted)]"> · {screen.name}</span>}
                </p>
                {flows.length > 1 && (
                    <Choose
                        label={t('interface.prototype.flow')}
                        value={flows.some(({ id }) => id === start) ? start : null}
                        options={flows.map(({ id, name }) => [id, name] as const)}
                        className="w-36"
                        onChange={restart}
                    />
                )}
                <IconButton
                    icon={Maximize}
                    label={t('interface.prototype.fullscreen')}
                    onClick={() =>
                        void (
                            document.fullscreenElement ? document.exitFullscreen() : root.current?.requestFullscreen()
                        )?.catch(() => undefined)
                    }
                />
            </header>
            <div className="relative min-h-0 flex-1 p-4 max-md:p-0">
                <div ref={host} className="flex h-full w-full items-center justify-center overflow-hidden" />
                {state !== 'ready' && (
                    <p
                        role={state === 'failed' ? 'alert' : 'status'}
                        className="absolute inset-0 grid place-items-center text-sm text-[var(--text-secondary)]"
                    >
                        {t(state === 'failed' ? 'interface.prototype.failed' : 'interface.prototype.opening')}
                    </p>
                )}
            </div>
        </div>,
        document.body,
    );
}
