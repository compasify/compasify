import { ChevronLeft, ChevronRight, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from '@/i18n';
import { useDesignEditor } from './DesignContext';
import { SheetPicture } from './DesignSheetView';

/** The way a key goes through the pages: 1, -1, or 0 for other keys. */
export function stepOf(key: string): number {
    if (['ArrowRight', 'ArrowDown', 'PageDown', ' ', 'Enter'].includes(key)) return 1;
    return ['ArrowLeft', 'ArrowUp', 'PageUp'].includes(key) ? -1 : 0;
}

/** Shows the pages one at a time on the whole screen. */
export function DesignPresenter({ onClose }: { onClose: () => void }) {
    const { t } = useTranslation();
    const { engine, generation, store, sheet } = useDesignEditor();
    const { document: design } = store;
    const [index, setIndex] = useState(() =>
        Math.max(
            0,
            design.pages.findIndex((page) => page.id === sheet.id),
        ),
    );
    const host = useRef<HTMLDivElement>(null);
    const page = design.pages[Math.min(index, design.pages.length - 1)];
    const last = design.pages.length - 1;

    useEffect(() => {
        const node = host.current;
        node?.focus();
        void node?.requestFullscreen?.().catch(() => {});
        const left = () => !document.fullscreenElement && onClose();
        document.addEventListener('fullscreenchange', left);
        return () => {
            document.removeEventListener('fullscreenchange', left);
            if (document.fullscreenElement) void document.exitFullscreen();
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps -- opened once
    }, []);

    const go = (by: number) => setIndex((now) => Math.min(last, Math.max(0, now + by)));
    const button =
        'flex h-10 w-10 items-center justify-center rounded-full bg-black/50 text-white hover:bg-black/80 disabled:opacity-30';
    return createPortal(
        <div
            ref={host}
            role="dialog"
            aria-modal="true"
            aria-label={t('design.present.title')}
            tabIndex={-1}
            className="fixed inset-0 z-[100] flex items-center justify-center bg-black outline-none"
            onKeyDown={(event) => {
                event.stopPropagation();
                const step = stepOf(event.key);
                if (step !== 0) go(step);
                else if (event.key === 'Escape') onClose();
                else return;
                event.preventDefault();
            }}
            onClick={() => go(1)}
        >
            <SheetPicture
                engine={engine}
                generation={generation}
                page={page}
                width={page.width ?? design.width}
                height={page.height ?? design.height}
                prefix="show-"
                className="h-full w-full"
            />
            <div
                className="absolute right-4 bottom-4 flex items-center gap-2 text-sm text-white opacity-30 hover:opacity-100 focus-within:opacity-100"
                onClick={(event) => event.stopPropagation()}
            >
                <button
                    type="button"
                    className={button}
                    aria-label={t('design.present.back')}
                    disabled={index === 0}
                    onClick={() => go(-1)}
                >
                    <ChevronLeft />
                </button>
                <span className="tabular-nums">
                    {index + 1} / {design.pages.length}
                </span>
                <button
                    type="button"
                    className={button}
                    aria-label={t('design.present.next')}
                    disabled={index >= last}
                    onClick={() => go(1)}
                >
                    <ChevronRight />
                </button>
                <button type="button" className={button} aria-label={t('common.close')} onClick={onClose}>
                    <X />
                </button>
            </div>
        </div>,
        document.body,
    );
}
