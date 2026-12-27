import { useEffect } from 'react';
import { useTranslation } from '@/i18n';
import { layerAt, pinText, placeOf, readPin } from '@/lib/interface-design/pins';
import { cn } from '@/lib/utils';
import { observed, useSession } from './engine';

export interface PinnedThread {
    anchorId: string;
    author: string;
    text: string;
}

/** The open comments on the drawing, and the place for a new one while `adding`. */
export const CommentPins = observed(function CommentPins({
    threads,
    active,
    adding,
    onOpen,
    onAdd,
    onStop,
}: {
    threads: PinnedThread[];
    active: string | null;
    adding: boolean;
    onOpen: (anchorId: string) => void;
    onAdd: (anchorId: string, layerName: string) => void;
    onStop: () => void;
}) {
    const { t } = useTranslation();
    const { editor, state } = useSession();
    void state.sceneVersion;
    const { zoom, panX, panY, currentPageId } = state;

    useEffect(() => {
        if (!adding) return;
        const stop = (event: KeyboardEvent) => event.key === 'Escape' && onStop();
        window.addEventListener('keydown', stop);
        return () => window.removeEventListener('keydown', stop);
    }, [adding, onStop]);

    return (
        <>
            {adding && (
                <button
                    type="button"
                    aria-label={t('interface.comments.place')}
                    data-testid="interface-comment-place"
                    className="absolute inset-0 cursor-crosshair"
                    onWheel={(event) =>
                        event.currentTarget.parentElement
                            ?.querySelector('[data-testid="interface-canvas"]')
                            ?.dispatchEvent(new WheelEvent('wheel', event.nativeEvent))
                    }
                    onClick={(event) => {
                        const box = event.currentTarget.getBoundingClientRect();
                        const at = editor.screenToCanvas(event.clientX - box.left, event.clientY - box.top);
                        const layer = layerAt(editor.graph, currentPageId, at);
                        const page = editor.graph.getNode(currentPageId);
                        onAdd(pinText(editor.graph, currentPageId, at, layer), layer?.name ?? page?.name ?? '');
                    }}
                />
            )}
            {threads.map(({ anchorId, author, text }) => {
                const pin = readPin(anchorId);
                const place = pin && placeOf(editor.graph, pin);
                if (!place || place.pageId !== currentPageId) return null;
                return (
                    <button
                        key={anchorId}
                        type="button"
                        title={`${author}: ${text}`.slice(0, 200)}
                        aria-label={t('interface.comments.open', { name: author })}
                        data-testid="interface-pin"
                        className={cn(
                            'absolute grid size-7 -translate-y-full place-items-center rounded-full rounded-bl-none border-2 border-[var(--bg-elevated)] bg-[var(--accent-primary)] text-xs font-semibold text-white shadow-md hover:scale-110',
                            active === anchorId && 'ring-2 ring-[var(--accent-primary)]',
                        )}
                        style={{ left: place.x * zoom + panX, top: place.y * zoom + panY }}
                        onClick={() => onOpen(anchorId)}
                    >
                        {(author.trim()[0] ?? '?').toLocaleUpperCase()}
                    </button>
                );
            })}
        </>
    );
});
