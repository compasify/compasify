import { Copy, MoreHorizontal, Plus, RotateCw, Trash2 } from 'lucide-react';
import { type PointerEvent as ReactPointerEvent, useEffect, useMemo, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import {
    type Box,
    boundsOf,
    fitInto,
    type Guide,
    type Handle,
    hits,
    overlaps,
    resizeBox,
    snapMove,
    toUnit,
    turn,
    union,
} from '@/lib/design/geometry';
import { cn } from '@/lib/utils';
import type { DesignElement, DesignOp, DesignPage } from '@/types/design';
import { useDesignEditor } from './DesignContext';
import { ElementDrawing, SheetBackground } from './DesignSheetView';
import { DesignTableEditor } from './DesignTableEditor';
import { DesignTextEditor } from './DesignTextEditor';
import { LayoutPicker } from './SlideList';

const SNAP_REACH = 5;
const DRAG_START = 3;
const CORNERS: Handle[] = ['nw', 'ne', 'se', 'sw'];
const SIDES: Handle[] = ['n', 'e', 's', 'w'];
const CURSORS = ['ns-resize', 'nesw-resize', 'ew-resize', 'nwse-resize'];
const HANDLE_ANGLE: Record<Handle, number> = { n: 0, ne: 45, e: 90, se: 135, s: 180, sw: 225, w: 270, nw: 315 };

/** What a drag shows before it is kept. */
interface Live {
    /** Everything selected moves by this much. */
    move?: { dx: number; dy: number };
    changed?: Record<string, DesignElement>;
    guides?: Guide[];
    marquee?: Box;
    label?: string;
    stroke?: [number, number][];
}

function isStraight(element: DesignElement) {
    return element.type === 'line' && (element.route ?? 'straight') === 'straight';
}

/** Where a line starts and ends on the page. */
export function lineEnds(element: DesignElement): [[number, number], [number, number]] {
    const { x, y, w, h } = element;
    if (isStraight(element)) {
        const [dx, dy] = turn(w / 2, 0, element.rotation);
        const [cx, cy] = [x + w / 2, y + h / 2];
        return [
            [cx - dx, cy - dy],
            [cx + dx, cy + dy],
        ];
    }
    const [left, right] = element.flip_x ? [x + w, x] : [x, x + w];
    const [top, bottom] = element.flip_y ? [y + h, y] : [y, y + h];
    return [
        [left, top],
        [right, bottom],
    ];
}

/** The handles that make sense for what is selected. */
function handlesOf(elements: DesignElement[]): Handle[] {
    if (elements.length !== 1) return CORNERS;
    const { type } = elements[0];
    if (type === 'line') return [];
    if (type === 'text') return [...CORNERS, 'e', 'w'];
    if (type === 'svg' || type === 'qr' || type === 'path') return CORNERS;
    return [...CORNERS, ...SIDES];
}

/** Smooth path through the points of a drawn stroke, within the box around them. */
function strokeElement(points: [number, number][], color: string, width: number) {
    const xs = points.map(([x]) => x);
    const ys = points.map(([, y]) => y);
    const [left, top] = [Math.min(...xs) - width / 2, Math.min(...ys) - width / 2];
    const w = Math.max(Math.max(...xs) + width / 2 - left, 1);
    const h = Math.max(Math.max(...ys) + width / 2 - top, 1);
    const at = ([x, y]: [number, number]) => `${(x - left).toFixed(1)} ${(y - top).toFixed(1)}`;
    let d = `M${at(points[0])}`;
    for (let index = 1; index < points.length - 1; index += 1) {
        const [a, b] = [points[index], points[index + 1]];
        d += `Q${at(a)} ${at([(a[0] + b[0]) / 2, (a[1] + b[1]) / 2])}`;
    }
    d += `L${at(points.at(-1)!)}`;
    return {
        type: 'path' as const,
        d,
        view: [w, h] as [number, number],
        x: left,
        y: top,
        w,
        h,
        stroke: { color, width },
    };
}

interface SheetProps {
    page: DesignPage;
    number: number;
    onMenu: (event: React.MouseEvent, at: { x: number; y: number }) => void;
}

function Sheet({ page, number, onMenu }: SheetProps) {
    const { t } = useTranslation();
    const editor = useDesignEditor();
    const { engine, generation, store, zoom, selection, select, tool, pen, text, setText, cropping, setCropping } =
        editor;
    const { document: design, editable, run } = store;
    const width = page.width ?? design.width;
    const height = page.height ?? design.height;
    const surface = useRef<HTMLDivElement>(null);
    const [live, setLive] = useState<Live>({});
    const liveRef = useRef(live);
    const [near, setNear] = useState(number <= 2);
    const isActive = editor.sheet.id === page.id;

    const showLive = (next: Live) => {
        liveRef.current = next;
        setLive(next);
    };

    // Pages far out of view are not drawn; a long document stays quick.
    useEffect(() => {
        if (!surface.current) return;
        const observer = new IntersectionObserver(([entry]) => setNear(entry.isIntersecting), { rootMargin: '800px' });
        observer.observe(surface.current);
        return () => observer.disconnect();
    }, []);

    const selected = useMemo(
        () => page.elements.filter((element) => selection.includes(element.id)),
        [page.elements, selection],
    );
    const shown = selected.map((element) => live.changed?.[element.id] ?? element);
    const frame = shown.length > 0 ? union(shown.map(boundsOf)) : null;
    const isLocked = selected.some((element) => element.locked);
    const textElement = text && page.elements.find((element) => element.id === text.id);

    const pointOf = (event: { clientX: number; clientY: number }) => {
        const rect = surface.current!.getBoundingClientRect();
        return { x: (event.clientX - rect.left) / zoom, y: (event.clientY - rect.top) / zoom };
    };

    const elementAt = (x: number, y: number) =>
        page.elements.findLast((element) => !element.hidden && hits(element, x, y, 6 / zoom));

    const withGroup = (element: DesignElement) =>
        element.group
            ? page.elements.filter((item) => item.group === element.group).map((item) => item.id)
            : [element.id];

    /** Follows the pointer until it is let go. `move` gets the way since the start, in page pixels. */
    const follow = (
        event: ReactPointerEvent,
        move: (dx: number, dy: number, event: PointerEvent) => void,
        end: (moved: boolean, event: PointerEvent) => void,
    ) => {
        const start = { x: event.clientX, y: event.clientY };
        let moved = false;
        let pending = 0;
        const onMove = (next: PointerEvent) => {
            if (!moved && Math.hypot(next.clientX - start.x, next.clientY - start.y) < DRAG_START) return;
            moved = true;
            cancelAnimationFrame(pending);
            pending = requestAnimationFrame(() =>
                move((next.clientX - start.x) / zoom, (next.clientY - start.y) / zoom, next),
            );
        };
        const onEnd = (next: PointerEvent) => {
            cancelAnimationFrame(pending);
            window.removeEventListener('pointermove', onMove);
            window.removeEventListener('pointerup', onEnd);
            window.removeEventListener('pointercancel', onEnd);
            if (moved && next.type === 'pointerup') {
                move((next.clientX - start.x) / zoom, (next.clientY - start.y) / zoom, next);
            }
            end(moved && next.type === 'pointerup', next);
            showLive({});
        };
        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onEnd);
        window.addEventListener('pointercancel', onEnd);
    };

    const startMove = (event: ReactPointerEvent, ids: string[], onClick?: () => void) => {
        const moving = page.elements.filter((element) => ids.includes(element.id) && !element.locked);
        if (!editable || moving.length === 0) {
            onClick?.();
            return;
        }
        const from = union(moving.map(boundsOf));
        const others = page.elements.filter((element) => !ids.includes(element.id) && !element.hidden).map(boundsOf);
        follow(
            event,
            (dx, dy, next) => {
                if (next.shiftKey) [dx, dy] = Math.abs(dx) > Math.abs(dy) ? [dx, 0] : [0, dy];
                const box = { ...from, x: from.x + dx, y: from.y + dy };
                const snap =
                    next.ctrlKey || next.metaKey
                        ? { dx: 0, dy: 0, guides: [] }
                        : snapMove(box, others, { w: width, h: height }, SNAP_REACH / zoom);
                showLive({ move: { dx: dx + snap.dx, dy: dy + snap.dy }, guides: snap.guides });
            },
            (moved, next) => {
                const by = liveRef.current.move;
                if (!moved || !by) {
                    onClick?.();
                    return;
                }
                const target = document
                    .elementsFromPoint(next.clientX, next.clientY)
                    .find((node) => node instanceof HTMLElement && node.dataset.sheet) as HTMLElement | undefined;
                if (target?.dataset.sheet && target.dataset.sheet !== page.id) {
                    const there = target.getBoundingClientRect();
                    const here = surface.current!.getBoundingClientRect();
                    const dx = by.dx + (here.left - there.left) / zoom;
                    const dy = by.dy + (here.top - there.top) / zoom;
                    run([
                        { op: 'remove', ids: moving.map((element) => element.id) },
                        {
                            op: 'add',
                            page: target.dataset.sheet,
                            elements: moving.map((element) => ({ ...element, x: element.x + dx, y: element.y + dy })),
                        },
                    ]);
                    editor.goToSheet(target.dataset.sheet);
                    select(moving.map((element) => element.id));
                } else if (next.altKey) {
                    const copies = moving.map((element) => ({
                        ...element,
                        x: element.x + by.dx,
                        y: element.y + by.dy,
                    }));
                    select(run([{ op: 'add', page: page.id, elements: copies }]));
                } else {
                    run(
                        moving.map((element) => ({
                            op: 'update',
                            ids: [element.id],
                            set: { x: element.x + by.dx, y: element.y + by.dy },
                        })),
                    );
                }
            },
        );
    };

    const startMarquee = (event: ReactPointerEvent) => {
        const start = pointOf(event);
        const before = event.shiftKey ? selection : [];
        select(before);
        follow(
            event,
            (dx, dy) => {
                const box = {
                    x: Math.min(start.x, start.x + dx),
                    y: Math.min(start.y, start.y + dy),
                    w: Math.abs(dx),
                    h: Math.abs(dy),
                };
                const inside = page.elements.filter(
                    (element) => !element.hidden && !element.locked && overlaps(boundsOf(element), box),
                );
                showLive({ marquee: box });
                select([...new Set([...before, ...inside.flatMap(withGroup)])]);
            },
            () => {},
        );
    };

    const startStroke = (event: ReactPointerEvent) => {
        const start = pointOf(event);
        const points: [number, number][] = [[start.x, start.y]];
        follow(
            event,
            (dx, dy) => {
                points.push([start.x + dx, start.y + dy]);
                showLive({ stroke: [...points] });
            },
            (moved) => {
                if (moved && points.length > 1) {
                    run([{ op: 'add', page: page.id, elements: [strokeElement(points, pen.color, pen.width)] }]);
                }
            },
        );
    };

    const startResize = (event: ReactPointerEvent, handle: Handle) => {
        event.stopPropagation();
        event.preventDefault();
        const single = selected.length === 1 ? selected[0] : null;
        const start = single ?? { ...union(selected.map(boundsOf)) };
        const isCorner = handle.length === 2;
        follow(
            event,
            (dx, dy, next) => {
                const keepRatio = isCorner && (!single || single.type === 'text' || !next.shiftKey);
                const box = resizeBox(start, handle, dx, dy, { keepRatio, fromCenter: next.altKey });
                const changed: Record<string, DesignElement> = {};
                for (const element of selected) {
                    let set: Partial<DesignElement>;
                    if (!single) set = fitInto(element, start, box);
                    else if (element.type === 'text' && isCorner) {
                        set = { ...textScale(element, box.w / element.w), x: box.x, y: box.y, w: box.w, h: 0 };
                    } else set = { x: box.x, y: box.y, w: box.w, h: element.type === 'text' ? 0 : box.h };
                    changed[element.id] = engine.measure({ ...element, ...set });
                }
                const size = single ? changed[single.id] : box;
                showLive({
                    changed,
                    label: `${toUnit(size.w, design.unit)} × ${toUnit(size.h, design.unit)} ${design.unit}`,
                });
            },
            (moved) => moved && keepChanges(),
        );
    };

    const keepChanges = () => {
        const ops: DesignOp[] = [];
        for (const before of selected) {
            const after = liveRef.current.changed?.[before.id];
            if (!after) continue;
            const set: Record<string, unknown> = {};
            for (const key of [
                'x',
                'y',
                'w',
                'h',
                'size',
                'radius',
                'padding',
                'stroke',
                'runs',
                'rotation',
                'crop',
                'flip_x',
                'flip_y',
            ] as const) {
                if (JSON.stringify(after[key]) !== JSON.stringify(before[key])) set[key] = after[key] ?? null;
            }
            if (Object.keys(set).length > 0) ops.push({ op: 'update', ids: [before.id], set });
        }
        if (ops.length > 0) run(ops);
    };

    const startRotate = (event: ReactPointerEvent) => {
        event.stopPropagation();
        event.preventDefault();
        const box = selected.length === 1 ? selected[0] : union(selected.map(boundsOf));
        const [cx, cy] = [box.x + box.w / 2, box.y + box.h / 2];
        const start = pointOf(event);
        const from = Math.atan2(start.y - cy, start.x - cx);
        follow(
            event,
            (dx, dy, next) => {
                let by = ((Math.atan2(start.y + dy - cy, start.x + dx - cx) - from) * 180) / Math.PI;
                const base = selected.length === 1 ? (selected[0].rotation ?? 0) : 0;
                const step = next.shiftKey ? 15 : 45;
                const snapped = Math.round((base + by) / step) * step;
                if (next.shiftKey || Math.abs(snapped - base - by) < 3) by = snapped - base;
                const changed: Record<string, DesignElement> = {};
                for (const element of selected) {
                    const [ox, oy] = turn(element.x + element.w / 2 - cx, element.y + element.h / 2 - cy, by);
                    changed[element.id] = {
                        ...element,
                        x: cx + ox - element.w / 2,
                        y: cy + oy - element.h / 2,
                        rotation: ((((element.rotation ?? 0) + by) % 360) + 360) % 360,
                    };
                }
                showLive({ changed, label: `${Math.round((((base + by) % 360) + 360) % 360)}°` });
            },
            (moved) => moved && keepChanges(),
        );
    };

    const startEnd = (event: ReactPointerEvent, element: DesignElement, which: 0 | 1) => {
        event.stopPropagation();
        event.preventDefault();
        const ends = lineEnds(element);
        follow(
            event,
            (dx, dy, next) => {
                const point: [number, number] = [ends[which][0] + dx, ends[which][1] + dy];
                const other = ends[1 - which];
                if (next.shiftKey) {
                    const length = Math.hypot(point[0] - other[0], point[1] - other[1]);
                    const angle =
                        (Math.round((Math.atan2(point[1] - other[1], point[0] - other[0]) * 4) / Math.PI) * Math.PI) /
                        4;
                    point[0] = other[0] + Math.cos(angle) * length;
                    point[1] = other[1] + Math.sin(angle) * length;
                }
                const [from, to] = which === 0 ? [point, other] : [other, point];
                showLive({ changed: { [element.id]: engine.measure({ ...element, from, to }) } });
            },
            (moved) => moved && keepChanges(),
        );
    };

    const startCrop = (event: ReactPointerEvent, element: DesignElement) => {
        event.stopPropagation();
        const crop = element.crop ?? { x: 0.5, y: 0.5, zoom: 1 };
        const ratio = element.ratio ?? 1;
        const cover = Math.max(element.w / ratio, element.h) * crop.zoom;
        const spare = { x: cover * ratio - element.w, y: cover - element.h };
        const clamp = (value: number) => Math.min(1, Math.max(0, value));
        follow(
            event,
            (dx, dy) => {
                const [mx, my] = turn(dx, dy, -(element.rotation ?? 0));
                showLive({
                    changed: {
                        [element.id]: {
                            ...element,
                            crop: {
                                zoom: crop.zoom,
                                x: spare.x > 0.5 ? clamp(crop.x - mx / spare.x) : crop.x,
                                y: spare.y > 0.5 ? clamp(crop.y - my / spare.y) : crop.y,
                            },
                        },
                    },
                });
            },
            (moved) => moved && keepChanges(),
        );
    };

    const onPointerDown = (event: ReactPointerEvent) => {
        if (event.button !== 0) return;
        if (window.document.activeElement instanceof HTMLElement) window.document.activeElement.blur();
        setText(null);
        editor.goToSheet(page.id);
        if (tool === 'draw' && editable) {
            startStroke(event);
            return;
        }
        const { x, y } = pointOf(event);
        const target = elementAt(x, y);
        if (cropping && target?.id === cropping) {
            startCrop(event, target);
            return;
        }
        setCropping(null);
        // A selected element can be dragged although something lies on top of it.
        const inSelection =
            selected.length > 0 && !isLocked && selected.some((element) => hits(element, x, y, 6 / zoom));
        if (!target) {
            startMarquee(event);
            return;
        }
        const ids = withGroup(target);
        if (event.shiftKey) {
            const has = ids.every((id) => selection.includes(id));
            select(has ? selection.filter((id) => !ids.includes(id)) : [...new Set([...selection, ...ids])]);
            return;
        }
        if (inSelection) {
            startMove(event, selection, () => selection.length > 1 && !target.group && select(ids));
            return;
        }
        select(ids);
        if (target.locked) return;
        startMove(event, ids);
    };

    const onDoubleClick = (event: React.MouseEvent) => {
        if (tool === 'draw') return;
        const { x, y } = pointOf(event);
        const target = elementAt(x, y);
        if (!target) return;
        select([target.id]);
        if (!editable || target.locked) return;
        if (target.type === 'text' || target.type === 'shape' || target.type === 'table') {
            setText({ id: target.id, start: 0, end: 0 });
        } else if (target.type === 'image' && target.src) {
            setCropping(target.id);
        }
    };

    const single = shown.length === 1 ? shown[0] : null;
    const overlay = single ?? frame;
    const canChange = editable && !isLocked && !text && !live.move;

    return (
        <section aria-label={t('design.pages.number', { number })} className="mx-auto w-max" data-testid="design-sheet">
            <SheetHeader page={page} number={number} />
            <div
                ref={surface}
                data-sheet={page.id}
                className={cn(
                    'relative touch-none bg-white shadow-[var(--shadow-md)] select-none',
                    isActive &&
                        design.pages.length > 1 &&
                        'outline-2 outline-offset-2 outline-[var(--accent-primary)]/50',
                    tool === 'draw' && 'cursor-crosshair',
                )}
                style={{ width: width * zoom, height: height * zoom }}
                onPointerDown={onPointerDown}
                onDoubleClick={onDoubleClick}
                onContextMenu={(event) => {
                    event.preventDefault();
                    const at = pointOf(event);
                    const target = elementAt(at.x, at.y);
                    editor.goToSheet(page.id);
                    if (target && !selection.includes(target.id)) select(withGroup(target));
                    else if (!target) select([]);
                    onMenu(event, at);
                }}
            >
                {near && (
                    <svg
                        viewBox={`0 0 ${width} ${height}`}
                        width={width * zoom}
                        height={height * zoom}
                        className="block overflow-hidden"
                        role="img"
                        aria-label={page.name || t('design.pages.number', { number })}
                    >
                        <SheetBackground
                            engine={engine}
                            page={page}
                            width={width}
                            height={height}
                            prefix={`s${page.id}-`}
                        />
                        {page.elements.map((element) => {
                            if (element.id === text?.id && element.type === 'text') return null;
                            const moves = live.move && selection.includes(element.id) && !element.locked;
                            const now = live.changed?.[element.id] ?? element;
                            return (
                                <ElementDrawing
                                    key={element.id}
                                    engine={engine}
                                    generation={generation}
                                    element={
                                        element.id === text?.id && element.type === 'shape' ? withoutText(now) : now
                                    }
                                    prefix={`s${page.id}-`}
                                    dx={moves ? live.move?.dx : 0}
                                    dy={moves ? live.move?.dy : 0}
                                />
                            );
                        })}
                        {live.stroke && (
                            <polyline
                                points={live.stroke.map((point) => point.join(',')).join(' ')}
                                fill="none"
                                stroke={pen.color}
                                strokeWidth={pen.width}
                                strokeLinecap="round"
                                strokeLinejoin="round"
                            />
                        )}
                    </svg>
                )}
                {!!design.bleed && (
                    <div
                        className="pointer-events-none absolute border border-dashed border-[#dc2626]/60"
                        style={{ inset: -design.bleed * zoom }}
                    />
                )}
                {textElement &&
                    (textElement.type === 'table' ? (
                        <DesignTableEditor key={textElement.id} element={textElement} zoom={zoom} />
                    ) : (
                        <DesignTextEditor key={textElement.id} element={textElement} zoom={zoom} />
                    ))}
                {shown.length > 1 &&
                    shown.map((element) => (
                        <Outline key={element.id} box={element} zoom={zoom} move={live.move} className="opacity-60" />
                    ))}
                {overlay && !(single && isStraight(single)) && (
                    <Outline
                        box={overlay}
                        zoom={zoom}
                        move={live.move}
                        className={cn(cropping === single?.id && 'outline-dashed', isLocked && 'outline-dashed')}
                    >
                        {canChange &&
                            handlesOf(shown).map((handle) => (
                                <ResizeHandle
                                    key={handle}
                                    handle={handle}
                                    rotation={single?.rotation ?? 0}
                                    onPointerDown={(event) => startResize(event, handle)}
                                />
                            ))}
                        {canChange && single?.type !== 'line' && (
                            <button
                                type="button"
                                aria-label={t('design.canvas.rotate')}
                                className="pointer-events-auto absolute top-full left-1/2 mt-3 flex h-6 w-6 -translate-x-1/2 cursor-grab items-center justify-center rounded-full border border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] shadow-[var(--shadow-sm)] hover:text-[var(--accent-fg)]"
                                onPointerDown={startRotate}
                            >
                                <RotateCw className="h-3 w-3" />
                            </button>
                        )}
                    </Outline>
                )}
                {single?.type === 'line' &&
                    !live.move &&
                    editable &&
                    !isLocked &&
                    lineEnds(single).map(([x, y], index) => (
                        <button
                            key={index === 0 ? 'start' : 'end'}
                            type="button"
                            aria-label={t(index === 0 ? 'design.canvas.lineStart' : 'design.canvas.lineEnd')}
                            className="absolute h-3 w-3 -translate-1/2 cursor-move rounded-full border-2 border-[var(--accent-primary)] bg-white"
                            style={{ left: x * zoom, top: y * zoom }}
                            onPointerDown={(event) => startEnd(event, selected[0], index as 0 | 1)}
                        />
                    ))}
                {live.guides?.map((guide) => (
                    <div
                        key={`${guide.axis}${guide.at}`}
                        className="pointer-events-none absolute bg-[#db2777]"
                        style={
                            guide.axis === 'x'
                                ? {
                                      left: guide.at * zoom,
                                      top: guide.from * zoom,
                                      width: 1,
                                      height: (guide.to - guide.from) * zoom,
                                  }
                                : {
                                      top: guide.at * zoom,
                                      left: guide.from * zoom,
                                      height: 1,
                                      width: (guide.to - guide.from) * zoom,
                                  }
                        }
                    />
                ))}
                {live.marquee && (
                    <div
                        className="pointer-events-none absolute border border-[var(--accent-primary)] bg-[var(--accent-primary)]/10"
                        style={{
                            left: live.marquee.x * zoom,
                            top: live.marquee.y * zoom,
                            width: live.marquee.w * zoom,
                            height: live.marquee.h * zoom,
                        }}
                    />
                )}
                {live.label && frame && (
                    <div
                        className="pointer-events-none absolute -translate-x-1/2 rounded bg-[var(--text-primary)] px-1.5 py-0.5 text-xs whitespace-nowrap text-[var(--bg-canvas)] tabular-nums"
                        style={{ left: (frame.x + frame.w / 2) * zoom, top: (frame.y + frame.h) * zoom + 12 }}
                    >
                        {live.label}
                    </div>
                )}
            </div>
        </section>
    );
}

function withoutText(element: DesignElement): DesignElement {
    const { runs: _runs, text: _text, ...rest } = element;
    return rest;
}

function textScale(element: DesignElement, scale: number): Partial<DesignElement> {
    return {
        size: (element.size ?? 24) * scale,
        ...(element.runs?.some((run) => run.size)
            ? { runs: element.runs.map((run) => (run.size ? { ...run, size: run.size * scale } : run)) }
            : {}),
    };
}

function Outline({
    box,
    zoom,
    move,
    className,
    children,
}: {
    box: Box & { rotation?: number };
    zoom: number;
    move?: { dx: number; dy: number };
    className?: string;
    children?: React.ReactNode;
}) {
    return (
        <div
            className={cn('pointer-events-none absolute outline-[1.5px] outline-[var(--accent-primary)]', className)}
            style={{
                left: (box.x + (move?.dx ?? 0)) * zoom,
                top: (box.y + (move?.dy ?? 0)) * zoom,
                width: box.w * zoom,
                height: box.h * zoom,
                transform: box.rotation ? `rotate(${box.rotation}deg)` : undefined,
            }}
        >
            {children}
        </div>
    );
}

function ResizeHandle({
    handle,
    rotation,
    onPointerDown,
}: {
    handle: Handle;
    rotation: number;
    onPointerDown: (event: ReactPointerEvent) => void;
}) {
    const { t } = useTranslation();
    const cursor = CURSORS[Math.round((HANDLE_ANGLE[handle] + rotation) / 45) % 4];
    const isSide = handle.length === 1;
    return (
        <button
            type="button"
            tabIndex={-1}
            aria-label={t('design.canvas.resize')}
            data-handle={handle}
            className={cn(
                'pointer-events-auto absolute -translate-1/2 rounded-full border border-[var(--accent-primary)] bg-white shadow-sm after:absolute after:-inset-2',
                isSide ? (handle === 'n' || handle === 's' ? 'h-1.5 w-4' : 'h-4 w-1.5') : 'h-3 w-3',
            )}
            style={{
                cursor,
                left: handle.includes('w') ? 0 : handle.includes('e') ? '100%' : '50%',
                top: handle.includes('n') ? 0 : handle.includes('s') ? '100%' : '50%',
            }}
            onPointerDown={onPointerDown}
        />
    );
}

function SheetHeader({ page, number }: { page: DesignPage; number: number }) {
    const { t } = useTranslation();
    const { store, goToSheet, isSlides } = useDesignEditor();
    const { pages } = store.document;
    // The list beside the slides has these actions.
    if (isSlides) return null;
    if (!store.editable) return pages.length > 1 ? <div className="h-6" /> : null;
    const place = (to: number) => {
        const ids = pages.map((item) => item.id).filter((id) => id !== page.id);
        ids.splice(to, 0, page.id);
        store.run([{ op: 'arrange_pages', ids }]);
    };
    return (
        <div className="flex h-9 items-center gap-1 text-xs text-[var(--text-secondary)]">
            <span className="shrink-0 font-medium">{t('design.pages.number', { number })}</span>
            <input
                key={page.name ?? ''}
                defaultValue={page.name ?? ''}
                placeholder={t('design.pages.addName')}
                aria-label={t('design.pages.addName')}
                maxLength={200}
                className="field-sizing-content min-w-24 rounded px-1 py-0.5 outline-none hover:bg-[var(--bg-hover)] focus:bg-[var(--bg-elevated)]"
                onKeyDown={(event) => event.key === 'Enter' && event.currentTarget.blur()}
                onBlur={(event) =>
                    event.target.value !== (page.name ?? '') &&
                    store.run([{ op: 'update_page', page: page.id, set: { name: event.target.value } }])
                }
            />
            <span className="flex-1" />
            <Tooltip>
                <TooltipTrigger asChild>
                    <Button
                        variant="ghost"
                        size="icon"
                        className="h-7 w-7"
                        aria-label={t('design.pages.duplicate')}
                        onClick={() => store.run([{ op: 'copy_page', page: page.id }])}
                    >
                        <Copy className="h-3.5 w-3.5" />
                    </Button>
                </TooltipTrigger>
                <TooltipContent>{t('design.pages.duplicate')}</TooltipContent>
            </Tooltip>
            <DropdownMenu>
                <DropdownMenuTrigger asChild>
                    <Button variant="ghost" size="icon" className="h-7 w-7" aria-label={t('design.pages.more')}>
                        <MoreHorizontal className="h-3.5 w-3.5" />
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                    <DropdownMenuItem disabled={number === 1} onSelect={() => place(number - 2)}>
                        {t('design.pages.moveUp')}
                    </DropdownMenuItem>
                    <DropdownMenuItem disabled={number === pages.length} onSelect={() => place(number)}>
                        {t('design.pages.moveDown')}
                    </DropdownMenuItem>
                    <DropdownMenuItem
                        onSelect={() => {
                            const id = `p${Math.random().toString(36).slice(2, 9)}`;
                            store.run([{ op: 'add_page', page: { id, background: page.background }, index: number }]);
                            goToSheet(id);
                        }}
                    >
                        <Plus className="h-3.5 w-3.5" />
                        {t('design.pages.addAfter')}
                    </DropdownMenuItem>
                    <DropdownMenuItem
                        disabled={pages.length === 1}
                        onSelect={() => store.run([{ op: 'remove_page', page: page.id }])}
                    >
                        <Trash2 className="h-3.5 w-3.5" />
                        {t('design.pages.remove')}
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
        </div>
    );
}

export function DesignCanvas({ onMenu }: Pick<SheetProps, 'onMenu'>) {
    const { t } = useTranslation();
    const { store, goToSheet, isSlides, sheet, tool } = useDesignEditor();
    if (isSlides) {
        const { pages } = store.document;
        return (
            <div className="flex min-h-full w-max min-w-full flex-col justify-center gap-4 p-8">
                <Sheet key={sheet.id} page={sheet} number={pages.indexOf(sheet) + 1} onMenu={onMenu} />
                {store.editable && tool === 'select' && sheet.elements.length === 0 && <LayoutPicker />}
            </div>
        );
    }
    return (
        <div className="flex min-h-full w-max min-w-full flex-col gap-4 px-16 pt-4 pb-16">
            {store.document.pages.map((page, index) => (
                <Sheet key={page.id} page={page} number={index + 1} onMenu={onMenu} />
            ))}
            {store.editable && (
                <Button
                    variant="outline"
                    className="mx-auto mt-2"
                    onClick={() => {
                        const last = store.document.pages.at(-1);
                        const id = `p${Math.random().toString(36).slice(2, 9)}`;
                        store.run([{ op: 'add_page', page: { id, background: last?.background } }]);
                        goToSheet(id);
                    }}
                >
                    <Plus className="h-4 w-4" />
                    {t('design.pages.add')}
                </Button>
            )}
        </div>
    );
}
