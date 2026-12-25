import { type PointerEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react';

const MAP_SCALE = 0.08;
const MAP_MAX_WIDTH = 240;
const MAP_MIN_FRAME = 16;

interface BoardMap {
    width: number;
    frame: number;
    columns: { left: number; width: number }[];
}

function readMap(area: HTMLElement): BoardMap | null {
    if (area.scrollWidth <= area.clientWidth + 1) return null;
    const scale = Math.min(MAP_SCALE, MAP_MAX_WIDTH / area.scrollWidth);
    const origin = area.getBoundingClientRect().left - area.scrollLeft;
    return {
        width: Math.round(area.scrollWidth * scale),
        frame: Math.max(MAP_MIN_FRAME, Math.round(area.clientWidth * scale)),
        columns: [...area.querySelectorAll('[data-board-column]')].map((column) => {
            const rect = column.getBoundingClientRect();
            return { left: Math.round((rect.left - origin) * scale), width: Math.round(rect.width * scale) };
        }),
    };
}

/**
 * Holds the board columns at the height left on the screen, so the sideways scrollbar is always in reach.
 * A board wider than the screen also gets a small map to jump along it.
 */
export function BoardScrollArea({ children }: { children: ReactNode }) {
    const areaRef = useRef<HTMLDivElement>(null);
    const [map, setMap] = useState<BoardMap | null>(null);
    const [progress, setProgress] = useState(0);

    const measure = () => {
        const area = areaRef.current;
        if (!area) return;
        const next = readMap(area);
        setMap((current) => (JSON.stringify(current) === JSON.stringify(next) ? current : next));
        setProgress(next ? area.scrollLeft / (area.scrollWidth - area.clientWidth) : 0);
    };

    // New or folded columns change the width inside without resizing the area.
    useLayoutEffect(measure, [children]);

    useEffect(() => {
        const area = areaRef.current;
        if (!area) return;
        const observer = new ResizeObserver(measure);
        observer.observe(area);
        return () => observer.disconnect();
    }, []);

    return (
        <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
            <div
                ref={areaRef}
                onScroll={(e) => {
                    const { scrollLeft, scrollWidth, clientWidth } = e.currentTarget;
                    setProgress(scrollWidth > clientWidth ? scrollLeft / (scrollWidth - clientWidth) : 0);
                }}
                data-testid="board-scroll-area"
                className="min-h-0 flex-1 overflow-auto"
            >
                {children}
            </div>
            {map && (
                <BoardMinimap
                    map={map}
                    progress={progress}
                    onJump={(next) => {
                        const area = areaRef.current;
                        if (area) area.scrollLeft = next * (area.scrollWidth - area.clientWidth);
                    }}
                />
            )}
        </div>
    );
}

/** A pointer shortcut only: the scrollbar and the keyboard reach the same places. */
function BoardMinimap({
    map,
    progress,
    onJump,
}: {
    map: BoardMap;
    progress: number;
    onJump: (progress: number) => void;
}) {
    const trackRef = useRef<HTMLDivElement>(null);
    const grabRef = useRef(0);
    const room = Math.max(1, map.width - map.frame);
    const frameLeft = progress * room;

    const jumpTo = (left: number) => onJump(Math.min(1, Math.max(0, left / room)));
    const pointerAt = (e: PointerEvent) => e.clientX - (trackRef.current?.getBoundingClientRect().left ?? 0);

    return (
        <div
            aria-hidden="true"
            data-testid="board-minimap"
            className="absolute right-5 bottom-6 z-20 hidden cursor-pointer touch-none rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-1.5 shadow-[var(--shadow-card)] select-none md:block"
            onPointerDown={(e) => {
                if (e.button !== 0) return;
                e.currentTarget.setPointerCapture(e.pointerId);
                const at = pointerAt(e);
                const onFrame = at >= frameLeft && at <= frameLeft + map.frame;
                grabRef.current = onFrame ? at - frameLeft : map.frame / 2;
                if (!onFrame) jumpTo(at - grabRef.current);
            }}
            onPointerMove={(e) => {
                if (e.currentTarget.hasPointerCapture(e.pointerId)) jumpTo(pointerAt(e) - grabRef.current);
            }}
        >
            <div ref={trackRef} className="relative h-10 overflow-hidden rounded-sm" style={{ width: map.width }}>
                {map.columns.map((column, index) => (
                    <span
                        key={index}
                        className="absolute inset-y-0 rounded-sm border-r-2 border-[var(--bg-elevated)] bg-[var(--border-default)]"
                        style={{ left: column.left, width: Math.max(1, column.width) }}
                    />
                ))}
                <span
                    className="absolute inset-y-0 rounded-sm border-2 border-[var(--accent-primary)]"
                    style={{ left: frameLeft, width: map.frame }}
                />
            </div>
        </div>
    );
}
