import { memo, useMemo } from 'react';
import type { DesignEngine } from '@/lib/design/engine';
import type { DesignElement, DesignPage } from '@/types/design';

interface ElementProps {
    engine: DesignEngine;
    generation: number;
    element: DesignElement;
    prefix: string;
    finished?: boolean;
    dx?: number;
    dy?: number;
}

export const ElementDrawing = memo(function ElementDrawing({
    engine,
    generation,
    element,
    prefix,
    finished = false,
    dx = 0,
    dy = 0,
}: ElementProps) {
    const drawing = useMemo(
        () => (element.hidden ? '' : engine.draw(element, prefix, finished)),
        // eslint-disable-next-line react-hooks/exhaustive-deps -- a new generation has more fonts
        [engine, generation, element, prefix, finished],
    );
    return (
        <g
            transform={dx || dy ? `translate(${dx} ${dy})` : undefined}
            // The engine builds this markup itself and cleans drawings it did not make.
            dangerouslySetInnerHTML={{ __html: drawing }}
        />
    );
});

export const SheetBackground = memo(function SheetBackground({
    engine,
    page,
    width,
    height,
    prefix,
}: {
    engine: DesignEngine;
    page: DesignPage;
    width: number;
    height: number;
    prefix: string;
}) {
    const drawing = useMemo(
        () => engine.background(page, width, height, prefix),
        [engine, page, width, height, prefix],
    );
    return <g dangerouslySetInnerHTML={{ __html: drawing }} />;
});

/** A page of a design that is only looked at: thumbnails, versions and the presentation. */
export const SheetPicture = memo(function SheetPicture({
    engine,
    generation,
    page,
    width,
    height,
    prefix,
    className,
    finished = true,
}: {
    engine: DesignEngine;
    generation: number;
    page: DesignPage;
    width: number;
    height: number;
    prefix: string;
    className?: string;
    finished?: boolean;
}) {
    return (
        <svg viewBox={`0 0 ${width} ${height}`} className={className} aria-hidden="true">
            {/* The outer picture may be wider than the page; what sticks out of the page stays hidden. */}
            <svg width={width} height={height} overflow="hidden">
                <SheetBackground engine={engine} page={page} width={width} height={height} prefix={prefix} />
                {page.elements.map((element) => (
                    <ElementDrawing
                        key={element.id}
                        engine={engine}
                        generation={generation}
                        element={element}
                        prefix={prefix}
                        finished={finished}
                    />
                ))}
            </svg>
        </svg>
    );
});
