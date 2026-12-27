import { ChevronLeft, ChevronRight, MonitorUp, RotateCcw, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { clockText } from '@/lib/design/slides';
import type { DesignPage } from '@/types/design';
import { useDesignEditor } from './DesignContext';
import { stepOf } from './DesignPresenter';
import { SheetPicture } from './DesignSheetView';

/**
 * What the speaker sees: the slide, the next one, the notes and the time. The audience sees only the
 * slide, in a window of its own that can be put on the projector.
 */
export function PresenterView({ audience, onClose }: { audience: Window | null; onClose: () => void }) {
    const { t } = useTranslation();
    const { engine, generation, store, sheet } = useDesignEditor();
    const { document: design } = store;
    const [index, setIndex] = useState(() =>
        Math.max(
            0,
            design.pages.findIndex((page) => page.id === sheet.id),
        ),
    );
    const [started, setStarted] = useState(() => Date.now());
    const [now, setNow] = useState(() => Date.now());
    const [isShown, setIsShown] = useState(audience !== null);
    const host = useRef<HTMLDivElement>(null);
    const last = design.pages.length - 1;
    const page = design.pages[Math.min(index, last)];
    const next = design.pages[index + 1];
    const latest = useRef({ last, onClose });
    latest.current = { last, onClose };

    const onKey = useRef((event: KeyboardEvent | React.KeyboardEvent) => {
        // On a button these keys press it.
        if ([' ', 'Enter'].includes(event.key) && (event.target as HTMLElement).closest('button')) return;
        const step = stepOf(event.key);
        if (step !== 0) setIndex((at) => Math.min(latest.current.last, Math.max(0, at + step)));
        else if (event.key === 'Escape') latest.current.onClose();
        else return;
        event.preventDefault();
        event.stopPropagation();
    });

    useEffect(() => {
        host.current?.focus();
        const timer = setInterval(() => {
            setNow(Date.now());
            if (audience?.closed) setIsShown(false);
        }, 500);
        return () => clearInterval(timer);
    }, [audience]);

    useEffect(() => {
        if (!audience || audience.closed) return;
        const { document: page } = audience;
        page.title = t('design.present.title');
        page.body.style.cssText = 'margin:0;background:#000;height:100vh;overflow:hidden;cursor:pointer';
        const keyed = onKey.current;
        const clicked = () => setIndex((at) => Math.min(latest.current.last, at + 1));
        const doubled = () => {
            if (page.fullscreenElement) void page.exitFullscreen();
            else void page.documentElement.requestFullscreen().catch(() => {});
        };
        const left = () => audience.close();
        page.addEventListener('keydown', keyed);
        page.addEventListener('click', clicked);
        page.addEventListener('dblclick', doubled);
        window.addEventListener('pagehide', left);
        return () => {
            page.removeEventListener('keydown', keyed);
            page.removeEventListener('click', clicked);
            page.removeEventListener('dblclick', doubled);
            window.removeEventListener('pagehide', left);
            audience.close();
        };
    }, [audience, t]);

    const picture = (shown: DesignPage, prefix: string, className?: string) => (
        <SheetPicture
            engine={engine}
            generation={generation}
            page={shown}
            width={shown.width ?? design.width}
            height={shown.height ?? design.height}
            prefix={prefix}
            className={className}
        />
    );

    return createPortal(
        <div
            ref={host}
            role="dialog"
            aria-modal="true"
            aria-label={t('design.slides.presenterView')}
            tabIndex={-1}
            className="fixed inset-0 z-[100] flex flex-col bg-[var(--bg-subtle)] text-[var(--text-primary)] outline-none"
            data-testid="presenter-view"
            onKeyDown={(event) => onKey.current(event)}
        >
            <div className="flex h-12 shrink-0 items-center gap-2 border-b border-[var(--border-default)] bg-[var(--bg-elevated)] px-4">
                <span className="text-xl font-semibold tabular-nums" role="timer">
                    {clockText(Math.max(0, Math.floor((now - started) / 1000)))}
                </span>
                <Button
                    variant="ghost"
                    size="icon"
                    className="h-8 w-8"
                    aria-label={t('design.slides.restartTimer')}
                    title={t('design.slides.restartTimer')}
                    onClick={() => {
                        setStarted(Date.now());
                        setNow(Date.now());
                    }}
                >
                    <RotateCcw className="h-4 w-4" />
                </Button>
                <span className="flex min-w-0 flex-1 items-center gap-2 truncate text-sm text-[var(--text-secondary)] max-sm:invisible">
                    <MonitorUp className="h-4 w-4 shrink-0" />
                    <span className="truncate">
                        {t(isShown ? 'design.slides.audienceHint' : 'design.slides.audienceClosed')}
                    </span>
                </span>
                <Button variant="outline" size="sm" onClick={onClose}>
                    <X className="h-4 w-4" />
                    {t('design.slides.end')}
                </Button>
            </div>
            <div className="flex min-h-0 flex-1 gap-4 p-4 max-md:flex-col">
                <div className="flex min-h-0 min-w-0 flex-[3] flex-col gap-3">
                    <div className="min-h-0 flex-1">{picture(page, 'now-', 'h-full w-full drop-shadow-md')}</div>
                    <div className="flex shrink-0 items-center justify-center gap-3">
                        <Button
                            variant="outline"
                            size="icon"
                            aria-label={t('design.slides.back')}
                            disabled={index === 0}
                            onClick={() => setIndex(index - 1)}
                        >
                            <ChevronLeft className="h-5 w-5" />
                        </Button>
                        <span className="text-sm tabular-nums">
                            {index + 1} / {design.pages.length}
                        </span>
                        <Button
                            variant="outline"
                            size="icon"
                            aria-label={t('design.slides.next')}
                            disabled={index >= last}
                            onClick={() => setIndex(index + 1)}
                        >
                            <ChevronRight className="h-5 w-5" />
                        </Button>
                    </div>
                </div>
                <div className="flex min-h-0 min-w-0 flex-[2] flex-col gap-3">
                    <h2 className="text-xs font-semibold text-[var(--text-secondary)]">
                        {t(next ? 'design.slides.next' : 'design.slides.lastSlide')}
                    </h2>
                    {next && (
                        <div className="h-[30%] shrink-0">
                            {picture(next, 'next-', 'h-full max-w-full drop-shadow-md')}
                        </div>
                    )}
                    <h2 className="text-xs font-semibold text-[var(--text-secondary)]">{t('design.pages.notes')}</h2>
                    <p className="min-h-0 flex-1 overflow-y-auto text-lg leading-relaxed whitespace-pre-wrap scrollbar-thin">
                        {page.notes || <span className="text-[var(--text-muted)]">{t('design.slides.noNotes')}</span>}
                    </p>
                </div>
            </div>
            {audience &&
                isShown &&
                createPortal(
                    <div style={{ height: '100%', display: 'flex' }}>
                        <style>{'body>div>svg{width:100%;height:100%}'}</style>
                        {picture(page, 'show-')}
                    </div>,
                    audience.document.body,
                )}
        </div>,
        document.body,
    );
}

/** Has to run in the click itself, or the browser blocks the window. */
export function openAudience(): Window | null {
    return window.open('', '_blank', 'popup,width=1280,height=720');
}
