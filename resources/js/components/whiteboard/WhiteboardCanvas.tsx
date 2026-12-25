import {
    ArrowDownToLine,
    ArrowUpToLine,
    ClipboardPaste,
    Copy,
    ExternalLink,
    ListPlus,
    ListTodo,
    Maximize,
    Minus,
    Pencil,
    Plus,
    StickyNote,
    Trash2,
} from 'lucide-react';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { openIssuePreview } from '@/components/issues/ProjectIssuePreview';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import {
    anchor,
    type Box,
    boxOf,
    connectorPath,
    copyElements,
    DEFAULT_SIZE,
    fitView,
    inPaintOrder,
    newId,
    overlaps,
    type Point,
    templateElements,
    toBoard,
    type View,
    WHITEBOARD_COLORS,
    type WhiteboardColor,
    type WhiteboardElement,
    type WhiteboardTemplate,
    withoutElements,
    withSectionContents,
    zoomAt,
} from '@/lib/whiteboard/elements';
import type { WhiteboardState } from '@/lib/whiteboard/useWhiteboard';
import type { Project } from '@/types/org';
import type { WhiteboardIssue } from '@/types/whiteboard';
import { ConvertNotesDialog } from './ConvertNotesDialog';
import { findIssues, IssuePickerDialog } from './IssuePickerDialog';
import { NOTE_COLORS, PEN_COLORS, strokePath, WhiteboardElementView } from './WhiteboardElementView';
import { FLOATING_BAR, FloatingButton, type Tool, toolForKey, WhiteboardPalette } from './WhiteboardPalette';

type Corner = 'nw' | 'ne' | 'sw' | 'se';
type Gesture =
    | { kind: 'pan'; start: Point; view: View }
    | { kind: 'move'; start: Point; origins: Map<string, Point>; clicked: string; moved: boolean }
    | { kind: 'resize'; id: string; corner: Corner; origin: Box; start: Point }
    | { kind: 'marquee'; start: Point; keep: Set<string> }
    | { kind: 'create'; id: string; start: Point; sized: boolean }
    | { kind: 'connect'; from: string }
    | { kind: 'pen'; points: Point[] };

const CLIPBOARD_TYPE = 'application/x-compasify-whiteboard';
const MIN_SIZE = 40;
const MENU_ICON = 'h-4 w-4 shrink-0 text-[var(--text-muted)]';
const LAYOUTS = ['brainstorm', 'retro', 'flow'] as const;
const NO_SELECTION: Set<string> = new Set();
const viewKey = (boardKey: string) => `whiteboard-view-${boardKey}`;

function savedView(boardKey: string): View | null {
    try {
        const view = JSON.parse(localStorage.getItem(viewKey(boardKey)) ?? 'null') as View | null;
        return view && [view.x, view.y, view.zoom].every(Number.isFinite) && view.zoom > 0 ? view : null;
    } catch {
        return null;
    }
}

const isText = (el: WhiteboardElement) => ['sticky', 'text', 'shape', 'section', 'connector'].includes(el.type);
const round = (point: Point): Point => ({ x: Math.round(point.x), y: Math.round(point.y) });

export function WhiteboardCanvas({
    boardKey,
    projectId,
    board,
    editable,
    issueProjects,
    onOpenIssue,
}: {
    /** Tells boards apart when remembering where someone was looking. */
    boardKey: string;
    /** Where issues are looked up first; without one, every project is searched. */
    projectId: number | null;
    /** Where notes can become issues. */
    issueProjects: Project[];
    board: WhiteboardState;
    editable: boolean;
    /** Shows an issue where the page around the board cannot. */
    onOpenIssue?: (issue: WhiteboardIssue) => void;
}) {
    const { t } = useTranslation();
    const { elements, issues, preview, commit, change, undo, redo, toIssue, addIssue } = board;
    const canvas = useRef<HTMLDivElement>(null);
    const [view, setView] = useState<View>({ x: 0, y: 0, zoom: 1 });
    const viewRef = useRef(view);
    const [tool, setTool] = useState<Tool>(editable ? 'select' : 'hand');
    const [spaceHeld, setSpaceHeld] = useState(false);
    const [selection, setSelection] = useState<Set<string>>(NO_SELECTION);
    const [editing, setEditing] = useState<string | null>(null);
    const [marquee, setMarquee] = useState<Box | null>(null);
    const [link, setLink] = useState<{ from: string; to: Box } | null>(null);
    const [stroke, setStroke] = useState<Point[] | null>(null);
    const [active, setActive] = useState(false);
    const [menu, setMenu] = useState<{ x: number; y: number; at: Point; onElement: boolean } | null>(null);
    const [picking, setPicking] = useState<Point | null>(null);
    const [converting, setConverting] = useState(false);
    const [choosing, setChoosing] = useState(false);
    const gesture = useRef<Gesture | null>(null);
    const hit = useRef<string | null>(null);
    const pointer = useRef<Point | null>(null);

    const byId = useMemo(() => new Map(elements.map((el) => [el.id, el])), [elements]);
    const painted = useMemo(() => inPaintOrder(elements), [elements]);
    const selected = elements.filter((el) => selection.has(el.id));
    const single = selected.length === 1 ? selected[0] : null;

    const moveView = useCallback(
        (next: View) => {
            viewRef.current = next;
            setView(next);
            try {
                localStorage.setItem(viewKey(boardKey), JSON.stringify(next));
            } catch {
                // The position is only a convenience.
            }
        },
        [boardKey],
    );

    const size = () => {
        const rect = canvas.current?.getBoundingClientRect();
        return { width: rect?.width ?? 800, height: rect?.height ?? 600 };
    };
    const fit = () => moveView(fitView(boxOf(elements), size().width, size().height));
    const zoomBy = (zoom: number) => {
        const { width, height } = size();
        moveView(zoomAt(viewRef.current, { x: width / 2, y: height / 2 }, zoom));
    };
    const onScreen = (event: { clientX: number; clientY: number }): Point => {
        const rect = canvas.current?.getBoundingClientRect();
        return { x: event.clientX - (rect?.left ?? 0), y: event.clientY - (rect?.top ?? 0) };
    };
    const center = (): Point => {
        const { width, height } = size();
        return toBoard({ x: width / 2, y: height / 2 }, viewRef.current);
    };
    const focusCanvas = () => canvas.current?.focus({ preventScroll: true });

    // Only when the board opens: afterwards the view belongs to the reader.
    useLayoutEffect(() => {
        const { width, height } = size();
        moveView(savedView(boardKey) ?? fitView(boxOf(elements), width, height));
        // Someone may already be typing elsewhere, such as the title of a new page.
        if (document.activeElement === document.body) focusCanvas();
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [boardKey]);

    // React listens to the wheel passively, which would let the browser zoom the page.
    useEffect(() => {
        const node = canvas.current;
        if (!node) return;
        const onWheel = (event: WheelEvent) => {
            event.preventDefault();
            const now = viewRef.current;
            if (event.ctrlKey || event.metaKey) {
                const rect = node.getBoundingClientRect();
                const step = Math.max(-50, Math.min(50, event.deltaY));
                const at = { x: event.clientX - rect.left, y: event.clientY - rect.top };
                moveView(zoomAt(now, at, now.zoom * Math.exp(-step * 0.005)));
                return;
            }
            const sideways = event.shiftKey && event.deltaX === 0;
            moveView({
                ...now,
                x: now.x - (sideways ? event.deltaY : event.deltaX),
                y: now.y - (sideways ? 0 : event.deltaY),
            });
        };
        node.addEventListener('wheel', onWheel, { passive: false });
        return () => node.removeEventListener('wheel', onWheel);
    }, [moveView]);

    const topZ = (list: WhiteboardElement[]) => Math.max(0, ...list.map((el) => el.z ?? 0));

    const insert = (added: WhiteboardElement[]) => {
        change((all) => {
            const z = topZ(all) + 1;
            return [...all, ...added.map((el, i) => ({ ...el, z: z + i }))];
        });
        setSelection(new Set(added.map((el) => el.id)));
    };

    const makeAt = (kind: Exclude<Tool, 'select' | 'hand' | 'connector' | 'pen'>, at: Point): WhiteboardElement => {
        const type = kind === 'sticky' || kind === 'text' || kind === 'section' ? kind : 'shape';
        return {
            id: newId(type),
            type,
            ...DEFAULT_SIZE[type],
            ...round(at),
            text: '',
            ...(type === 'sticky' && { color: 'yellow' as const }),
            ...(type === 'shape' && { shape: kind as 'rect' | 'ellipse' | 'diamond', color: 'blue' as const }),
            ...(type === 'section' && { color: 'gray' as const }),
        };
    };
    const centered = (el: WhiteboardElement): WhiteboardElement => ({
        ...el,
        ...round({ x: el.x - el.w / 2, y: el.y - el.h / 2 }),
    });

    const startFrom = (template: WhiteboardTemplate) => {
        const start = templateElements(template, (key) => t(`whiteboardHub.templateText.${key}`));
        change((all) => [...all, ...start]);
        moveView(fitView(boxOf(start), size().width, size().height));
        focusCanvas();
    };

    const addSticky = (at: Point) => {
        const note = centered(makeAt('sticky', at));
        insert([note]);
        setEditing(note.id);
    };

    const placeIssues = (list: WhiteboardIssue[], at: Point) => {
        for (const issue of list) addIssue(issue);
        insert(
            list.map((issue, i) => ({
                id: newId('issue'),
                type: 'issue' as const,
                ...DEFAULT_SIZE.issue,
                ...round({
                    x: at.x - DEFAULT_SIZE.issue.w / 2 + (i % 3) * (DEFAULT_SIZE.issue.w + 20),
                    y: at.y - DEFAULT_SIZE.issue.h / 2 + Math.floor(i / 3) * (DEFAULT_SIZE.issue.h + 20),
                }),
                linked_issue_id: issue.id,
                issue_key: issue.key,
            })),
        );
    };

    const remove = () => {
        if (selection.size === 0) return;
        change((all) => withoutElements(all, selection));
        setSelection(NO_SELECTION);
        setEditing(null);
        focusCanvas();
    };

    /** The selection with the contents of its sections and the connectors between them. */
    const selectedGroup = () => {
        const ids = withSectionContents(elements, selection);
        return elements.filter(
            (el) => ids.has(el.id) || (el.type === 'connector' && ids.has(el.from ?? '') && ids.has(el.to ?? '')),
        );
    };
    const duplicate = () => {
        const copies = copyElements(selectedGroup(), { x: 24, y: 24 });
        if (copies.length > 0) insert(copies);
    };
    const paint = (color: WhiteboardColor) =>
        change((all) => all.map((el) => (selection.has(el.id) && el.type !== 'issue' ? { ...el, color } : el)));
    const restack = (toFront: boolean) =>
        change((all) => {
            const z = toFront ? topZ(all) + 1 : Math.min(0, ...all.map((el) => el.z ?? 0)) - 1;
            return all.map((el) => (selection.has(el.id) ? { ...el, z } : el));
        });

    const convertible =
        issueProjects.length > 0
            ? selected.filter((el) => el.type === 'sticky' && !el.linked_issue_id && !el.issue_key && el.text?.trim())
            : [];
    const convert = () => {
        if (issueProjects.length > 1) setChoosing(true);
        else void convertIn(issueProjects[0].id);
    };
    const convertIn = async (target: number) => {
        if (converting) return;
        setChoosing(false);
        setConverting(true);
        const keys: string[] = [];
        for (const note of convertible) {
            const result = await toIssue(note.id, target);
            if (!result.key) {
                toast.error(result.error ?? t('errors.serverErrorTitle'));
                break;
            }
            keys.push(result.key);
        }
        setConverting(false);
        if (keys.length > 0) toast.success(t('whiteboardHub.convertedToast', { keys: keys.join(', ') }));
    };

    const openIssue = (el: WhiteboardElement) => {
        const issue = issues.get(el.linked_issue_id ?? 0);
        if (issue && onOpenIssue) onOpenIssue(issue);
        else if (issue) openIssuePreview({ id: issue.id, fullUrl: `/browse/${issue.key}` });
    };

    const stopEditing = useCallback(() => {
        setEditing(null);
        commit();
        // Hand the keyboard back to the board, unless the click that ended the edit went elsewhere.
        window.setTimeout(() => {
            if (document.activeElement === document.body) canvas.current?.focus({ preventScroll: true });
        });
    }, [commit]);
    const onText = useCallback(
        (id: string, text: string, height: number) =>
            preview((all) => all.map((el) => (el.id === id ? { ...el, text, h: Math.max(el.h, height) } : el))),
        [preview],
    );
    const edit = (el: WhiteboardElement) => {
        if (!editable) return;
        if (el.type === 'issue') openIssue(el);
        else if (isText(el)) {
            setSelection(new Set([el.id]));
            setEditing(el.id);
        }
    };

    const connect = (from: string, to: string) => {
        if (from === to || elements.some((el) => el.type === 'connector' && el.from === from && el.to === to)) return;
        insert([{ id: newId('connector'), type: 'connector', x: 0, y: 0, w: 0, h: 0, from, to }]);
    };

    /** The element under the pointer; the event itself always goes to the canvas while it is captured. */
    const elementAt = (event: { clientX: number; clientY: number }): WhiteboardElement | undefined => {
        const node = document
            .elementsFromPoint(event.clientX, event.clientY)
            .find((n) => canvas.current?.contains(n) && n.closest('[data-element]'));
        return byId.get(node?.closest<HTMLElement>('[data-element]')?.dataset.element ?? '');
    };

    const onPointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
        if (event.button === 2 || gesture.current) return;
        focusCanvas();
        const start = onScreen(event);
        const at = toBoard(start, viewRef.current);
        const target = event.target as HTMLElement;
        const el = byId.get(target.closest<HTMLElement>('[data-element]')?.dataset.element ?? '');
        hit.current = el?.id ?? null;
        event.currentTarget.setPointerCapture(event.pointerId);
        // Prevents text selection; the focus was already moved above.
        event.preventDefault();
        setActive(true);

        const emptyTouch = event.pointerType === 'touch' && tool === 'select' && !el;
        if (tool === 'hand' || spaceHeld || event.button === 1 || emptyTouch) {
            if (emptyTouch) setSelection(NO_SELECTION);
            gesture.current = { kind: 'pan', start, view: viewRef.current };
            return;
        }
        if (tool === 'pen') {
            gesture.current = { kind: 'pen', points: [at] };
            setStroke([at]);
            return;
        }
        const linkFrom = target.dataset.link ?? (tool === 'connector' && el?.type !== 'connector' ? el?.id : undefined);
        if (linkFrom) {
            gesture.current = { kind: 'connect', from: linkFrom };
            return;
        }
        if (tool === 'connector') return;
        if (tool !== 'select') {
            const made = makeAt(tool, at);
            preview((all) => [...all, { ...made, z: topZ(all) + 1 }]);
            setSelection(new Set([made.id]));
            gesture.current = { kind: 'create', id: made.id, start: at, sized: false };
            return;
        }
        const corner = target.dataset.corner as Corner | undefined;
        if (corner && single) {
            gesture.current = { kind: 'resize', id: single.id, corner, start: at, origin: { ...single } };
            return;
        }
        if (!el) {
            const keep = event.shiftKey ? selection : NO_SELECTION;
            setSelection(keep);
            gesture.current = { kind: 'marquee', start: at, keep };
            return;
        }
        let ids = selection;
        if (event.shiftKey) {
            ids = new Set(selection);
            if (!ids.delete(el.id)) ids.add(el.id);
        } else if (!selection.has(el.id)) ids = new Set([el.id]);
        setSelection(ids);
        const moving = withSectionContents(elements, ids);
        gesture.current = {
            kind: 'move',
            start: at,
            clicked: event.shiftKey ? '' : el.id,
            moved: false,
            origins: new Map(elements.filter((e) => moving.has(e.id)).map((e) => [e.id, { x: e.x, y: e.y }])),
        };
    };

    const onPointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
        const screen = onScreen(event);
        const at = toBoard(screen, viewRef.current);
        pointer.current = at;
        const now = gesture.current;
        if (!now) return;
        if (now.kind === 'pan') {
            moveView({
                ...now.view,
                x: now.view.x + screen.x - now.start.x,
                y: now.view.y + screen.y - now.start.y,
            });
        } else if (now.kind === 'move') {
            const dx = at.x - now.start.x;
            const dy = at.y - now.start.y;
            if (!now.moved && Math.hypot(dx, dy) * viewRef.current.zoom < 4) return;
            now.moved = true;
            preview((all) =>
                all.map((el) => {
                    const origin = now.origins.get(el.id);
                    if (!origin || el.type === 'connector') return el;
                    return { ...el, ...round({ x: origin.x + dx, y: origin.y + dy }) };
                }),
            );
        } else if (now.kind === 'resize') {
            const dx = at.x - now.start.x;
            const dy = at.y - now.start.y;
            const { origin, corner } = now;
            const w = Math.max(MIN_SIZE, Math.round(origin.w + (corner.endsWith('e') ? dx : -dx)));
            const h = Math.max(MIN_SIZE, Math.round(origin.h + (corner.startsWith('s') ? dy : -dy)));
            const x = corner.endsWith('e') ? origin.x : origin.x + origin.w - w;
            const y = corner.startsWith('s') ? origin.y : origin.y + origin.h - h;
            preview((all) => all.map((el) => (el.id === now.id ? { ...el, x, y, w, h } : el)));
        } else if (now.kind === 'create') {
            const box = {
                x: Math.round(Math.min(at.x, now.start.x)),
                y: Math.round(Math.min(at.y, now.start.y)),
                w: Math.round(Math.abs(at.x - now.start.x)),
                h: Math.round(Math.abs(at.y - now.start.y)),
            };
            if (!now.sized && box.w < 20 && box.h < 20) return;
            now.sized = true;
            const w = Math.max(MIN_SIZE, box.w);
            const h = Math.max(MIN_SIZE, box.h);
            preview((all) => all.map((el) => (el.id === now.id ? { ...el, ...box, w, h } : el)));
        } else if (now.kind === 'marquee') {
            const box = {
                x: Math.min(at.x, now.start.x),
                y: Math.min(at.y, now.start.y),
                w: Math.abs(at.x - now.start.x),
                h: Math.abs(at.y - now.start.y),
            };
            setMarquee(box);
            const inside = elements.filter((el) => el.type !== 'connector' && overlaps(box, el)).map((el) => el.id);
            setSelection(new Set([...now.keep, ...inside]));
        } else if (now.kind === 'connect') {
            const over = elementAt(event);
            const to = over && over.id !== now.from && over.type !== 'connector' ? over : { ...at, w: 0, h: 0 };
            setLink({ from: now.from, to });
        } else {
            const last = now.points[now.points.length - 1];
            if (Math.hypot(at.x - last.x, at.y - last.y) * viewRef.current.zoom < 2) return;
            now.points = [...now.points, at];
            setStroke(now.points);
        }
    };

    const finishConnector = (from: string, event: React.PointerEvent) => {
        const over = elementAt(event);
        const origin = byId.get(from);
        if (over && over.type !== 'connector' && over.id !== from && over.type !== 'section') {
            connect(from, over.id);
            return;
        }
        if (over?.id === from || !origin || !link) return;
        // Dropped on empty space: carry on with the next step right there.
        const at = toBoard(onScreen(event), viewRef.current);
        const kind = origin.type === 'shape' ? (origin.shape ?? 'rect') : 'sticky';
        const node = centered({ ...makeAt(kind, at), ...(origin.color && { color: origin.color }) });
        change((all) => [
            ...all,
            { ...node, z: topZ(all) + 1 },
            { id: newId('connector'), type: 'connector', x: 0, y: 0, w: 0, h: 0, from, to: node.id },
        ]);
        setSelection(new Set([node.id]));
        setEditing(node.id);
    };

    const onPointerUp = (event: React.PointerEvent<HTMLDivElement>) => {
        const now = gesture.current;
        gesture.current = null;
        setActive(false);
        if (!now) return;
        if (now.kind === 'move') {
            if (now.moved) commit();
            else if (now.clicked) setSelection(new Set([now.clicked]));
        } else if (now.kind === 'resize') {
            commit();
        } else if (now.kind === 'create') {
            if (!now.sized) {
                preview((all) => all.map((el) => (el.id === now.id && el.type !== 'text' ? centered(el) : el)));
            }
            commit();
            setTool('select');
            setEditing(now.id);
        } else if (now.kind === 'marquee') {
            setMarquee(null);
        } else if (now.kind === 'connect') {
            finishConnector(now.from, event);
            setLink(null);
            setTool('select');
        } else if (now.kind === 'pen') {
            setStroke(null);
            if (now.points.length > 1) {
                const x = Math.min(...now.points.map((p) => p.x));
                const y = Math.min(...now.points.map((p) => p.y));
                const w = Math.max(...now.points.map((p) => p.x)) - x;
                const h = Math.max(...now.points.map((p) => p.y)) - y;
                const mark: WhiteboardElement = {
                    id: newId('draw'),
                    type: 'draw',
                    ...round({ x, y }),
                    w: Math.max(4, Math.round(w)),
                    h: Math.max(4, Math.round(h)),
                    color: 'gray',
                    points: now.points.map((p) => [Math.round(p.x - x), Math.round(p.y - y)]),
                };
                change((all) => [...all, { ...mark, z: topZ(all) + 1 }]);
            }
        } else if (now.kind === 'pan' && !editable && hit.current) {
            const moved = Math.hypot(onScreen(event).x - now.start.x, onScreen(event).y - now.start.y);
            const el = byId.get(hit.current);
            if (el && moved < 4) openIssue(el);
        }
    };

    const onDoubleClick = (event: React.MouseEvent) => {
        if (!editable || tool !== 'select') return;
        const el = byId.get(hit.current ?? '');
        if (el) edit(el);
        else addSticky(toBoard(onScreen(event), viewRef.current));
    };

    const onContextMenu = (event: React.MouseEvent) => {
        event.preventDefault();
        if (!editable) return;
        const el = byId.get(
            (event.target as HTMLElement).closest<HTMLElement>('[data-element]')?.dataset.element ?? '',
        );
        if (el && !selection.has(el.id)) setSelection(new Set([el.id]));
        if (!el) setSelection(NO_SELECTION);
        setMenu({
            x: event.clientX,
            y: event.clientY,
            at: toBoard(onScreen(event), viewRef.current),
            onElement: Boolean(el),
        });
    };

    const onKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
        if (event.target !== event.currentTarget) return;
        const mod = event.ctrlKey || event.metaKey;
        const key = event.key.toLowerCase();
        const run = (action: () => void) => {
            event.preventDefault();
            event.stopPropagation();
            action();
        };
        if (event.key === ' ') return run(() => setSpaceHeld(true));
        if (!mod && !event.altKey) {
            if (event.key === '+' || event.key === '=') return run(() => zoomBy(viewRef.current.zoom * 1.25));
            if (event.key === '-') return run(() => zoomBy(viewRef.current.zoom / 1.25));
            if (event.key === '0') return run(() => zoomBy(1));
            if (event.code === 'Digit1' && event.shiftKey) return run(fit);
        }
        if (!editable) return;
        if (mod) {
            if (key === 'z') return run(event.shiftKey ? redo : undo);
            if (key === 'y') return run(redo);
            if (key === 'd') return run(duplicate);
            if (key === 'a') return run(() => setSelection(new Set(elements.map((el) => el.id))));
            return;
        }
        if (event.altKey) return;
        if (event.key === 'Escape') {
            if (tool === 'select' && selection.size === 0) return;
            return run(() => {
                setTool('select');
                setSelection(NO_SELECTION);
            });
        }
        if (event.key === 'Delete' || event.key === 'Backspace') return run(remove);
        if (event.key === 'Enter' && single) return run(() => edit(single));
        const arrows: Record<string, [number, number]> = {
            ArrowLeft: [-1, 0],
            ArrowRight: [1, 0],
            ArrowUp: [0, -1],
            ArrowDown: [0, 1],
        };
        const arrow = arrows[event.key];
        if (arrow && selection.size > 0) {
            const by = event.shiftKey ? 32 : 8;
            const ids = withSectionContents(elements, selection);
            return run(() =>
                change((all) =>
                    all.map((el) =>
                        ids.has(el.id) && el.type !== 'connector'
                            ? { ...el, x: el.x + arrow[0] * by, y: el.y + arrow[1] * by }
                            : el,
                    ),
                ),
            );
        }
        if (event.shiftKey) return;
        if (key === 'i') return run(() => setPicking(center()));
        const picked = toolForKey(key);
        if (picked) run(() => setTool(picked));
    };

    const onCopy = (event: React.ClipboardEvent, cut = false) => {
        if (event.target !== event.currentTarget || selection.size === 0) return;
        event.preventDefault();
        const group = selectedGroup();
        event.clipboardData.setData(CLIPBOARD_TYPE, JSON.stringify(group));
        event.clipboardData.setData('text/plain', group.flatMap((el) => el.text || el.issue_key || []).join('\n'));
        if (cut && editable) remove();
    };

    const pasteText = async (text: string, at: Point) => {
        const key = text.match(/^(?:https?:\/\/\S+\/browse\/)?([A-Z][A-Z0-9]*-\d+)$/i)?.[1]?.toUpperCase();
        if (key) {
            const issue = (await findIssues(key))?.find((found) => found.key === key);
            if (issue) return placeIssues([issue], at);
        }
        insert([centered({ ...makeAt('sticky', at), text: text.slice(0, 2000) })]);
    };

    const pasteData = (own: string, text: string, at: Point) => {
        if (own) {
            const copied = JSON.parse(own) as WhiteboardElement[];
            const box = boxOf(copied);
            if (!box) return;
            insert(copyElements(copied, round({ x: at.x - box.x - box.w / 2, y: at.y - box.y - box.h / 2 })));
        } else if (text.trim()) void pasteText(text.trim(), at);
    };

    const onPaste = (event: React.ClipboardEvent) => {
        if (!editable || event.target !== event.currentTarget) return;
        event.preventDefault();
        pasteData(
            event.clipboardData.getData(CLIPBOARD_TYPE),
            event.clipboardData.getData('text/plain'),
            pointer.current ?? center(),
        );
    };

    const chooseTool = (next: Tool) => {
        setTool(next);
        focusCanvas();
    };

    const renderElement = (el: WhiteboardElement) => (
        <WhiteboardElementView
            key={el.id}
            element={el}
            issue={issues.get(el.linked_issue_id ?? 0)}
            selected={selection.has(el.id)}
            editing={editing === el.id}
            editable={editable}
            onText={onText}
            onDone={stopEditing}
        />
    );

    const connectors = painted.flatMap((el) => {
        const from = byId.get(el.from ?? '');
        const to = byId.get(el.to ?? '');
        return el.type === 'connector' && from && to ? [{ el, ...connectorPath(from, to) }] : [];
    });
    const linkFrom = link && byId.get(link.from);

    const box = boxOf(selected);
    const toolbarAt = box && {
        left: Math.min(Math.max((box.x + box.w / 2) * view.zoom + view.x, 150), Math.max(150, size().width - 150)),
        // Above the selection, or below it when there is no room.
        top: Math.max(
            12,
            box.y * view.zoom + view.y > 70
                ? box.y * view.zoom + view.y - 66
                : Math.min((box.y + box.h) * view.zoom + view.y + 28, size().height - 110),
        ),
    };
    const colorable = selected.some((el) => el.type !== 'issue' && el.type !== 'connector' && el.type !== 'text');
    const cursor =
        tool === 'hand' || spaceHeld
            ? active
                ? 'cursor-grabbing **:cursor-grabbing'
                : 'cursor-grab **:cursor-grab'
            : tool === 'select'
              ? 'cursor-default'
              : 'cursor-crosshair **:cursor-crosshair';
    const closeMenu = () => setMenu(null);
    const closePicker = () => {
        setPicking(null);
        // After the dialog has let go of the focus.
        window.setTimeout(focusCanvas, 50);
    };
    const pasteFromMenu = async (at: Point) => {
        const text = await navigator.clipboard?.readText().catch(() => '');
        if (text?.trim()) void pasteText(text.trim(), at);
        else toast.info(t('whiteboardHub.pasteHint'));
    };

    return (
        <div className="@container relative min-h-0 flex-1 overflow-hidden rounded-lg border border-[var(--border-default)]">
            <div
                ref={canvas}
                role="application"
                tabIndex={0}
                aria-label={t('whiteboardHub.canvas')}
                data-testid="whiteboard-canvas"
                className={cn(
                    'absolute inset-0 touch-none overflow-hidden bg-[var(--bg-subtle)] outline-none select-none',
                    cursor,
                )}
                style={{
                    backgroundImage: 'radial-gradient(var(--border-default) 1px, transparent 1px)',
                    backgroundSize: `${24 * view.zoom * (view.zoom < 0.5 ? 4 : 1)}px ${24 * view.zoom * (view.zoom < 0.5 ? 4 : 1)}px`,
                    backgroundPosition: `${view.x}px ${view.y}px`,
                }}
                onPointerDown={onPointerDown}
                onPointerMove={onPointerMove}
                onPointerUp={onPointerUp}
                onPointerCancel={onPointerUp}
                onDoubleClick={onDoubleClick}
                onContextMenu={onContextMenu}
                onKeyDown={onKeyDown}
                onKeyUp={(event) => event.key === ' ' && setSpaceHeld(false)}
                onBlur={() => setSpaceHeld(false)}
                onCopy={(event) => onCopy(event)}
                onCut={(event) => onCopy(event, true)}
                onPaste={onPaste}
            >
                <div
                    className="absolute top-0 left-0 origin-top-left"
                    style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.zoom})` }}
                >
                    {painted.filter((el) => el.type === 'section').map(renderElement)}
                    <svg className="pointer-events-none absolute top-0 left-0 h-px w-px overflow-visible">
                        <defs>
                            <marker
                                id="whiteboard-arrow"
                                viewBox="0 0 10 10"
                                refX="9"
                                refY="5"
                                markerWidth="7"
                                markerHeight="7"
                                orient="auto-start-reverse"
                            >
                                <path d="M 0 0 L 10 5 L 0 10 z" className="fill-[var(--text-muted)]" />
                            </marker>
                        </defs>
                        {connectors.map(({ el, d }) => (
                            <g key={el.id} data-element={el.id} data-testid="whiteboard-connector">
                                <path
                                    d={d}
                                    fill="none"
                                    stroke="transparent"
                                    strokeWidth={14}
                                    className="cursor-pointer"
                                    style={{ pointerEvents: 'stroke' }}
                                />
                                <path
                                    d={d}
                                    fill="none"
                                    strokeWidth={selection.has(el.id) ? 3 : 2}
                                    markerEnd="url(#whiteboard-arrow)"
                                    className={
                                        selection.has(el.id)
                                            ? 'stroke-[var(--accent-primary)]'
                                            : 'stroke-[var(--text-muted)]'
                                    }
                                />
                            </g>
                        ))}
                        {link && linkFrom && (
                            <path
                                d={connectorPath(linkFrom, link.to).d}
                                fill="none"
                                strokeWidth={2}
                                strokeDasharray="6 4"
                                markerEnd="url(#whiteboard-arrow)"
                                className="stroke-[var(--accent-primary)]"
                            />
                        )}
                    </svg>
                    {connectors
                        .filter(({ el }) => el.text || editing === el.id)
                        .map(({ el, middle }) => (
                            <div
                                key={el.id}
                                data-element={el.id}
                                style={{ left: middle.x, top: middle.y }}
                                className="absolute w-max max-w-40 -translate-x-1/2 -translate-y-1/2 rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-center text-xs text-[var(--text-secondary)] shadow-2xs"
                            >
                                {editing === el.id ? (
                                    <input
                                        autoFocus
                                        value={el.text ?? ''}
                                        maxLength={80}
                                        aria-label={t('whiteboardHub.connectorLabel')}
                                        placeholder={t('whiteboardHub.connectorLabel')}
                                        className="w-28 bg-transparent text-center outline-none"
                                        onChange={(event) => onText(el.id, event.target.value, 0)}
                                        onBlur={stopEditing}
                                        onPointerDown={(event) => event.stopPropagation()}
                                        onKeyDown={(event) => {
                                            event.stopPropagation();
                                            if (event.key === 'Enter' || event.key === 'Escape') {
                                                event.preventDefault();
                                                stopEditing();
                                            }
                                        }}
                                    />
                                ) : (
                                    el.text
                                )}
                            </div>
                        ))}
                    {painted.filter((el) => el.type !== 'section' && el.type !== 'connector').map(renderElement)}
                    {stroke && (
                        <svg className="pointer-events-none absolute top-0 left-0 h-px w-px overflow-visible">
                            <path
                                d={strokePath(stroke.map((p) => [p.x, p.y]))}
                                fill="none"
                                strokeWidth={3}
                                strokeLinecap="round"
                                className={PEN_COLORS.gray}
                            />
                        </svg>
                    )}
                    {editable &&
                        tool === 'select' &&
                        single &&
                        single.type !== 'connector' &&
                        !editing &&
                        gesture.current?.kind !== 'move' && (
                            <>
                                {single.type !== 'draw' &&
                                    (['nw', 'ne', 'sw', 'se'] as const).map((corner) => (
                                        <span
                                            key={corner}
                                            data-corner={corner}
                                            className={cn(
                                                'absolute rounded-xs border-2 border-[var(--accent-primary)] bg-[var(--bg-elevated)]',
                                                corner === 'nw' || corner === 'se'
                                                    ? 'cursor-nwse-resize'
                                                    : 'cursor-nesw-resize',
                                            )}
                                            style={{
                                                width: 10 / view.zoom,
                                                height: 10 / view.zoom,
                                                left: single.x + (corner.endsWith('e') ? single.w : 0) - 5 / view.zoom,
                                                top: single.y + (corner.startsWith('s') ? single.h : 0) - 5 / view.zoom,
                                            }}
                                        />
                                    ))}
                                {single.type !== 'section' &&
                                    (['top', 'right', 'bottom', 'left'] as const).map((side) => {
                                        const at = anchor(single, side);
                                        const off = 16 / view.zoom;
                                        return (
                                            <span
                                                key={side}
                                                data-link={single.id}
                                                title={t('whiteboardHub.dragToConnect')}
                                                className="absolute cursor-crosshair rounded-full border-2 border-[var(--bg-elevated)] bg-[var(--accent-primary)] opacity-70 hover:opacity-100"
                                                style={{
                                                    width: 12 / view.zoom,
                                                    height: 12 / view.zoom,
                                                    left:
                                                        at.x +
                                                        (side === 'left' ? -off : side === 'right' ? off : 0) -
                                                        6 / view.zoom,
                                                    top:
                                                        at.y +
                                                        (side === 'top' ? -off : side === 'bottom' ? off : 0) -
                                                        6 / view.zoom,
                                                }}
                                            />
                                        );
                                    })}
                            </>
                        )}
                    {marquee && (
                        <div
                            className="pointer-events-none absolute border border-[var(--accent-primary)] bg-[var(--accent-primary)]/10"
                            style={{ left: marquee.x, top: marquee.y, width: marquee.w, height: marquee.h }}
                        />
                    )}
                </div>
            </div>

            {elements.length === 0 && !stroke && (
                <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-3 p-6 pb-20 text-center text-sm text-[var(--text-muted)]">
                    {t(editable ? 'whiteboardHub.blankHint' : 'whiteboardHub.blankReadOnly')}
                    {editable && (
                        <div className="pointer-events-auto flex flex-wrap justify-center gap-2">
                            {LAYOUTS.map((template) => (
                                <Button
                                    key={template}
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    title={t(`whiteboardHub.templateHints.${template}`)}
                                    onClick={() => startFrom(template)}
                                >
                                    {t(`whiteboardHub.templates.${template}`)}
                                </Button>
                            ))}
                        </div>
                    )}
                </div>
            )}

            {editable && toolbarAt && !active && !editing && !menu && (
                <div
                    role="toolbar"
                    aria-label={t('whiteboardHub.selectionTools')}
                    className={cn(FLOATING_BAR, 'absolute z-10 -translate-x-1/2')}
                    style={toolbarAt}
                    data-testid="whiteboard-selection-toolbar"
                >
                    {colorable &&
                        WHITEBOARD_COLORS.map((color) => (
                            <button
                                key={color}
                                type="button"
                                title={t(`whiteboardHub.color.${color}`)}
                                aria-label={t(`whiteboardHub.color.${color}`)}
                                aria-pressed={selected.every((el) => el.color === color)}
                                onClick={() => {
                                    paint(color);
                                    focusCanvas();
                                }}
                                className={cn(
                                    'mx-0.5 h-5 w-5 shrink-0 cursor-pointer rounded-full border-2',
                                    NOTE_COLORS[color],
                                    selected.every((el) => el.color === color) &&
                                        'outline-2 outline-offset-1 outline-[var(--accent-primary)]',
                                )}
                            />
                        ))}
                    {colorable && <span className="mx-1 h-5 w-px bg-[var(--border-default)]" />}
                    {convertible.length > 0 && (
                        <FloatingButton
                            icon={ListTodo}
                            label={t('whiteboardHub.convertSticky')}
                            disabled={converting}
                            onClick={() => convert()}
                            data-testid="whiteboard-convert"
                        />
                    )}
                    {single && issues.has(single.linked_issue_id ?? 0) && (
                        <FloatingButton
                            icon={ExternalLink}
                            label={t('whiteboardHub.openIssue')}
                            onClick={() => openIssue(single)}
                        />
                    )}
                    {single && isText(single) && (
                        <FloatingButton
                            icon={Pencil}
                            label={t('whiteboardHub.editText')}
                            shortcut="Enter"
                            onClick={() => edit(single)}
                        />
                    )}
                    {selected.some((el) => el.type !== 'connector') && (
                        <FloatingButton
                            icon={Copy}
                            label={t('whiteboardHub.duplicate')}
                            shortcut="Ctrl+D"
                            onClick={duplicate}
                        />
                    )}
                    <FloatingButton
                        icon={Trash2}
                        label={t('common.delete')}
                        shortcut="Del"
                        className="text-[var(--danger-fg)]"
                        onClick={remove}
                    />
                </div>
            )}

            {editable && !toolbarAt && single?.type === 'connector' && !editing && (
                <div className={cn(FLOATING_BAR, 'absolute top-3 left-1/2 z-10 -translate-x-1/2')}>
                    <FloatingButton
                        icon={Pencil}
                        side="bottom"
                        label={t('whiteboardHub.connectorLabel')}
                        shortcut="Enter"
                        onClick={() => edit(single)}
                    />
                    <FloatingButton
                        icon={Trash2}
                        side="bottom"
                        label={t('common.delete')}
                        shortcut="Del"
                        className="text-[var(--danger-fg)]"
                        onClick={remove}
                    />
                </div>
            )}

            {editable && <WhiteboardPalette tool={tool} onTool={chooseTool} onAddIssues={() => setPicking(center())} />}

            <div
                className={cn(
                    FLOATING_BAR,
                    'absolute right-3 bottom-3 z-10 @max-[780px]:top-3 @max-[780px]:bottom-auto',
                )}
            >
                <FloatingButton
                    icon={Minus}
                    label={t('whiteboardHub.zoomOut')}
                    shortcut="-"
                    onClick={() => zoomBy(view.zoom / 1.25)}
                />
                <button
                    type="button"
                    title={t('whiteboardHub.zoomReset')}
                    onClick={() => zoomBy(1)}
                    className="h-8 w-12 cursor-pointer rounded-md text-xs text-[var(--text-secondary)] tabular-nums hover:bg-[var(--bg-hover)]"
                    data-testid="whiteboard-zoom"
                >
                    {Math.round(view.zoom * 100)}%
                </button>
                <FloatingButton
                    icon={Plus}
                    label={t('whiteboardHub.zoomIn')}
                    shortcut="+"
                    onClick={() => zoomBy(view.zoom * 1.25)}
                />
                <FloatingButton icon={Maximize} label={t('whiteboardHub.fit')} shortcut="Shift+1" onClick={fit} />
            </div>

            {menu && (
                <DropdownMenu open onOpenChange={(open) => !open && closeMenu()}>
                    <DropdownMenuTrigger asChild>
                        <button
                            type="button"
                            aria-hidden="true"
                            tabIndex={-1}
                            className="pointer-events-none fixed size-px opacity-0"
                            style={{ left: menu.x, top: menu.y }}
                        />
                    </DropdownMenuTrigger>
                    <DropdownMenuContent
                        side="right"
                        align="start"
                        sideOffset={2}
                        collisionPadding={8}
                        className="w-60"
                        data-testid="whiteboard-menu"
                        onContextMenu={(event) => event.preventDefault()}
                        onCloseAutoFocus={(event) => {
                            event.preventDefault();
                            if (!editing) focusCanvas();
                        }}
                    >
                        {menu.onElement ? (
                            <>
                                {single && isText(single) && (
                                    <DropdownMenuItem onSelect={() => edit(single)}>
                                        <Pencil className={MENU_ICON} />
                                        {t('whiteboardHub.editText')}
                                    </DropdownMenuItem>
                                )}
                                {single && issues.has(single.linked_issue_id ?? 0) && (
                                    <DropdownMenuItem onSelect={() => openIssue(single)}>
                                        <ExternalLink className={MENU_ICON} />
                                        {t('whiteboardHub.openIssue')}
                                    </DropdownMenuItem>
                                )}
                                {convertible.length > 0 && (
                                    <DropdownMenuItem disabled={converting} onSelect={() => convert()}>
                                        <ListTodo className={MENU_ICON} />
                                        {t('whiteboardHub.convertSticky')}
                                    </DropdownMenuItem>
                                )}
                                {selected.some((el) => el.type !== 'connector') && (
                                    <>
                                        <DropdownMenuItem onSelect={duplicate}>
                                            <Copy className={MENU_ICON} />
                                            {t('whiteboardHub.duplicate')}
                                        </DropdownMenuItem>
                                        <DropdownMenuSeparator />
                                        <DropdownMenuItem onSelect={() => restack(true)}>
                                            <ArrowUpToLine className={MENU_ICON} />
                                            {t('whiteboardHub.toFront')}
                                        </DropdownMenuItem>
                                        <DropdownMenuItem onSelect={() => restack(false)}>
                                            <ArrowDownToLine className={MENU_ICON} />
                                            {t('whiteboardHub.toBack')}
                                        </DropdownMenuItem>
                                    </>
                                )}
                                <DropdownMenuSeparator />
                                <DropdownMenuItem className="text-[var(--danger-fg)]" onSelect={remove}>
                                    <Trash2 className="h-4 w-4 shrink-0" />
                                    {t('common.delete')}
                                </DropdownMenuItem>
                            </>
                        ) : (
                            <>
                                <DropdownMenuItem onSelect={() => addSticky(menu.at)}>
                                    <StickyNote className={MENU_ICON} />
                                    {t('whiteboardHub.addSticky')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => setPicking(menu.at)}>
                                    <ListPlus className={MENU_ICON} />
                                    {t('whiteboardHub.addIssues')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => void pasteFromMenu(menu.at)}>
                                    <ClipboardPaste className={MENU_ICON} />
                                    {t('whiteboardHub.paste')}
                                </DropdownMenuItem>
                                <DropdownMenuSeparator />
                                <DropdownMenuItem onSelect={fit}>
                                    <Maximize className={MENU_ICON} />
                                    {t('whiteboardHub.fit')}
                                </DropdownMenuItem>
                            </>
                        )}
                    </DropdownMenuContent>
                </DropdownMenu>
            )}

            {choosing && (
                <ConvertNotesDialog
                    projects={issueProjects}
                    initialId={projectId}
                    onConvert={(target) => void convertIn(target)}
                    onClose={() => setChoosing(false)}
                />
            )}
            {picking && (
                <IssuePickerDialog
                    projectId={projectId}
                    onClose={closePicker}
                    onPick={(list) => {
                        placeIssues(list, picking);
                        closePicker();
                    }}
                />
            )}
        </div>
    );
}
