import {
    Download,
    Ellipsis,
    Expand,
    FileUp,
    EyeOff,
    Image as ImageIcon,
    Keyboard,
    LayoutTemplate,
    Link,
    Maximize,
    Minus,
    MousePointer2,
    PanelBottomClose,
    PanelBottomOpen,
    Plus,
    Presentation,
    Search,
    Shrink,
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
import { echoIsConfigured } from '@laravel/echo-react';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { type Arrangement, arrange, countUnits, type Guide, snap } from '@/lib/whiteboard/arrange';
import {
    anchor,
    type Box,
    boxOf,
    connectorLine,
    copyElements,
    DEFAULT_SIZE,
    extentOf,
    fitView,
    inPaintOrder,
    MAX_ZOOM,
    moved,
    newGroup,
    newId,
    overlaps,
    type Point,
    resized,
    textLimit,
    toBoard,
    unionBox,
    type View,
    type WhiteboardColor,
    type WhiteboardElement,
    withEnd,
    withGroups,
    withoutElements,
    withSectionContents,
    zoomAt,
} from '@/lib/whiteboard/elements';
import { pngOf, sectionsOf } from '@/lib/whiteboard/export';
import { IMAGE_TYPES } from '@/lib/whiteboard/images';
import { parseTable } from '@/lib/whiteboard/import';
import { linkElement, webAddress } from '@/lib/whiteboard/links';
import {
    type Cell,
    emptyCells,
    MAX_COLUMNS,
    MAX_ROWS,
    tableFields,
    tableOf,
    textOf,
    withCell,
    withColumn,
    withColumnWidth,
    withoutColumn,
    withoutRow,
    withRow,
} from '@/lib/whiteboard/table';
import { templateElements, templateName } from '@/lib/whiteboard/templates';
import type { WhiteboardState } from '@/lib/whiteboard/useWhiteboard';
import type { Project } from '@/types/org';
import type { WhiteboardIssue } from '@/types/whiteboard';
import { TemplateDialog } from './TemplatePicker';
import { ConvertNotesDialog } from './ConvertNotesDialog';
import { findIssues, IssuePickerDialog } from './IssuePickerDialog';
import { MAX_ELEMENTS, useBoardImport } from './useBoardImport';
import {
    type AskRoom,
    CommentPins,
    CommentsPanel,
    CommentThread,
    type OpenThread,
    threadAt,
} from './WhiteboardComments';
import { ConnectorLabels, WhiteboardConnectors } from './WhiteboardConnectors';
import { ExportDialog, ImportDialog, LinkDialog, ShortcutsDialog } from './WhiteboardDialogs';
import { Stroke, WhiteboardElementView } from './WhiteboardElementView';
import { WhiteboardSaveState, WhiteboardUndo } from './WhiteboardHistory';
import { WhiteboardLive } from './WhiteboardLive';
import { MENU_ICON, type OpenMenu, WhiteboardMenu } from './WhiteboardMenu';
import {
    Divider,
    FLOATING_BAR,
    FloatingButton,
    floatingButton,
    isShape,
    type PenStyle,
    type Tool,
    toolForKey,
    WhiteboardPalette,
} from './WhiteboardPalette';
import { type PanelName, WhiteboardPanel, WhiteboardRail } from './WhiteboardPanel';
import { WhiteboardPresenter } from './WhiteboardPresenter';
import { WhiteboardSearch } from './WhiteboardSearch';
import { type SelectionActions, type TableChange, WhiteboardSelectionBar } from './WhiteboardSelectionBar';
import { TimerChip, TimerPanel } from './WhiteboardTimer';
import { VersionsPanel } from './WhiteboardVersions';
import { VoteBadges, VotingPanel } from './WhiteboardVoting';

type Corner = 'nw' | 'ne' | 'sw' | 'se';
type Gesture =
    | { kind: 'pan'; start: Point; view: View }
    | { kind: 'pinch'; distance: number; middle: Point; view: View }
    | {
          kind: 'move';
          start: Point;
          origins: Map<string, WhiteboardElement>;
          others: Box[];
          clicked: string;
          moved: boolean;
          copy: boolean;
      }
    | { kind: 'resize'; origin: WhiteboardElement; corner: Corner; start: Point }
    | { kind: 'marquee'; start: Point; keep: Set<string> }
    | { kind: 'create'; id: string; start: Point; sized: boolean }
    /** `grow` starts the next step where the connector is dropped, instead of leaving its end free. */
    | { kind: 'connect'; from: string | Point; grow: boolean }
    | { kind: 'column'; origin: WhiteboardElement; column: number; start: Point }
    | { kind: 'end'; id: string; side: 'start' | 'end' }
    | { kind: 'erase'; last: Point }
    | { kind: 'pen'; points: Point[] };

const CLIPBOARD_TYPE = 'application/x-compasify-whiteboard';
const MIN_SIZE = 40;
const SNAP_WITHIN = 6;
const LAYOUTS = ['brainstorm', 'retro', 'flow', 'mind-map', 'kanban'];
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

const LETTERED = ['sticky', 'text', 'shape', 'section', 'note', 'table'];
const isText = (el: WhiteboardElement) => LETTERED.includes(el.type) || el.type === 'connector';
const cellOf = (target: EventTarget | null): Cell | null => {
    const at = (target as HTMLElement | null)
        ?.closest<HTMLElement>('[data-cell]')
        ?.dataset.cell?.split(',')
        .map(Number);
    return at ? { row: at[0], column: at[1] } : null;
};
/** What follows the selection stays clear of the header. */
const BELOW_HEADER = 64;
const round = (point: Point): Point => ({ x: Math.round(point.x), y: Math.round(point.y) });

export function WhiteboardCanvas({
    boardKey,
    projectId,
    board,
    editable,
    issueProjects,
    onOpenIssue,
    title,
    address,
    header,
    wideHeader = false,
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
    /** Names exported files. */
    title: string;
    /** The path of a link that opens this board. */
    address: string;
    /** Floats along the top of the board, which leaves no room for a page header above it. */
    header: React.ReactNode;
    /** Whether the header reaches the right edge, so that what floats there moves below it. */
    wideHeader?: boolean;
}) {
    const { t, locale } = useTranslation();
    const { elements, issues, room, preview, commit, change, undo, redo, toIssue, addIssue } = board;
    const canvas = useRef<HTMLDivElement>(null);
    const [view, setView] = useState<View>({ x: 0, y: 0, zoom: 1 });
    const viewRef = useRef(view);
    const [chosenTool, setTool] = useState<Tool>('select');
    const [pens, setPens] = useState<Record<'pen' | 'marker', PenStyle>>({
        pen: { color: 'gray', stroke: 2 },
        marker: { color: 'yellow', stroke: 4 },
    });
    const [expanded, setExpanded] = useState(false);
    const [presenting, setPresenting] = useState<number | null>(null);
    const [laser, setLaser] = useState(false);
    const [searching, setSearching] = useState(false);
    const [dialog, setDialog] = useState<'export' | 'import' | 'shortcuts' | 'templates' | null>(null);
    const [panel, setPanel] = useState<PanelName | null>(null);
    const [thread, setThread] = useState<OpenThread | null>(null);
    const [stamp, setStamp] = useState('👍');
    const [bare, setBare] = useState(false);
    const [showCursors, setShowCursors] = useState(true);
    /** The link being written, or the element whose link is being changed. */
    const [linking, setLinking] = useState<Point | WhiteboardElement | null>(null);
    const [cell, setCell] = useState<Cell | null>(null);
    const [guides, setGuides] = useState<Guide[]>([]);
    const canEdit = editable && presenting === null;
    const canComment = room.can_comment && presenting === null;
    const tool: Tool = canEdit || (canComment && chosenTool === 'comment') ? chosenTool : 'hand';
    const [spaceHeld, setSpaceHeld] = useState(false);
    const [selection, setSelection] = useState<Set<string>>(NO_SELECTION);
    const [editing, setEditing] = useState<string | null>(null);
    const [marquee, setMarquee] = useState<Box | null>(null);
    const [link, setLink] = useState<{ from: Box; to: Box; free: boolean } | null>(null);
    const [stroke, setStroke] = useState<Point[] | null>(null);
    const [active, setActive] = useState(false);
    const [menu, setMenu] = useState<OpenMenu | null>(null);
    const [picking, setPicking] = useState<Point | null>(null);
    const [converting, setConverting] = useState(false);
    const [choosing, setChoosing] = useState(false);
    const gesture = useRef<Gesture | null>(null);
    const hit = useRef<string | null>(null);
    const hitCell = useRef<Cell | null>(null);
    const changingCell = useRef(false);
    const sizeBefore = useRef<{ width: number; height: number } | null>(null);
    const pointer = useRef<Point | null>(null);
    const touches = useRef(new Map<number, Point>());
    const beforePresenting = useRef<{ view: View; expanded: boolean } | null>(null);
    const imageInput = useRef<HTMLInputElement>(null);
    const importBoard = useBoardImport();

    const byId = useMemo(() => new Map(elements.map((el) => [el.id, el])), [elements]);
    const people = useMemo(() => new Map(room.people.map((person) => [person.id, person.name])), [room.people]);
    const painted = useMemo(() => inPaintOrder(elements), [elements]);
    const selected = elements.filter((el) => selection.has(el.id));
    const single = selected.length === 1 ? selected[0] : null;
    const free = single && !single.locked ? single : null;
    const units = countUnits(elements, selection);
    const connectors = painted.flatMap((el) => {
        const line = el.type === 'connector' && connectorLine(el, byId);
        return line ? [{ el, line }] : [];
    });
    const slides = useMemo(() => sectionsOf(elements), [elements]);

    const moveView = useCallback(
        (next: View, remember = true) => {
            viewRef.current = next;
            setView(next);
            if (!remember) return;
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
    const show = (box: Box | null) => box && moveView(fitView(box, size().width, size().height));
    const fit = () => moveView(fitView(boxOf(elements), size().width, size().height));
    const boxOfSelection = () =>
        unionBox([
            ...selected.flatMap((el) => extentOf(el) ?? []),
            ...connectors
                .filter(({ el }) => selection.has(el.id))
                .flatMap(({ line }) => [
                    { ...line.start, w: 0, h: 0 },
                    { ...line.end, w: 0, h: 0 },
                ]),
        ]);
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

    const toggleExpanded = () => {
        sizeBefore.current = size();
        setExpanded(!expanded);
        focusCanvas();
    };
    // What was in the middle stays there when the board grows or shrinks.
    useLayoutEffect(() => {
        const before = sizeBefore.current;
        sizeBefore.current = null;
        if (!before) return;
        const { width, height } = size();
        const now = viewRef.current;
        moveView({ ...now, x: now.x + (width - before.width) / 2, y: now.y + (height - before.height) / 2 });
    }, [expanded, moveView]);

    const ask: AskRoom = async (method, path, body) => {
        const res = await board.askRoom(method, path, body);
        if (!res.ok) toast.error(res.error ?? t('errors.serverErrorTitle'));
        return res.ok;
    };
    const report = (res: { ok: boolean; error: string | null }) => {
        if (!res.ok) toast.error(res.error ?? t('errors.serverErrorTitle'));
        return res.ok;
    };
    /** Brings a place to the middle without zooming out. */
    const showAt = (box: Box) => {
        const { width, height } = size();
        const zoom = Math.max(0.75, viewRef.current.zoom);
        moveView({ zoom, x: width / 2 - (box.x + box.w / 2) * zoom, y: height / 2 - (box.y + box.h / 2) * zoom });
    };
    const startComment = (at: Point) => {
        const el = [...painted]
            .reverse()
            .find((item) => !item.hidden && item.type !== 'connector' && overlaps(item, { ...at, w: 0, h: 0 }));
        setThread({
            x: Math.round(at.x - (el?.x ?? 0)),
            y: Math.round(at.y - (el?.y ?? 0)),
            element_id: el?.id ?? null,
        });
        setSelection(NO_SELECTION);
        setTool('select');
    };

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

    const present = () => {
        beforePresenting.current = { view: viewRef.current, expanded };
        const first = slides.findIndex((section) => selection.has(section.id));
        setSelection(NO_SELECTION);
        setSearching(false);
        setPanel(null);
        setThread(null);
        setExpanded(true);
        setPresenting(Math.max(0, first));
        // Without permission for the whole screen, the window is filled all the same.
        void document.documentElement.requestFullscreen?.().catch(() => undefined);
        focusCanvas();
    };
    const stopPresenting = useCallback(() => {
        setPresenting(null);
        setLaser(false);
        const before = beforePresenting.current;
        if (before) {
            setExpanded(before.expanded);
            moveView(before.view);
        }
        if (document.fullscreenElement) void document.exitFullscreen().catch(() => undefined);
    }, [moveView]);
    const slide = presenting === null ? null : (slides[presenting] ?? null);
    const slideBox = presenting === null ? null : slide ? extentOf(slide) : boxOf(elements);
    const slideKey = slideBox && `${presenting} ${slideBox.x} ${slideBox.y} ${slideBox.w} ${slideBox.h}`;

    // Keeps the current section filling the screen, also while the window is still growing.
    useEffect(() => {
        const node = canvas.current;
        if (!slideKey || !node) return;
        const [, x, y, w, h] = slideKey.split(' ').map(Number);
        const observer = new ResizeObserver(() =>
            moveView(fitView({ x, y, w, h }, node.clientWidth, node.clientHeight, 64, MAX_ZOOM), false),
        );
        observer.observe(node);
        return () => observer.disconnect();
    }, [slideKey, moveView]);

    useEffect(() => {
        if (presenting === null) return;
        const onChange = () => !document.fullscreenElement && stopPresenting();
        document.addEventListener('fullscreenchange', onChange);
        return () => document.removeEventListener('fullscreenchange', onChange);
    }, [presenting, stopPresenting]);

    const topZ = (list: WhiteboardElement[]) => Math.max(0, ...list.map((el) => el.z ?? 0));

    const insert = (added: WhiteboardElement[]) => {
        change((all) => {
            const z = topZ(all) + 1;
            return [...all, ...inPaintOrder(added).map((el, i) => ({ ...el, z: z + i }))];
        });
        setSelection(new Set(added.map((el) => el.id)));
    };

    const makeAt = (
        kind: Exclude<Tool, 'select' | 'hand' | 'connector' | 'pen' | 'marker' | 'eraser' | 'comment'>,
        at: Point,
    ): WhiteboardElement => {
        const type = isShape(kind) ? 'shape' : kind;
        return {
            id: newId(type),
            type,
            ...DEFAULT_SIZE[type],
            ...round(at),
            text: '',
            ...(type === 'sticky' && { color: 'yellow' as const }),
            ...(isShape(kind) && { shape: kind, color: 'blue' as const }),
            ...(type === 'section' && { color: 'gray' as const }),
            ...(type === 'table' && { text: undefined, head: true, ...tableFields(emptyCells(3, 3)) }),
            ...(type === 'stamp' && { text: stamp }),
        };
    };
    const centered = (el: WhiteboardElement): WhiteboardElement => ({
        ...el,
        ...round({ x: el.x - el.w / 2, y: el.y - el.h / 2 }),
    });

    /** Puts a template on the board, beside whatever is there already. */
    const startFrom = (template: string) => {
        const made = templateElements(template, locale);
        if (elements.length + made.length > MAX_ELEMENTS) {
            toast.error(t('whiteboardHub.import.tooMany', { count: MAX_ELEMENTS }));
            return;
        }
        const from = boxOf(made);
        const taken = boxOf(elements);
        const placed =
            from && taken
                ? made.map((el) =>
                      moved(el, Math.round(taken.x + taken.w + 160 - from.x), Math.round(taken.y - from.y)),
                  )
                : made;
        change((all) => {
            const z = topZ(all) + 1;
            return [...all, ...placed.map((el) => ({ ...el, z: z + (el.z ?? 0) }))];
        });
        setSelection(NO_SELECTION);
        show(boxOf(placed));
        focusCanvas();
    };

    const saveLink = (href: string, name: string) => {
        if (!linking) return;
        if ('id' in linking) {
            change((all) => all.map((el) => (el.id === linking.id ? { ...el, href, text: name } : el)));
        } else insert([linkElement(href, name, linking)]);
    };
    const openLink = (el: WhiteboardElement) => {
        const address = webAddress(el.href);
        if (address) window.open(address, '_blank', 'noopener,noreferrer');
    };

    const editTable = (how: TableChange, at?: Cell | null) => {
        if (single?.type !== 'table' || single.locked) return;
        const { rows, columns } = tableOf(single);
        const row = at?.row ?? rows.length - 1;
        const column = at?.column ?? columns.length - 1;
        const edits: Record<TableChange, (el: WhiteboardElement) => WhiteboardElement> = {
            addRow: (el) => withRow(el, rows.length),
            addColumn: (el) => withColumn(el, columns.length),
            head: (el) => ({ ...el, head: el.head ? undefined : true }),
            rowAbove: (el) => withRow(el, row),
            rowBelow: (el) => withRow(el, row + 1),
            columnBefore: (el) => withColumn(el, column),
            columnAfter: (el) => withColumn(el, column + 1),
            removeRow: (el) => withoutRow(el, row),
            removeColumn: (el) => withoutColumn(el, column),
        };
        change((all) => all.map((el) => (el.id === single.id ? edits[how](el) : el)));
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
        const ids = new Set(selected.filter((el) => !el.locked).map((el) => el.id));
        if (ids.size === 0) return;
        change((all) => withoutElements(all, ids));
        setSelection(NO_SELECTION);
        setEditing(null);
        focusCanvas();
    };

    /** The selection with the contents of its sections and the connectors between them. */
    const selectedGroup = () => {
        const ids = withSectionContents(elements, selection);
        const comes = (id: string | undefined, end: Point | undefined) => Boolean(end) || ids.has(id ?? '');
        return elements.filter(
            (el) => ids.has(el.id) || (el.type === 'connector' && comes(el.from, el.start) && comes(el.to, el.end)),
        );
    };
    const duplicate = () => {
        const copies = copyElements(selectedGroup(), { x: 24, y: 24 }).map((el) => ({ ...el, locked: undefined }));
        if (copies.length > 0) insert(copies);
    };
    const restyle = (edit: (el: WhiteboardElement) => WhiteboardElement) =>
        change((all) => all.map((el) => (selection.has(el.id) && !el.locked ? edit(el) : el)));
    const paint = (color: WhiteboardColor) =>
        restyle((el) => (['issue', 'image', 'stamp', 'link'].includes(el.type) ? el : { ...el, color }));
    const restack = (toFront: boolean) =>
        change((all) => {
            const z = toFront ? topZ(all) + 1 : Math.min(0, ...all.map((el) => el.z ?? 0)) - 1;
            return all.map((el) => (selection.has(el.id) && !el.locked ? { ...el, z } : el));
        });
    const lock = (locked: boolean) => {
        change((all) => all.map((el) => (selection.has(el.id) ? { ...el, locked: locked || undefined } : el)));
        focusCanvas();
    };

    const takeFiles = async (files: File[], at: Point) => {
        const wait = toast.loading(t('whiteboardHub.import.running'));
        try {
            const { pictures, board: imported } = await importBoard(files, at);
            const box = boxOf(imported);
            const placed = [
                ...(box
                    ? imported.map((el) => moved(el, at.x - box.x - box.w / 2, at.y - box.y - box.h / 2))
                    : imported),
                ...pictures,
            ];
            if (placed.length === 0) return;
            if (elements.length + placed.length > MAX_ELEMENTS) {
                toast.error(t('whiteboardHub.import.tooMany', { count: MAX_ELEMENTS }));
                return;
            }
            insert(placed);
            if (imported.length > 0) {
                show(boxOf(placed));
                toast.success(t('whiteboardHub.import.done', { count: imported.length }));
            }
        } finally {
            toast.dismiss(wait);
            focusCanvas();
        }
    };

    const copyImage = async () => {
        const group = selectedGroup();
        const source = { title, issues, elements: group.length > 0 ? group : elements };
        try {
            // Handed over as a promise: Safari only allows the clipboard right after the click.
            await navigator.clipboard.write([new ClipboardItem({ 'image/png': pngOf(source, 2, true) })]);
            toast.success(t('whiteboardHub.imageCopied'));
        } catch {
            toast.error(t('whiteboardHub.export.failed'));
        }
    };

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
        if (el.type === 'link') return openLink(el);
        const issue = issues.get(el.linked_issue_id ?? 0);
        if (issue && onOpenIssue) onOpenIssue(issue);
        else if (issue) openIssuePreview({ id: issue.id, fullUrl: `/browse/${issue.key}` });
    };

    const stopEditing = useCallback(() => {
        // Leaving a cell for the next one is not the end of the edit.
        if (changingCell.current) return;
        setCell(null);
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
    const onCell = useCallback(
        (id: string, at: Cell, text: string, height: number) =>
            preview((all) => all.map((el) => (el.id === id ? withCell(el, at, text, height) : el))),
        [preview],
    );
    const onCellMove = useCallback(
        (id: string, at: Cell, step: 1 | -1) => {
            const table = board.elementOf(id);
            if (!table) return;
            const { rows, columns } = tableOf(table);
            const next = at.row * columns.length + at.column + step;
            if (next < 0) return;
            const row = Math.floor(next / columns.length);
            if (row >= rows.length) {
                if (rows.length >= MAX_ROWS) return;
                preview((all) => all.map((el) => (el.id === id ? withRow(el, rows.length) : el)));
            }
            changingCell.current = true;
            setCell({ row, column: next % columns.length });
            window.setTimeout(() => {
                changingCell.current = false;
            });
        },
        [board.elementOf, preview],
    );
    const edit = (el: WhiteboardElement, at?: Cell | null) => {
        if (!canEdit || el.locked) return;
        if (el.type === 'issue' || el.type === 'link') openIssue(el);
        else if (isText(el)) {
            if (el.type === 'table') setCell(at ?? { row: 0, column: 0 });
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

    const attachable = (el: WhiteboardElement | undefined) =>
        el && !['connector', 'section', 'stamp'].includes(el.type) ? el : undefined;

    const eraseAt = (event: { clientX: number; clientY: number }) => {
        const el = elementAt(event);
        if (el && !el.locked && el.type !== 'section') preview((all) => withoutElements(all, new Set([el.id])));
    };

    const pinchOf = () => {
        const [a, b] = [...touches.current.values()];
        return { distance: Math.hypot(a.x - b.x, a.y - b.y), middle: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } };
    };

    /** Lets go of whatever the first finger began when a second one turns it into zooming. */
    const startPinch = () => {
        const now = gesture.current;
        if (now?.kind === 'create') preview((all) => withoutElements(all, new Set([now.id])));
        commit();
        setStroke(null);
        setMarquee(null);
        setLink(null);
        setGuides([]);
        gesture.current = { kind: 'pinch', ...pinchOf(), view: viewRef.current };
    };

    const onPointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
        if (event.pointerType === 'touch') {
            touches.current.set(event.pointerId, onScreen(event));
            if (touches.current.size === 2) return startPinch();
        }
        if (event.button === 2 || gesture.current) return;
        focusCanvas();
        const start = onScreen(event);
        const at = toBoard(start, viewRef.current);
        const target = event.target as HTMLElement;
        const el = byId.get(target.closest<HTMLElement>('[data-element]')?.dataset.element ?? '');
        hit.current = el?.id ?? null;
        hitCell.current = cellOf(target);
        setThread(null);
        if (tool === 'comment' && event.button === 0) {
            event.preventDefault();
            startComment(at);
            return;
        }
        event.currentTarget.setPointerCapture(event.pointerId);
        // Prevents text selection; the focus was already moved above.
        event.preventDefault();
        setActive(true);

        const emptyTouch = event.pointerType === 'touch' && tool === 'select' && (!el || el.locked);
        if (tool === 'hand' || spaceHeld || event.button === 1 || emptyTouch) {
            if (emptyTouch) setSelection(el ? new Set([el.id]) : NO_SELECTION);
            gesture.current = { kind: 'pan', start, view: viewRef.current };
            return;
        }
        if (tool === 'pen' || tool === 'marker') {
            gesture.current = { kind: 'pen', points: [at] };
            setStroke([at]);
            return;
        }
        if (tool === 'eraser') {
            gesture.current = { kind: 'erase', last: { x: event.clientX, y: event.clientY } };
            eraseAt(event);
            return;
        }
        if (tool === 'stamp') {
            const on = attachable(el)?.id;
            const mark = { ...centered(makeAt('stamp', at)), ...(on && { on }) };
            change((all) => [...all, { ...mark, z: topZ(all) + 1 }]);
            setActive(false);
            return;
        }
        const column = target.dataset.column;
        if (column && free) {
            gesture.current = { kind: 'column', origin: free, column: Number(column), start: at };
            return;
        }
        const end = target.dataset.end as 'start' | 'end' | undefined;
        if (end && free) {
            gesture.current = { kind: 'end', id: free.id, side: end };
            return;
        }
        if (target.dataset.link || tool === 'connector') {
            const from = target.dataset.link ?? attachable(el)?.id ?? round(at);
            gesture.current = { kind: 'connect', from, grow: Boolean(target.dataset.link) };
            return;
        }
        if (tool !== 'select' && tool !== 'comment') {
            const made = makeAt(tool, at);
            preview((all) => [...all, { ...made, z: topZ(all) + 1 }]);
            setSelection(new Set([made.id]));
            gesture.current = { kind: 'create', id: made.id, start: at, sized: false };
            return;
        }
        const corner = target.dataset.corner as Corner | undefined;
        if (corner && free) {
            gesture.current = { kind: 'resize', corner, start: at, origin: free };
            return;
        }
        if (!el || el.locked) {
            const keep = event.shiftKey ? selection : NO_SELECTION;
            setSelection(el && !event.shiftKey ? new Set([el.id]) : keep);
            gesture.current = { kind: 'marquee', start: at, keep };
            return;
        }
        const clicked = withGroups(elements, new Set([el.id]));
        let ids = selection;
        if (event.shiftKey) {
            ids = new Set(selection);
            for (const id of clicked) {
                if (selection.has(el.id)) ids.delete(id);
                else ids.add(id);
            }
        } else if (!selection.has(el.id)) ids = clicked;
        setSelection(ids);
        const moving = withSectionContents(elements, ids);
        const { width, height } = size();
        const corners = [toBoard({ x: 0, y: 0 }, viewRef.current), toBoard({ x: width, y: height }, viewRef.current)];
        const visible = { ...corners[0], w: corners[1].x - corners[0].x, h: corners[1].y - corners[0].y };
        gesture.current = {
            kind: 'move',
            start: at,
            clicked: event.shiftKey ? '' : el.id,
            moved: false,
            copy: event.altKey,
            origins: new Map(elements.filter((e) => moving.has(e.id) && !e.locked).map((e) => [e.id, e])),
            others: elements.filter((e) => e.type !== 'connector' && !moving.has(e.id) && overlaps(visible, e)),
        };
    };

    const onPointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
        const screen = onScreen(event);
        const at = toBoard(screen, viewRef.current);
        pointer.current = at;
        if (touches.current.has(event.pointerId)) touches.current.set(event.pointerId, screen);
        const now = gesture.current;
        if (!now) return;
        if (now.kind === 'pinch') {
            if (touches.current.size < 2) return;
            const { distance, middle } = pinchOf();
            const moving = {
                ...now.view,
                x: now.view.x + middle.x - now.middle.x,
                y: now.view.y + middle.y - now.middle.y,
            };
            moveView(zoomAt(moving, middle, now.view.zoom * (distance / Math.max(now.distance, 1))));
        } else if (now.kind === 'pan') {
            moveView(
                { ...now.view, x: now.view.x + screen.x - now.start.x, y: now.view.y + screen.y - now.start.y },
                presenting === null,
            );
        } else if (now.kind === 'move') {
            let dx = at.x - now.start.x;
            let dy = at.y - now.start.y;
            if (!now.moved && Math.hypot(dx, dy) * viewRef.current.zoom < 4) return;
            if (!now.moved && now.copy) {
                const copies = copyElements([...now.origins.values()], { x: 0, y: 0 });
                now.origins = new Map(copies.map((el) => [el.id, el]));
                preview((all) => [...all, ...copies.map((el, i) => ({ ...el, z: topZ(all) + 1 + i }))]);
                setSelection(new Set(copies.map((el) => el.id)));
            }
            now.moved = true;
            const box = boxOf([...now.origins.values()]);
            if (box && !event.ctrlKey && !event.metaKey) {
                const near = snap(
                    { ...box, x: box.x + dx, y: box.y + dy },
                    now.others,
                    SNAP_WITHIN / viewRef.current.zoom,
                );
                dx += near.dx;
                dy += near.dy;
                setGuides(near.guides);
            } else setGuides([]);
            preview((all) =>
                all.map((el) => {
                    const origin = now.origins.get(el.id);
                    return origin ? { ...moved(origin, dx, dy), z: el.z } : el;
                }),
            );
        } else if (now.kind === 'resize') {
            const dx = at.x - now.start.x;
            const dy = at.y - now.start.y;
            const { origin, corner } = now;
            const least = origin.type === 'draw' ? 4 : ['image', 'stamp'].includes(origin.type) ? 20 : MIN_SIZE;
            let w = Math.max(least, Math.round(origin.w + (corner.endsWith('e') ? dx : -dx)));
            let h = Math.max(least, Math.round(origin.h + (corner.startsWith('s') ? dy : -dy)));
            // Pictures keep their proportions; Shift does the opposite of what is usual for the element.
            if ((origin.type === 'image') !== event.shiftKey) {
                const factor = Math.max(w / origin.w, h / origin.h);
                w = Math.round(origin.w * factor);
                h = Math.round(origin.h * factor);
            }
            const x = corner.endsWith('e') ? origin.x : origin.x + origin.w - w;
            const y = corner.startsWith('s') ? origin.y : origin.y + origin.h - h;
            preview((all) => all.map((el) => (el.id === origin.id ? resized(origin, { x, y, w, h }) : el)));
        } else if (now.kind === 'column') {
            const width = tableOf(now.origin).columns[now.column] + at.x - now.start.x;
            preview((all) =>
                all.map((el) => (el.id === now.origin.id ? withColumnWidth(now.origin, now.column, width) : el)),
            );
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
            preview((all) => all.map((el) => (el.id === now.id ? resized(el, { ...box, w, h }) : el)));
        } else if (now.kind === 'marquee') {
            const box = {
                x: Math.min(at.x, now.start.x),
                y: Math.min(at.y, now.start.y),
                w: Math.abs(at.x - now.start.x),
                h: Math.abs(at.y - now.start.y),
            };
            if (Math.max(box.w, box.h) * viewRef.current.zoom < 4) return;
            setMarquee(box);
            const inside = elements.filter((el) => {
                const extent = !el.locked && extentOf(el);
                return extent && overlaps(box, extent);
            });
            setSelection(withGroups(elements, new Set([...now.keep, ...inside.map((el) => el.id)])));
        } else if (now.kind === 'connect') {
            const from = typeof now.from === 'string' ? byId.get(now.from) : { ...now.from, w: 0, h: 0 };
            const over = attachable(elementAt(event));
            if (from) {
                const to = over && over.id !== now.from ? over : { ...at, w: 0, h: 0 };
                setLink({ from, to, free: typeof now.from !== 'string' });
            }
        } else if (now.kind === 'end') {
            const over = attachable(elementAt(event));
            preview((all) =>
                all.map((el) => {
                    if (el.id !== now.id) return el;
                    const other = now.side === 'start' ? el.to : el.from;
                    return withEnd(el, now.side, over && over.id !== other ? over.id : at);
                }),
            );
        } else if (now.kind === 'erase') {
            const [dx, dy] = [event.clientX - now.last.x, event.clientY - now.last.y];
            const steps = Math.max(1, Math.ceil(Math.hypot(dx, dy) / 8));
            for (let i = 1; i <= steps; i++) {
                eraseAt({ clientX: now.last.x + (dx * i) / steps, clientY: now.last.y + (dy * i) / steps });
            }
            now.last = { x: event.clientX, y: event.clientY };
        } else {
            const last = now.points[now.points.length - 1];
            if (Math.hypot(at.x - last.x, at.y - last.y) * viewRef.current.zoom < 2) return;
            now.points = [...now.points, at];
            setStroke(now.points);
        }
    };

    const finishConnector = (from: string | Point, grow: boolean, event: React.PointerEvent) => {
        const over = attachable(elementAt(event));
        const at = toBoard(onScreen(event), viewRef.current);
        if (typeof from === 'string') {
            if (over && over.id !== from) return connect(from, over.id);
            const origin = byId.get(from);
            if (over || !origin || !link) return;
            if (grow) {
                // Dropped on empty space: carry on with the next step right there.
                const kind = origin.type === 'shape' ? (origin.shape ?? 'rect') : 'sticky';
                const node = centered({ ...makeAt(kind, at), ...(origin.color && { color: origin.color }) });
                change((all) => [
                    ...all,
                    { ...node, z: topZ(all) + 1 },
                    { id: newId('connector'), type: 'connector', x: 0, y: 0, w: 0, h: 0, from, to: node.id },
                ]);
                setSelection(new Set([node.id]));
                setEditing(node.id);
                return;
            }
        } else if (Math.hypot(at.x - from.x, at.y - from.y) * viewRef.current.zoom < 8) return;
        insert([
            {
                id: newId('connector'),
                type: 'connector',
                x: 0,
                y: 0,
                w: 0,
                h: 0,
                ...(typeof from === 'string' ? { from } : { start: from }),
                ...(over ? { to: over.id } : { end: round(at) }),
            },
        ]);
    };

    const onPointerUp = (event: React.PointerEvent<HTMLDivElement>) => {
        touches.current.delete(event.pointerId);
        const now = gesture.current;
        if (now?.kind === 'pinch' && touches.current.size > 0) return;
        gesture.current = null;
        setActive(false);
        if (!now) return;
        if (now.kind === 'move') {
            setGuides([]);
            if (now.moved) commit();
            else if (now.clicked) setSelection(withGroups(elements, new Set([now.clicked])));
        } else if (now.kind === 'resize' || now.kind === 'column' || now.kind === 'end' || now.kind === 'erase') {
            commit();
        } else if (now.kind === 'create') {
            if (!now.sized) {
                preview((all) => all.map((el) => (el.id === now.id && el.type !== 'text' ? centered(el) : el)));
            }
            commit();
            setTool('select');
            setCell({ row: 0, column: 0 });
            setEditing(now.id);
        } else if (now.kind === 'marquee') {
            setMarquee(null);
        } else if (now.kind === 'connect') {
            finishConnector(now.from, now.grow, event);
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
                    ...penStyle,
                    points: now.points.map((p) => [Math.round(p.x - x), Math.round(p.y - y)]),
                };
                change((all) => [...all, { ...mark, z: topZ(all) + 1 }]);
            }
        } else if (now.kind === 'pan' && !canEdit && hit.current) {
            const distance = Math.hypot(onScreen(event).x - now.start.x, onScreen(event).y - now.start.y);
            const el = byId.get(hit.current);
            if (el && distance < 4) openIssue(el);
        }
    };

    const onDoubleClick = (event: React.MouseEvent) => {
        if (!canEdit || tool !== 'select') return;
        const el = byId.get(hit.current ?? '');
        if (el) edit(el, hitCell.current);
        else addSticky(toBoard(onScreen(event), viewRef.current));
    };

    const onContextMenu = (event: React.MouseEvent) => {
        event.preventDefault();
        if (!canEdit) return;
        const el = byId.get(
            (event.target as HTMLElement).closest<HTMLElement>('[data-element]')?.dataset.element ?? '',
        );
        if (el && !selection.has(el.id)) setSelection(withGroups(elements, new Set([el.id])));
        if (!el) setSelection(NO_SELECTION);
        setMenu({
            x: event.clientX,
            y: event.clientY,
            at: toBoard(onScreen(event), viewRef.current),
            onElement: Boolean(el),
            cell: cellOf(event.target) ?? undefined,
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
        if (presenting !== null) {
            if (event.key === 'Escape') return run(stopPresenting);
            if (key === 'k') return run(() => setLaser(!laser));
            const step =
                [' ', 'ArrowRight', 'ArrowDown', 'PageDown', 'Enter'].includes(event.key) && !event.shiftKey
                    ? 1
                    : [' ', 'ArrowLeft', 'ArrowUp', 'PageUp'].includes(event.key)
                      ? -1
                      : 0;
            if (step) run(() => setPresenting(Math.max(0, Math.min(slides.length - 1, presenting + step))));
            return;
        }
        if (event.key === ' ') return run(() => setSpaceHeld(true));
        if (mod && key === 'f') return run(() => setSearching(true));
        if (mod && event.key === '.') return run(() => setBare(!bare));
        if (event.key === 'Escape' && (thread || tool === 'comment')) {
            return run(() => {
                setThread(null);
                setTool('select');
            });
        }
        if (event.key === 'Escape' && panel && selection.size === 0 && tool === (canEdit ? 'select' : 'hand')) {
            return run(() => setPanel(null));
        }
        if (!mod && !event.altKey) {
            if (event.key === '?') return run(() => setDialog('shortcuts'));
            if (key === 'f' && !event.shiftKey) return run(toggleExpanded);
            if (key === 'c' && !event.shiftKey && canComment) return run(() => setTool('comment'));
            if (event.code === 'Digit2' && event.shiftKey) return run(() => show(boxOfSelection()));
            if (event.key === 'Escape' && expanded && selection.size === 0 && tool !== 'connector') {
                if (tool === 'select' || tool === 'hand') return run(toggleExpanded);
            }
            if (event.key === '+' || event.key === '=') return run(() => zoomBy(viewRef.current.zoom * 1.25));
            if (event.key === '-') return run(() => zoomBy(viewRef.current.zoom / 1.25));
            if (event.key === '0') return run(() => zoomBy(1));
            if (event.code === 'Digit1' && event.shiftKey) return run(fit);
        }
        if (!canEdit) return;
        if (mod) {
            if (key === 'z') return run(event.shiftKey ? redo : undo);
            if (key === 'y') return run(redo);
            if (key === 'd') return run(duplicate);
            if (key === 'a')
                return run(() => setSelection(new Set(elements.filter((el) => !el.locked).map((el) => el.id))));
            if (key === 'g') return run(event.shiftKey ? actions.ungroup : actions.group);
            if (key === 'l' && event.shiftKey) return run(() => lock(selected.some((el) => !el.locked)));
            if (key === 'b')
                return run(() => {
                    const bold = selected.every((el) => el.bold) ? undefined : true;
                    restyle((el) => (isText(el) && el.type !== 'connector' ? { ...el, bold } : el));
                });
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
        if (event.key === ']' && selection.size > 0) return run(() => restack(true));
        if (event.key === '[' && selection.size > 0) return run(() => restack(false));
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
                    all.map((el) => (ids.has(el.id) && !el.locked ? moved(el, arrow[0] * by, arrow[1] * by) : el)),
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
        event.clipboardData.setData(
            'text/plain',
            group.flatMap((el) => textOf(el) || el.href || el.issue_key || []).join('\n'),
        );
        if (cut && canEdit) remove();
    };

    const pasteText = async (text: string, at: Point) => {
        const key = text.match(/^(?:https?:\/\/\S+\/browse\/)?([A-Z][A-Z0-9]*-\d+)$/i)?.[1]?.toUpperCase();
        if (key) {
            const issue = (await findIssues(key))?.find((found) => found.key === key);
            if (issue) return placeIssues([issue], at);
        }
        const address = webAddress(text);
        if (address) return insert([linkElement(address, '', at)]);
        // Cells copied from a spreadsheet stay a table.
        if (text.includes('\t')) {
            const cells = parseTable(text)
                .slice(0, MAX_ROWS)
                .map((row) => row.slice(0, MAX_COLUMNS).map((value) => value.slice(0, 2000)));
            if (cells.length > 0) insert([centered({ ...makeAt('table', at), ...tableFields(cells) })]);
            return;
        }
        // More than a sticky note can show goes on a sheet of paper.
        const type = text.length > 400 ? 'note' : 'sticky';
        insert([centered({ ...makeAt(type, at), text: text.slice(0, textLimit(type)) })]);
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
        if (!canEdit || event.target !== event.currentTarget) return;
        event.preventDefault();
        const at = pointer.current ?? center();
        const text = event.clipboardData.getData('text/plain');
        const files = [...event.clipboardData.files];
        if (files.length > 0 && !text.trim()) void takeFiles(files, at);
        else pasteData(event.clipboardData.getData(CLIPBOARD_TYPE), text, at);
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
            author={el.by && (el.signed || el.hidden) ? people.get(el.by) : undefined}
            selected={selection.has(el.id)}
            editing={editing === el.id}
            cell={editing === el.id ? cell : null}
            editable={canEdit}
            onText={onText}
            onCell={onCell}
            onCellMove={onCellMove}
            onDone={stopEditing}
        />
    );

    const penStyle =
        tool === 'marker' ? { ...pens.marker, marker: true } : { color: pens.pen.color, stroke: pens.pen.stroke };
    const can = {
        edit: Boolean(free && (isText(free) || free.type === 'link')),
        openIssue: Boolean(single && issues.has(single.linked_issue_id ?? 0)),
        convert: convertible.length > 0,
        converting,
    };
    const actions: SelectionActions & { restack: (toFront: boolean) => void } = {
        style: (patch) =>
            restyle((el) => {
                const next = { ...el };
                const text = LETTERED.includes(el.type);
                const line = el.type === 'connector' || el.type === 'draw';
                if ('size' in patch && text) next.size = patch.size;
                if ('bold' in patch && text) next.bold = patch.bold;
                if ('align' in patch && text && el.type !== 'section') next.align = patch.align;
                if ('stroke' in patch && line) next.stroke = patch.stroke;
                if ('dash' in patch && (el.type === 'connector' || el.type === 'shape')) next.dash = patch.dash;
                if ('signed' in patch && el.type === 'sticky') next.signed = patch.signed;
                if ('hollow' in patch && el.type === 'shape') next.hollow = patch.hollow;
                if ('route' in patch && el.type === 'connector') next.route = patch.route;
                if ('arrows' in patch && el.type === 'connector') next.arrows = patch.arrows;
                return next;
            }),
        paint: (color) => {
            paint(color);
            focusCanvas();
        },
        arrange: (how: Arrangement) => change((all) => arrange(all, selection, how)),
        group: () => {
            const group = newGroup();
            if (units > 1) restyle((el) => ({ ...el, group }));
            focusCanvas();
        },
        ungroup: () => {
            restyle((el) => (el.group ? { ...el, group: undefined } : el));
            focusCanvas();
        },
        lock,
        convert,
        openIssue: () => single && openIssue(single),
        openLink: () => single && openLink(single),
        table: (how) => editTable(how, menu?.cell),
        edit: () => {
            if (single?.type === 'link') setLinking(single);
            else if (single) edit(single, menu?.cell);
        },
        duplicate,
        remove,
        restack,
        focusCanvas,
    };

    const box = boxOfSelection();
    const toolbarAbove = Boolean(box && box.y * view.zoom + view.y > 66 + BELOW_HEADER);
    const toolbarAt = box && {
        left: (box.x + box.w / 2) * view.zoom + view.x,
        // Above the selection, or below it when there is no room.
        top: Math.max(
            BELOW_HEADER,
            toolbarAbove
                ? box.y * view.zoom + view.y - 66
                : Math.min((box.y + box.h) * view.zoom + view.y + 28, size().height - 110),
        ),
    };
    const cursor =
        tool === 'hand' || spaceHeld
            ? active
                ? 'cursor-grabbing **:cursor-grabbing'
                : 'cursor-grab **:cursor-grab'
            : tool === 'select'
              ? 'cursor-default'
              : 'cursor-crosshair **:cursor-crosshair';
    const threadPlace = thread && ('id' in thread ? room.comments.find((comment) => comment.id === thread.id) : thread);
    const threadPoint = threadPlace && threadAt(threadPlace, byId);
    const threadStyle = {
        left: Math.max(
            12,
            Math.min(
                (threadPoint ? threadPoint.x * view.zoom + view.x : 0) + 36,
                size().width - 332 - (panel ? 330 : 0),
            ),
        ),
        top: Math.max(
            BELOW_HEADER,
            Math.min((threadPoint ? threadPoint.y * view.zoom + view.y : 0) - 28, size().height - 300),
        ),
    };
    const showThread = (comment: { id: number; x: number; y: number; element_id: string | null }) => {
        const at = threadAt(comment, byId);
        if (at) showAt({ ...at, w: 0, h: 0 });
        setThread({ id: comment.id });
    };
    const showElement = (el: WhiteboardElement) => {
        const at = extentOf(el) ?? connectors.find((item) => item.el.id === el.id)?.line.middle;
        if (!at) return;
        showAt({ w: 0, h: 0, ...at });
        setSelection(new Set([el.id]));
    };
    const nameOf = (id: string) => {
        const el = byId.get(id);
        if (!el) return null;
        const issue = issues.get(el.linked_issue_id ?? 0);
        const type = el.type === 'image' ? t('whiteboardHub.image') : t('whiteboardHub.untitledItem');
        return textOf(el).trim().split('\n')[0] || (issue ? `${issue.key} ${issue.summary}` : (el.issue_key ?? type));
    };
    const copyAddress = async () => {
        try {
            await navigator.clipboard.writeText(new URL(address, window.location.origin).href);
            toast.success(t('whiteboardHub.linkCopied'));
        } catch {
            toast.error(t('common.copyFailed'));
        }
    };
    const setPrivate = async (isPrivate: boolean) => report(await board.setPrivate(isPrivate));
    const showVotes = room.voting && presenting === null && (!room.voting.ended || panel === 'voting');
    const chrome = presenting === null && !bare;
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
    const closeDialog = () => {
        setDialog(null);
        window.setTimeout(focusCanvas, 50);
    };

    return (
        <div
            className={cn('@container overflow-hidden', expanded ? 'fixed inset-0 z-50' : 'relative min-h-0 flex-1')}
            data-testid="whiteboard"
        >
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
                onDragOver={(event) => {
                    if (canEdit && event.dataTransfer.types.includes('Files')) event.preventDefault();
                }}
                onDrop={(event) => {
                    if (!canEdit || event.dataTransfer.files.length === 0) return;
                    event.preventDefault();
                    void takeFiles([...event.dataTransfer.files], toBoard(onScreen(event), viewRef.current));
                }}
            >
                <div
                    className="absolute top-0 left-0 origin-top-left"
                    style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.zoom})` }}
                >
                    {painted.filter((el) => el.type === 'section').map(renderElement)}
                    <WhiteboardConnectors connectors={connectors} selection={selection} link={link} />
                    <ConnectorLabels connectors={connectors} editing={editing} onText={onText} onDone={stopEditing} />
                    {painted.filter((el) => el.type !== 'section' && el.type !== 'connector').map(renderElement)}
                    {stroke && (
                        <svg className="pointer-events-none absolute top-0 left-0 h-px w-px overflow-visible">
                            <Stroke
                                element={{
                                    id: 'stroke',
                                    type: 'draw',
                                    x: 0,
                                    y: 0,
                                    w: 0,
                                    h: 0,
                                    ...penStyle,
                                    points: stroke.map((p) => [p.x, p.y]),
                                }}
                            />
                        </svg>
                    )}
                    {guides.map((guide) => (
                        <div
                            key={guide.axis}
                            className="pointer-events-none absolute bg-pink-500"
                            style={
                                guide.axis === 'x'
                                    ? {
                                          left: guide.at,
                                          top: guide.from,
                                          width: 1 / view.zoom,
                                          height: guide.to - guide.from,
                                      }
                                    : {
                                          left: guide.from,
                                          top: guide.at,
                                          width: guide.to - guide.from,
                                          height: 1 / view.zoom,
                                      }
                            }
                        />
                    ))}
                    {canEdit &&
                        tool === 'select' &&
                        free?.type === 'connector' &&
                        !editing &&
                        connectors
                            .filter(({ el }) => el.id === free.id)
                            .flatMap(({ line }) =>
                                (['start', 'end'] as const).map((side) => (
                                    <span
                                        key={side}
                                        data-end={side}
                                        title={t('whiteboardHub.dragEnd')}
                                        className="absolute cursor-crosshair rounded-full border-2 border-[var(--accent-primary)] bg-[var(--bg-elevated)]"
                                        style={{
                                            width: 14 / view.zoom,
                                            height: 14 / view.zoom,
                                            left: line[side].x - 7 / view.zoom,
                                            top: line[side].y - 7 / view.zoom,
                                        }}
                                    />
                                )),
                            )}
                    {canEdit &&
                        tool === 'select' &&
                        free &&
                        free.type !== 'connector' &&
                        !editing &&
                        gesture.current?.kind !== 'move' && (
                            <>
                                {(['nw', 'ne', 'sw', 'se'] as const).map((corner) => (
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
                                            left: free.x + (corner.endsWith('e') ? free.w : 0) - 5 / view.zoom,
                                            top: free.y + (corner.startsWith('s') ? free.h : 0) - 5 / view.zoom,
                                        }}
                                    />
                                ))}
                                {free.type !== 'section' &&
                                    (['top', 'right', 'bottom', 'left'] as const).map((side) => {
                                        const at = anchor(free, side);
                                        const off = 16 / view.zoom;
                                        return (
                                            <span
                                                key={side}
                                                data-link={free.id}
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
                    {canEdit &&
                        tool === 'select' &&
                        free?.type === 'table' &&
                        !editing &&
                        tableOf(free).columns.map((_, i, widths) => {
                            const at = widths.slice(0, i + 1).reduce((all, width) => all + width, 0);
                            return (
                                <span
                                    key={i}
                                    data-column={i}
                                    title={t('whiteboardHub.table.dragColumn')}
                                    className="absolute cursor-col-resize hover:bg-[var(--accent-primary)]/40"
                                    style={{
                                        left: free.x + at - 4 / view.zoom,
                                        top: free.y + 8 / view.zoom,
                                        width: 8 / view.zoom,
                                        height: Math.max(0, free.h - 16 / view.zoom),
                                    }}
                                />
                            );
                        })}
                    {showVotes && room.voting && (
                        <VoteBadges
                            voting={room.voting}
                            elements={painted}
                            canVote={room.can_comment || room.can_edit}
                            ask={ask}
                        />
                    )}
                    {marquee && (
                        <div
                            className="pointer-events-none absolute border border-[var(--accent-primary)] bg-[var(--accent-primary)]/10"
                            style={{ left: marquee.x, top: marquee.y, width: marquee.w, height: marquee.h }}
                        />
                    )}
                </div>
                {chrome && <CommentPins room={room} byId={byId} view={view} open={thread} onOpen={setThread} />}
            </div>

            {elements.length === 0 && !stroke && (
                <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-3 p-6 pb-20 text-center text-sm text-[var(--text-muted)]">
                    {t(canEdit ? 'whiteboardHub.blankHint' : 'whiteboardHub.blankReadOnly')}
                    {canEdit && (
                        <div className="pointer-events-auto flex flex-wrap justify-center gap-2">
                            {LAYOUTS.map((template) => (
                                <Button
                                    key={template}
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => startFrom(template)}
                                >
                                    {templateName(template, locale)}
                                </Button>
                            ))}
                            <Button type="button" size="sm" onClick={() => setDialog('templates')}>
                                {t('whiteboardHub.templates.all')}
                            </Button>
                        </div>
                    )}
                </div>
            )}

            {canEdit && toolbarAt && !active && !editing && !menu && (
                <WhiteboardSelectionBar
                    selected={selected}
                    units={units}
                    can={can}
                    actions={actions}
                    above={toolbarAbove}
                    style={toolbarAt}
                />
            )}

            {canEdit && !bare && (
                <WhiteboardPalette
                    tool={tool}
                    onTool={chooseTool}
                    pen={tool === 'marker' ? pens.marker : pens.pen}
                    onPen={(style) => {
                        setPens({ ...pens, [tool === 'marker' ? 'marker' : 'pen']: style });
                        focusCanvas();
                    }}
                    onAddIssues={() => setPicking(center())}
                    stamp={stamp}
                    onStamp={(emoji) => {
                        setStamp(emoji);
                        chooseTool('stamp');
                    }}
                    onAddImage={() => imageInput.current?.click()}
                    onAddLink={() => setLinking(center())}
                    onTemplates={() => setDialog('templates')}
                    onImport={() => setDialog('import')}
                />
            )}
            <input
                ref={imageInput}
                type="file"
                hidden
                multiple
                accept={IMAGE_TYPES.join(',')}
                onChange={(event) => {
                    const files = [...(event.target.files ?? [])];
                    event.target.value = '';
                    if (files.length > 0) void takeFiles(files, center());
                }}
                data-testid="whiteboard-image-input"
            />

            {chrome && (
                <div className="pointer-events-none absolute inset-x-3 top-3 z-20 flex items-start gap-2 *:pointer-events-auto">
                    {header}
                </div>
            )}
            {chrome && editable && (
                <div
                    className={cn(
                        FLOATING_BAR,
                        'absolute bottom-3 left-3 z-10 pr-2.5 @max-[1080px]:top-16 @max-[1080px]:bottom-auto',
                    )}
                    data-testid="whiteboard-history"
                >
                    <WhiteboardUndo board={board} />
                    <WhiteboardSaveState board={board} />
                </div>
            )}

            <div className="pointer-events-none absolute inset-x-3 top-16 z-10 flex flex-col items-center gap-2 *:pointer-events-auto @max-[1080px]:top-28">
                {room.is_private && presenting === null && (
                    <div
                        className={cn(FLOATING_BAR, 'max-w-lg gap-2 px-3 py-1.5 text-xs')}
                        role="status"
                        data-testid="whiteboard-private-banner"
                    >
                        <EyeOff className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                        <span>{t('whiteboardHub.private.on')}</span>
                        {editable && (
                            <Button type="button" size="sm" variant="outline" onClick={() => void setPrivate(false)}>
                                {t('whiteboardHub.private.end')}
                            </Button>
                        )}
                    </div>
                )}
                {room.timer && <TimerChip timer={room.timer} onOpen={() => setPanel('timer')} />}
                {searching && (
                    <WhiteboardSearch
                        elements={elements}
                        issues={issues}
                        onShow={showElement}
                        onClose={() => {
                            setSearching(false);
                            focusCanvas();
                        }}
                    />
                )}
            </div>
            {presenting === null && echoIsConfigured() && (
                <WhiteboardLive
                    roomId={room.id}
                    me={room.me}
                    canvas={canvas}
                    view={view}
                    viewRef={viewRef}
                    showCursors={showCursors}
                    onChanged={board.onChanged}
                    onShow={(at) => showAt({ ...at, w: 0, h: 0 })}
                    className={cn(
                        'absolute right-3 z-10 @max-[640px]:top-28',
                        wideHeader ? 'top-16 @max-[1080px]:top-28' : 'top-3 @max-[1080px]:top-16',
                    )}
                />
            )}
            {chrome && (panel || selection.size === 0 || size().width > 640) && (
                <WhiteboardRail
                    room={room}
                    editable={editable}
                    open={panel}
                    onOpen={(name) => {
                        setPanel(name);
                        if (!name) focusCanvas();
                    }}
                    onPrivate={() => void setPrivate(!room.is_private)}
                />
            )}
            {chrome && panel && (
                <WhiteboardPanel
                    name={panel}
                    onClose={() => {
                        setPanel(null);
                        focusCanvas();
                    }}
                >
                    {panel === 'comments' && (
                        <CommentsPanel
                            room={room}
                            byId={byId}
                            onOpen={showThread}
                            onAdd={() => chooseTool('comment')}
                        />
                    )}
                    {panel === 'timer' && <TimerPanel timer={room.timer} editable={editable} ask={ask} />}
                    {panel === 'voting' && (
                        <VotingPanel
                            room={room}
                            editable={editable}
                            ask={ask}
                            nameOf={nameOf}
                            onShow={(id) => {
                                const el = byId.get(id);
                                if (el) showElement(el);
                            }}
                        />
                    )}
                    {panel === 'versions' && (
                        <VersionsPanel
                            key={room.is_private ? 'private' : 'open'}
                            roomId={room.id}
                            issues={issues}
                            canRestore={editable && !room.is_private}
                            onRestore={async (id) => {
                                const ok = report(await board.restore(id));
                                if (ok) {
                                    setSelection(NO_SELECTION);
                                    setPanel(null);
                                    toast.success(t('whiteboardHub.versions.restored'));
                                }
                                return ok;
                            }}
                        />
                    )}
                </WhiteboardPanel>
            )}
            {thread && threadPlace && presenting === null && (
                <CommentThread
                    key={'id' in thread ? thread.id : 'new'}
                    room={room}
                    open={thread}
                    ask={ask}
                    style={threadStyle}
                    onClose={() => {
                        setThread(null);
                        focusCanvas();
                    }}
                />
            )}
            {bare && presenting === null && (
                <div className={cn(FLOATING_BAR, 'absolute right-3 bottom-3 z-10')}>
                    <FloatingButton
                        icon={PanelBottomOpen}
                        label={t('whiteboardHub.showTools')}
                        shortcut="Ctrl+."
                        onClick={() => {
                            setBare(false);
                            focusCanvas();
                        }}
                        data-testid="whiteboard-show-tools"
                    />
                </div>
            )}

            {presenting === null ? (
                !bare && (
                    <div
                        className={cn(
                            FLOATING_BAR,
                            'absolute right-3 bottom-3 z-10 @max-[1080px]:bottom-auto @max-[640px]:top-16',
                            wideHeader ? '@max-[1080px]:top-16' : '@max-[1080px]:top-3',
                        )}
                    >
                        <FloatingButton
                            icon={Minus}
                            label={t('whiteboardHub.zoomOut')}
                            shortcut="-"
                            className="max-sm:hidden"
                            onClick={() => zoomBy(view.zoom / 1.25)}
                        />
                        <button
                            type="button"
                            title={t('whiteboardHub.zoomReset')}
                            onClick={() => zoomBy(1)}
                            className="h-8 w-12 max-sm:hidden cursor-pointer rounded-md text-xs text-[var(--text-secondary)] tabular-nums hover:bg-[var(--bg-hover)]"
                            data-testid="whiteboard-zoom"
                        >
                            {Math.round(view.zoom * 100)}%
                        </button>
                        <FloatingButton
                            icon={Plus}
                            label={t('whiteboardHub.zoomIn')}
                            shortcut="+"
                            className="max-sm:hidden"
                            onClick={() => zoomBy(view.zoom * 1.25)}
                        />
                        <FloatingButton
                            icon={Maximize}
                            label={t('whiteboardHub.fit')}
                            shortcut="Shift+1"
                            onClick={fit}
                        />
                        <Divider />
                        <FloatingButton
                            icon={Presentation}
                            label={t('whiteboardHub.present.start')}
                            disabled={elements.length === 0}
                            onClick={present}
                            data-testid="whiteboard-present"
                        />
                        <FloatingButton
                            icon={expanded ? Shrink : Expand}
                            label={t(expanded ? 'whiteboardHub.leaveFullscreen' : 'whiteboardHub.fullscreen')}
                            shortcut="F"
                            onClick={toggleExpanded}
                            data-testid="whiteboard-fullscreen"
                        />
                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <button
                                    type="button"
                                    title={t('whiteboardHub.more')}
                                    aria-label={t('whiteboardHub.more')}
                                    className={floatingButton()}
                                    data-testid="whiteboard-more"
                                >
                                    <Ellipsis className="h-4 w-4" />
                                </button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent
                                align="end"
                                className="w-56"
                                onCloseAutoFocus={(event) => {
                                    event.preventDefault();
                                    if (!searching && !dialog) focusCanvas();
                                }}
                            >
                                <DropdownMenuItem onSelect={() => setSearching(true)}>
                                    <Search className={MENU_ICON} />
                                    {t('whiteboardHub.find')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => void copyAddress()}>
                                    <Link className={MENU_ICON} />
                                    {t('whiteboardHub.copyLink')}
                                </DropdownMenuItem>
                                {editable && (
                                    <DropdownMenuItem onSelect={() => setDialog('templates')}>
                                        <LayoutTemplate className={MENU_ICON} />
                                        {t('whiteboardHub.templates.title')}
                                    </DropdownMenuItem>
                                )}
                                <DropdownMenuSeparator />
                                <DropdownMenuItem
                                    disabled={elements.length === 0}
                                    onSelect={() => setDialog('export')}
                                    data-testid="whiteboard-export-open"
                                >
                                    <Download className={MENU_ICON} />
                                    {t('whiteboardHub.export.title')}
                                </DropdownMenuItem>
                                <DropdownMenuItem disabled={elements.length === 0} onSelect={() => void copyImage()}>
                                    <ImageIcon className={MENU_ICON} />
                                    {t('whiteboardHub.copyImage')}
                                </DropdownMenuItem>
                                {editable && (
                                    <DropdownMenuItem
                                        onSelect={() => setDialog('import')}
                                        data-testid="whiteboard-import-open"
                                    >
                                        <FileUp className={MENU_ICON} />
                                        {t('whiteboardHub.import.title')}
                                    </DropdownMenuItem>
                                )}
                                <DropdownMenuSeparator />
                                <DropdownMenuItem onSelect={() => setBare(true)} data-testid="whiteboard-hide-tools">
                                    <PanelBottomClose className={MENU_ICON} />
                                    {t('whiteboardHub.hideTools')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => setShowCursors(!showCursors)}>
                                    <MousePointer2 className={MENU_ICON} />
                                    {t(showCursors ? 'whiteboardHub.live.hide' : 'whiteboardHub.live.show')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => setDialog('shortcuts')}>
                                    <Keyboard className={MENU_ICON} />
                                    {t('whiteboardHub.shortcuts')}
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </div>
                )
            ) : (
                <WhiteboardPresenter
                    index={presenting}
                    count={Math.max(1, slides.length)}
                    title={slide?.text ?? title}
                    laser={laser}
                    onLaser={(on) => {
                        setLaser(on);
                        focusCanvas();
                    }}
                    onGo={(index) => {
                        setPresenting(index);
                        focusCanvas();
                    }}
                    onExit={stopPresenting}
                />
            )}

            {menu && (
                <WhiteboardMenu
                    menu={menu}
                    selected={selected}
                    units={units}
                    can={can}
                    actions={actions}
                    onAddSticky={addSticky}
                    onAddIssues={setPicking}
                    onComment={canComment ? startComment : undefined}
                    onTemplates={() => setDialog('templates')}
                    onPaste={(at) => void pasteFromMenu(at)}
                    onImport={() => setDialog('import')}
                    onFit={fit}
                    onCopyImage={() => void copyImage()}
                    onClose={closeMenu}
                    onClosed={() => !editing && !dialog && !linking && !thread && focusCanvas()}
                />
            )}
            {dialog === 'export' && (
                <ExportDialog source={{ title, elements, issues }} selection={selection} onClose={closeDialog} />
            )}
            {dialog === 'import' && (
                <ImportDialog onFiles={(files) => void takeFiles(files, center())} onClose={closeDialog} />
            )}
            {dialog === 'templates' && <TemplateDialog onPick={startFrom} onClose={closeDialog} />}
            {linking && (
                <LinkDialog
                    initial={'id' in linking ? linking : null}
                    onSave={saveLink}
                    onClose={() => {
                        setLinking(null);
                        window.setTimeout(focusCanvas, 50);
                    }}
                />
            )}
            {dialog === 'shortcuts' && <ShortcutsDialog editable={editable} onClose={closeDialog} />}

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
