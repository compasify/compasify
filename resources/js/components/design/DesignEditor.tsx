import {
    ChevronDown,
    ChevronUp,
    Download,
    FileUp,
    Files,
    History,
    Minus,
    Play,
    Presentation,
    Plus,
    Redo2,
    Scaling,
    StickyNote,
    Undo2,
} from 'lucide-react';
import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import type { PageFileAction } from '@/components/docs/PageHeader';
import type { SyncStatus } from '@/components/docs/PresenceSyncBar';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { DesignEngine } from '@/lib/design/engine';
import { boundsOf, paperSide, union } from '@/lib/design/geometry';
import { styleAll, runsOf } from '@/lib/design/runs';
import { type DesignPayload, useDesign } from '@/lib/design/useDesign';
import { docsUpload } from '@/lib/docsApi';
import { cn } from '@/lib/utils';
import type { DesignBrand, DesignElement, DesignOp, NewElement } from '@/types/design';
import { DesignCanvas } from './DesignCanvas';
import {
    DesignContext,
    type DesignEditorState,
    type DesignTool,
    type Pen,
    type TextEditing,
    useDesignEditor,
} from './DesignContext';
import { DesignDialog, type DialogKey } from './DesignDialogs';
import { DesignPanels, DRAG_TYPE, type PanelKey } from './DesignPanels';
import { DesignPresenter } from './DesignPresenter';
import { openAudience, PresenterView } from './PresenterView';
import { SlideList } from './SlideList';
import { SheetPicture } from './DesignSheetView';
import { DesignStart } from './DesignStart';
import { DesignToolbar, ToolButton } from './DesignToolbar';

const CLIP_MARK = 'compasify-design:';
const STYLE_KEYS = [
    'fill',
    'stroke',
    'radius',
    'font',
    'size',
    'weight',
    'italic',
    'underline',
    'strike',
    'uppercase',
    'color',
    'align',
    'line_height',
    'letter_spacing',
    'effect',
    'opacity',
    'blend',
    'shadow',
    'filter',
] as const;

const MAX_SLIDES_FILE_BYTES = 100 * 1024 * 1024;

interface Props {
    isSlides: boolean;
    engine: DesignEngine;
    pageId: number;
    payload: DesignPayload;
    brand: DesignBrand;
    reloadBrand: () => Promise<void>;
    editable: boolean;
    canExport: boolean;
    aiEnabled: boolean;
    onStatus: (status: SyncStatus) => void;
    onFileActions: (actions: PageFileAction[]) => void;
}

function pictureSize(url: string): Promise<number> {
    return new Promise((resolve) => {
        const image = new Image();
        image.onload = () => resolve(image.naturalWidth / image.naturalHeight || 1);
        image.onerror = () => resolve(1);
        image.src = url;
    });
}

function isTyping(target: EventTarget | null): boolean {
    return (
        target instanceof HTMLElement &&
        (target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName))
    );
}

export function DesignEditor({
    isSlides,
    engine,
    pageId,
    payload,
    brand,
    reloadBrand,
    editable,
    canExport,
    aiEnabled,
    onStatus,
    onFileActions,
}: Props) {
    const { t } = useTranslation();
    const onError = useCallback(
        (message: string | null) => message !== null && toast.error(message || t('design.saveFailed')),
        [t],
    );
    const store = useDesign(engine, pageId, payload, editable, onStatus, onError);
    const { document: design, run } = store;
    const generation = useSyncExternalStore(engine.subscribe, () => engine.generation);
    const [sheetId, setSheetId] = useState(design.pages[0].id);
    const [selection, setSelection] = useState<string[]>([]);
    const [zoom, setZoomState] = useState(1);
    const [tool, setTool] = useState<DesignTool>('select');
    const [pen, setPen] = useState<Pen>({ color: '#111827', width: 4 });
    const [text, setText] = useState<TextEditing | null>(null);
    const [cropping, setCropping] = useState<string | null>(null);
    const [panel, setPanel] = useState<PanelKey | null>(
        editable && !isSlides && window.innerWidth > 900 ? 'elements' : null,
    );
    const [dialog, setDialog] = useState<DialogKey | null>(null);
    const [presenting, setPresenting] = useState(false);
    /** The speaker's view is open, with this window for the audience if the browser allowed one. */
    const [speaking, setSpeaking] = useState<{ audience: Window | null } | null>(null);
    const [importing, setImporting] = useState(false);
    const [toImport, setToImport] = useState<File | null>(null);
    const picker = useRef<HTMLInputElement>(null);
    const [strip, setStrip] = useState(true);
    const [notes, setNotes] = useState(isSlides);
    const [menu, setMenu] = useState<{ x: number; y: number; at: { x: number; y: number } } | null>(null);
    const [starting, setStarting] = useState(payload.version === 0 && editable && !isSlides);
    const scroller = useRef<HTMLDivElement>(null);
    const clipboard = useRef<DesignElement[]>([]);
    const styleClip = useRef<Record<string, unknown> | null>(null);
    const [hasStyle, setHasStyle] = useState(false);

    // Someone else, or the assistant, put something on an empty design.
    if (starting && store.version > 0) setStarting(false);

    const sheet = design.pages.find((page) => page.id === sheetId) ?? design.pages[0];
    const sheetSize = useMemo(
        () => ({ w: sheet.width ?? design.width, h: sheet.height ?? design.height }),
        [sheet, design.width, design.height],
    );
    const all = useMemo(() => design.pages.flatMap((page) => page.elements), [design]);
    const selected = useMemo(() => all.filter((element) => selection.includes(element.id)), [all, selection]);
    const settled = useDeferredValue(design);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- a new generation has more fonts
    const problems = useMemo(
        () => (panel === 'check' || editable ? engine.check(settled) : []),
        [engine, settled, generation, panel === 'check', editable],
    );

    const setZoom = useCallback((change: (now: number) => number) => {
        const view = scroller.current;
        setZoomState((now) => {
            const next = Math.min(5, Math.max(0.05, change(now)));
            if (view) {
                // Keeps the middle of the view where it is.
                const [x, y] = [view.scrollLeft + view.clientWidth / 2, view.scrollTop + view.clientHeight / 2];
                requestAnimationFrame(() =>
                    view.scrollTo((x * next) / now - view.clientWidth / 2, (y * next) / now - view.clientHeight / 2),
                );
            }
            return next;
        });
    }, []);

    const fit = useCallback(() => {
        const view = scroller.current;
        // A slide keeps room below it for the layouts an empty one offers.
        const [around, above] = isSlides ? [72, 170] : [140, 90];
        if (view)
            setZoomState(
                Math.max(
                    0.05,
                    Math.min((view.clientWidth - around) / sheetSize.w, (view.clientHeight - above) / sheetSize.h, 2),
                ),
            );
    }, [sheetSize, isSlides]);
    // Fits the page when the design opens and when its paper changes.
    useEffect(() => {
        if (!starting) fit();
        // eslint-disable-next-line react-hooks/exhaustive-deps -- not while pages of other sizes are looked at
    }, [design.width, design.height, starting]);

    useEffect(() => {
        const view = scroller.current;
        if (!view) return;
        const wheel = (event: WheelEvent) => {
            if (!event.ctrlKey && !event.metaKey) return;
            event.preventDefault();
            setZoom((now) => now * Math.exp(-event.deltaY * 0.002));
        };
        view.addEventListener('wheel', wheel, { passive: false });
        return () => view.removeEventListener('wheel', wheel);
    }, [setZoom, starting]);

    const goToSheet = useCallback(
        (id: string) => {
            setSheetId(id);
            // Only one slide is on screen, so nothing of another may stay selected.
            if (isSlides) {
                setSelection([]);
                setText(null);
                setCropping(null);
            }
        },
        [isSlides],
    );
    const showSheet = (id: string) => {
        setSheetId(id);
        scroller.current
            ?.querySelector(`[data-sheet="${CSS.escape(id)}"]`)
            ?.scrollIntoView({ block: 'center', behavior: 'smooth' });
    };
    const update = useCallback(
        (ids: string[], set: Record<string, unknown>) => void run([{ op: 'update', ids, set }]),
        [run],
    );

    const insert = useCallback(
        (elements: NewElement[], at?: { x: number; y: number }) => {
            void engine.needFonts(elements.flatMap((element) => element.font ?? []));
            const made = elements.map((element, index) =>
                engine.measure({ id: `new${index}`, x: 0, y: 0, w: 0, h: 0, ...element }),
            );
            const box = union(made.map(boundsOf));
            const middle = at ?? { x: sheetSize.w / 2, y: sheetSize.h / 2 };
            const [dx, dy] = [middle.x - box.x - box.w / 2, middle.y - box.y - box.h / 2];
            const ids = run([
                {
                    op: 'add',
                    page: sheet.id,
                    elements: made.map((element) => ({ ...element, id: '', x: element.x + dx, y: element.y + dy })),
                },
            ]);
            setTool('select');
            setSelection(ids);
            return ids;
        },
        [engine, run, sheet.id, sheetSize],
    );

    const addImages = useCallback<DesignEditorState['addImages']>(
        async (files, where = {}) => {
            for (const [index, file] of files.entries()) {
                const at = where.at && { x: where.at.x + index * 24, y: where.at.y + index * 24 };
                if (file.type === 'image/svg+xml') {
                    try {
                        insert([{ type: 'svg', svg: await file.text(), name: file.name, w: sheetSize.w * 0.4 }], at);
                    } catch (error) {
                        toast.error(error instanceof Error ? error.message : String(error));
                    }
                    continue;
                }
                const answer = await docsUpload<{ id: number; url: string }>(`/docs/${pageId}/assets`, file);
                if (!answer.ok || !answer.data) {
                    toast.error(answer.message ?? t('design.uploads.failed'));
                    continue;
                }
                const src = `asset:${answer.data.id}`;
                const ratio = await pictureSize(answer.data.url);
                if (where.replace && index === 0) {
                    update([where.replace], { src, ratio, crop: null });
                } else {
                    const w = Math.min(sheetSize.w * 0.6, sheetSize.h * 0.6 * ratio);
                    insert([{ type: 'image', src, ratio, w, h: w / ratio, name: file.name.slice(0, 200) }], at);
                }
            }
        },
        [insert, pageId, sheetSize, t, update],
    );

    const importSlides = async (file: File) => {
        setToImport(null);
        if (file.size > MAX_SLIDES_FILE_BYTES) {
            toast.error(t('design.slides.tooLarge'));
            return;
        }
        setImporting(true);
        const progress = toast.loading(t('design.slides.importing', { name: file.name }));
        const answer = await store.onServer(() =>
            docsUpload<{ undo: DesignOp[]; lost: string[] }>(`/docs/${pageId}/design/import`, file),
        );
        toast.dismiss(progress);
        setImporting(false);
        if (!answer.ok || !answer.data) {
            toast.error(answer.message ?? t('design.slides.unreadable', { name: file.name }));
            return;
        }
        setSelection([]);
        const { lost } = answer.data;
        if (lost.length === 0) toast.success(t('design.slides.imported'));
        else {
            const parts = lost.map((loss) => t(`design.slides.lost.${loss}` as TranslationKey)).join(', ');
            toast.warning(t('design.slides.imported'), {
                description: t('design.slides.lostParts', { parts }),
                duration: 15_000,
            });
        }
    };
    const askImport = (file: File) => {
        const isEmpty = design.pages.every((page) => page.elements.length === 0 && !page.notes);
        if (isEmpty) void importSlides(file);
        else setToImport(file);
    };

    useEffect(() => {
        if (!isSlides) return;
        const actions: PageFileAction[] = [
            {
                key: 'export',
                label: t('design.export.title'),
                icon: Download,
                isExport: true,
                onSelect: () => setDialog('export'),
            },
        ];
        if (editable)
            actions.unshift({
                key: 'import',
                label: t('design.slides.import'),
                icon: FileUp,
                disabled: importing,
                onSelect: () => picker.current?.click(),
            });
        onFileActions(actions);
        return () => onFileActions([]);
    }, [isSlides, editable, importing, onFileActions, t]);

    const removeSelected = useCallback(() => {
        const ids = selected.filter((element) => !element.locked).map((element) => element.id);
        if (ids.length > 0) run([{ op: 'remove', ids }]);
        setSelection([]);
    }, [run, selected]);

    const place = useCallback(
        (elements: DesignElement[], shift: number) => {
            const groups = new Map<string, string>();
            const copies = elements.map((element) => {
                const { group } = element;
                if (group && !groups.has(group)) groups.set(group, `g${Math.random().toString(36).slice(2, 9)}`);
                return {
                    ...element,
                    id: '',
                    x: element.x + shift,
                    y: element.y + shift,
                    ...(group ? { group: groups.get(group) } : {}),
                };
            });
            setSelection(run([{ op: 'add', page: sheet.id, elements: copies }]));
        },
        [run, sheet.id],
    );

    const copyStyle = () => {
        const [first] = selected;
        if (!first) return;
        styleClip.current = Object.fromEntries(
            STYLE_KEYS.filter((key) => first[key] !== undefined).map((key) => [key, first[key]]),
        );
        setHasStyle(true);
        toast.success(t('design.actions.styleCopied'));
    };
    const pasteStyle = () => {
        if (!styleClip.current) return;
        run(
            selected.map((element) => {
                const fits = Object.entries(styleClip.current!).filter(([key]) => {
                    if (key === 'filter') return element.type === 'image';
                    if (key === 'effect') return element.type === 'text';
                    if (key === 'fill') return element.type === 'shape' || element.type === 'text';
                    return !['radius'].includes(key) || element.type === 'shape' || element.type === 'image';
                });
                return { op: 'update', ids: [element.id], set: Object.fromEntries(fits) };
            }),
        );
    };

    const toBackground = () => {
        const [first] = selected;
        if (first?.type !== 'image' || !first.src) return;
        run([
            { op: 'remove', ids: [first.id] },
            { op: 'update_page', page: sheet.id, set: { background: { image: first.src } } },
        ]);
        setSelection([]);
    };

    // Keys and the clipboard work wherever the focus is, except in fields.
    const keys = useRef<(event: KeyboardEvent) => void>(() => {});
    keys.current = (event) => {
        if (
            isTyping(event.target) ||
            dialog ||
            presenting ||
            speaking ||
            starting ||
            document.querySelector('[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]')
        )
            return;
        const command = event.ctrlKey || event.metaKey;
        const key = event.key.toLowerCase();
        const ids = selection;
        const step = event.shiftKey ? 10 : 1;
        const move = (dx: number, dy: number) => {
            const ops = selected
                .filter((element) => !element.locked)
                .map((element) => ({ op: 'update', ids: [element.id], set: { x: element.x + dx, y: element.y + dy } }));
            if (ops.length > 0) run(ops);
        };
        const arrows: Record<string, [number, number]> = {
            arrowleft: [-step, 0],
            arrowright: [step, 0],
            arrowup: [0, -step],
            arrowdown: [0, step],
        };
        const toggle = (kind: 'bold' | 'italic' | 'underline') => {
            run(
                selected
                    .filter((element) => element.type === 'text' || element.type === 'shape')
                    .map((element) => {
                        const [first] = runsOf(element);
                        const now =
                            kind === 'bold'
                                ? (first?.weight ?? element.weight ?? 400) >= 600
                                : (first?.[kind] ?? element[kind]);
                        return {
                            op: 'update',
                            ids: [element.id],
                            set: styleAll(element, kind === 'bold' ? { weight: now ? 400 : 700 } : { [kind]: !now }),
                        };
                    }),
            );
        };
        const turn = (by: number) => {
            const next = design.pages[design.pages.indexOf(sheet) + by];
            if (next) goToSheet(next.id);
        };
        const actions: [boolean, () => void][] = [
            [isSlides && (key === 'pagedown' || (ids.length === 0 && key === 'arrowdown')), () => turn(1)],
            [isSlides && (key === 'pageup' || (ids.length === 0 && key === 'arrowup')), () => turn(-1)],
            [command && key === 'z' && !event.shiftKey, store.undo],
            [command && (key === 'y' || (key === 'z' && event.shiftKey)), store.redo],
            [
                command && key === 'a',
                () =>
                    setSelection(
                        sheet.elements
                            .filter((element) => !element.locked && !element.hidden)
                            .map((element) => element.id),
                    ),
            ],
            [command && key === 'd' && ids.length > 0, () => place(selected, 16)],
            [
                command && key === 'g' && ids.length > 0,
                () => update(ids, { group: event.shiftKey ? null : `g${Math.random().toString(36).slice(2, 9)}` }),
            ],
            [command && key === 'b' && ids.length > 0, () => toggle('bold')],
            [command && key === 'i' && ids.length > 0, () => toggle('italic')],
            [command && key === 'u' && ids.length > 0, () => toggle('underline')],
            [
                command && key === ']' && ids.length > 0,
                () => run([{ op: 'order', ids, to: event.shiftKey ? 'front' : 'forward' }]),
            ],
            [
                command && key === '[' && ids.length > 0,
                () => run([{ op: 'order', ids, to: event.shiftKey ? 'back' : 'backward' }]),
            ],
            [command && (key === '=' || key === '+'), () => setZoom((now) => now * 1.2)],
            [command && key === '-', () => setZoom((now) => now / 1.2)],
            [command && key === '0', fit],
            [(key === 'delete' || key === 'backspace') && ids.length > 0, removeSelected],
            [!command && key in arrows && ids.length > 0, () => move(...arrows[key])],
            [
                key === 'escape',
                () => {
                    setSelection([]);
                    setCropping(null);
                    setTool('select');
                },
            ],
            [
                key === 'enter' &&
                    selected.length === 1 &&
                    editable &&
                    ['text', 'shape', 'table'].includes(selected[0].type),
                () => setText({ id: selected[0].id, start: 0, end: 0 }),
            ],
            [
                !command && editable && key === 't',
                () =>
                    insert([
                        {
                            type: 'text',
                            text: t('design.text.body'),
                            size: Math.round(Math.min(sheetSize.w, sheetSize.h) * 0.04),
                        },
                    ]),
            ],
            [!command && editable && key === 'r', () => insert([{ type: 'shape', shape: 'rect', fill: '#2563eb' }])],
            [!command && editable && key === 'c', () => insert([{ type: 'shape', shape: 'ellipse', fill: '#2563eb' }])],
            [
                !command && editable && key === 'l',
                () => insert([{ type: 'line', from: [0, 0], to: [240, 0], stroke: { color: '#111827', width: 3 } }]),
            ],
            [!command && editable && key === 'p', () => setTool('draw')],
        ];
        const action = actions.find(([matches]) => matches);
        if (!action || event.altKey) return;
        event.preventDefault();
        event.stopPropagation();
        action[1]();
    };

    const clip = useRef<(event: ClipboardEvent) => void>(() => {});
    clip.current = (event) => {
        if (isTyping(event.target) || dialog || starting || !event.clipboardData) return;
        if (event.type === 'paste') {
            if (!editable) return;
            const files = [...event.clipboardData.files].filter((file) => file.type.startsWith('image/'));
            const raw = event.clipboardData.getData('text/plain');
            if (raw.startsWith(CLIP_MARK)) {
                try {
                    place(JSON.parse(raw.slice(CLIP_MARK.length)) as DesignElement[], 16);
                } catch {
                    return;
                }
            } else if (files.length > 0) void addImages(files);
            else if (raw.trim())
                insert([
                    {
                        type: 'text',
                        text: raw.trim(),
                        size: Math.round(Math.min(sheetSize.w, sheetSize.h) * 0.03),
                        w: sheetSize.w * 0.6,
                    },
                ]);
            else return;
        } else {
            if (selected.length === 0) return;
            clipboard.current = selected;
            event.clipboardData.setData('text/plain', CLIP_MARK + JSON.stringify(selected));
            if (event.type === 'cut' && editable) removeSelected();
        }
        event.preventDefault();
    };

    useEffect(() => {
        const onKey = (event: KeyboardEvent) => keys.current(event);
        const onClip = (event: ClipboardEvent) => clip.current(event);
        window.addEventListener('keydown', onKey, true);
        for (const type of ['copy', 'cut', 'paste'] as const) document.addEventListener(type, onClip);
        return () => {
            window.removeEventListener('keydown', onKey, true);
            for (const type of ['copy', 'cut', 'paste'] as const) document.removeEventListener(type, onClip);
        };
    }, []);

    const state = useMemo<DesignEditorState>(
        () => ({
            engine, generation, store, isSlides, pageId, brand, reloadBrand, sheet, sheetSize, goToSheet, selection,
            select: setSelection, selected, update, insert, addImages, tool, setTool, pen, setPen, text, setText, cropping, setCropping, zoom,
        }), // prettier-ignore
        [
            engine,
            generation,
            store,
            isSlides,
            pageId,
            brand,
            reloadBrand,
            sheet,
            sheetSize,
            goToSheet,
            selection,
            selected,
            update,
            insert,
            addImages,
            tool,
            pen,
            text,
            cropping,
            zoom,
        ],
    );

    const onDrop = (event: React.DragEvent) => {
        const target = (event.target as HTMLElement).closest<HTMLElement>('[data-sheet]');
        const raw = event.dataTransfer.getData(DRAG_TYPE);
        const files = [...event.dataTransfer.files].filter((file) => file.type.startsWith('image/'));
        const deck = isSlides && [...event.dataTransfer.files].find((file) => /\.(pptx|potx|ppsx)$/i.test(file.name));
        if (!raw && files.length === 0 && !deck) return;
        event.preventDefault();
        event.stopPropagation();
        if (deck) {
            askImport(deck);
            return;
        }
        const rect = target?.getBoundingClientRect();
        const at = rect && { x: (event.clientX - rect.left) / zoom, y: (event.clientY - rect.top) / zoom };
        if (raw) insert(JSON.parse(raw) as NewElement[], at);
        else void addImages(files, { at });
    };

    if (starting) {
        return (
            <DesignContext.Provider value={state}>
                <DesignStart aiEnabled={aiEnabled} onDone={() => setStarting(false)} />
            </DesignContext.Provider>
        );
    }

    const menuItem = (label: string, action: () => void, shortcut?: string) => (
        <DropdownMenuItem key={label} onSelect={action}>
            {label}
            {shortcut && <span className="ml-auto pl-3 text-xs text-[var(--text-muted)]">{shortcut}</span>}
        </DropdownMenuItem>
    );
    const ids = selection;

    return (
        <DesignContext.Provider value={state}>
            <div className="flex min-h-0 flex-1 max-sm:flex-col" data-testid="design-editor">
                {editable && <DesignPanels open={panel} onOpen={setPanel} aiEnabled={aiEnabled} problems={problems} />}
                {isSlides && <SlideList />}
                <div className="flex min-w-0 flex-1 flex-col">
                    <div
                        className="@container relative z-20 shrink-0 border-b border-[var(--border-default)] bg-[var(--bg-elevated)]"
                        data-print-hidden
                    >
                        <div className="flex flex-wrap items-center">
                            {editable && (
                                <div className="flex h-11 shrink-0 items-center gap-0.5 pl-2">
                                    <ToolButton
                                        icon={Undo2}
                                        label={t('design.actions.undo')}
                                        shortcut="Ctrl+Z"
                                        disabled={!store.canUndo}
                                        onClick={store.undo}
                                    />
                                    <ToolButton
                                        icon={Redo2}
                                        label={t('design.actions.redo')}
                                        shortcut="Ctrl+Y"
                                        disabled={!store.canRedo}
                                        onClick={store.redo}
                                    />
                                </div>
                            )}
                            {editable && (
                                <div className="order-last min-w-0 basis-full border-t border-[var(--border-default)] @6xl:order-none @6xl:flex-1 @6xl:basis-0 @6xl:border-t-0">
                                    <DesignToolbar
                                        onCopyStyle={copyStyle}
                                        onDuplicate={() => place(selected, 16)}
                                        onDelete={removeSelected}
                                        onAskAi={aiEnabled ? () => setPanel('ai') : undefined}
                                    />
                                </div>
                            )}
                            <div className="ml-auto flex h-11 shrink-0 items-center gap-0.5 pr-2">
                                {editable && (
                                    <ToolButton
                                        icon={Scaling}
                                        label={t(isSlides ? 'design.slides.sizeTitle' : 'design.resize.title')}
                                        onClick={() => setDialog('resize')}
                                    />
                                )}
                                {editable && !isSlides && (
                                    <ToolButton
                                        icon={Files}
                                        label={t('design.bulk.title')}
                                        onClick={() => setDialog('bulk')}
                                    />
                                )}
                                <ToolButton
                                    icon={History}
                                    label={t('design.versions.title')}
                                    onClick={() => setDialog('versions')}
                                />
                                {isSlides && (
                                    <ToolButton
                                        icon={Presentation}
                                        label={t('design.slides.presenterView')}
                                        onClick={() => setSpeaking({ audience: openAudience() })}
                                    />
                                )}
                                {isSlides ? (
                                    <Button size="sm" className="ml-1" onClick={() => setPresenting(true)}>
                                        <Play className="h-3.5 w-3.5" />
                                        <span className="max-lg:hidden">{t('design.present.title')}</span>
                                    </Button>
                                ) : (
                                    <ToolButton
                                        icon={Play}
                                        label={t('design.present.title')}
                                        onClick={() => setPresenting(true)}
                                    />
                                )}
                                {canExport && !isSlides && (
                                    <Button size="sm" className="ml-1" onClick={() => setDialog('export')}>
                                        <Download className="h-3.5 w-3.5" />
                                        <span className="max-lg:hidden">{t('design.export.button')}</span>
                                    </Button>
                                )}
                            </div>
                        </div>
                    </div>
                    <div
                        ref={scroller}
                        className="min-h-0 flex-1 overflow-auto bg-[var(--bg-subtle)] scrollbar-thin"
                        data-testid="design-canvas"
                        onPointerDown={(event) => {
                            if ((event.target as HTMLElement).closest('[data-sheet], button, input')) return;
                            setSelection([]);
                            setText(null);
                            setCropping(null);
                        }}
                        onDragOver={(event) => {
                            if (
                                editable &&
                                (event.dataTransfer.types.includes(DRAG_TYPE) ||
                                    event.dataTransfer.types.includes('Files'))
                            )
                                event.preventDefault();
                        }}
                        onDrop={(event) => editable && onDrop(event)}
                    >
                        <DesignCanvas
                            onMenu={(event, at) => editable && setMenu({ x: event.clientX, y: event.clientY, at })}
                        />
                    </div>
                    {notes && (
                        <textarea
                            key={sheet.id + (sheet.notes ?? '')}
                            defaultValue={sheet.notes ?? ''}
                            readOnly={!editable}
                            rows={3}
                            placeholder={t(isSlides ? 'design.slides.notesHint' : 'design.pages.notesHint')}
                            aria-label={t('design.pages.notes')}
                            className="shrink-0 resize-none border-t border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 text-sm outline-none"
                            onBlur={(event) =>
                                event.target.value !== (sheet.notes ?? '') &&
                                run([{ op: 'update_page', page: sheet.id, set: { notes: event.target.value } }])
                            }
                        />
                    )}
                    {!isSlides && strip && design.pages.length > 1 && (
                        <PageStrip current={sheet.id} onPick={showSheet} />
                    )}
                    <div
                        className="flex h-10 shrink-0 items-center gap-2 border-t border-[var(--border-default)] bg-[var(--bg-elevated)] px-3 text-xs text-[var(--text-secondary)]"
                        data-print-hidden
                    >
                        <Button
                            variant="ghost"
                            size="sm"
                            aria-pressed={notes}
                            className="h-7"
                            onClick={() => setNotes(!notes)}
                        >
                            <StickyNote className="h-3.5 w-3.5" />
                            {t('design.pages.notes')}
                        </Button>
                        {isSlides && (
                            <span className="truncate tabular-nums">
                                {t('design.slides.position', {
                                    number: design.pages.indexOf(sheet) + 1,
                                    count: design.pages.length,
                                })}
                            </span>
                        )}
                        {!isSlides && design.pages.length > 1 && (
                            <Button
                                variant="ghost"
                                size="sm"
                                aria-pressed={strip}
                                className="h-7"
                                onClick={() => setStrip(!strip)}
                            >
                                {strip ? (
                                    <ChevronDown className="h-3.5 w-3.5" />
                                ) : (
                                    <ChevronUp className="h-3.5 w-3.5" />
                                )}
                                {t('design.pages.count', { count: design.pages.length })}
                            </Button>
                        )}
                        <span className="truncate tabular-nums max-md:hidden">
                            {paperSide(sheetSize.w, design.unit)} × {paperSide(sheetSize.h, design.unit)} {design.unit}
                        </span>
                        <span className="flex-1" />
                        {store.lastEditor && (
                            <span className="truncate max-md:hidden">
                                {t('design.lastEditor', { name: store.lastEditor })}
                            </span>
                        )}
                        <Button
                            variant="ghost"
                            size="icon"
                            className="h-7 w-7"
                            aria-label={t('design.zoom.out')}
                            onClick={() => setZoom((now) => now / 1.2)}
                        >
                            <Minus className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                            variant="ghost"
                            size="sm"
                            className="h-7 w-14 tabular-nums"
                            aria-label={t('design.zoom.fit')}
                            title={t('design.zoom.fit')}
                            onClick={fit}
                        >
                            {Math.round(zoom * 100)}%
                        </Button>
                        <Button
                            variant="ghost"
                            size="icon"
                            className="h-7 w-7"
                            aria-label={t('design.zoom.in')}
                            onClick={() => setZoom((now) => now * 1.2)}
                        >
                            <Plus className="h-3.5 w-3.5" />
                        </Button>
                    </div>
                </div>
            </div>
            <DropdownMenu open={!!menu} onOpenChange={(open) => !open && setMenu(null)}>
                <DropdownMenuTrigger asChild>
                    <span className="fixed h-0 w-0" style={{ left: menu?.x ?? 0, top: menu?.y ?? 0 }} />
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start" className="w-72">
                    {selected.length > 0 && (
                        <>
                            {menuItem(
                                t('design.actions.copy'),
                                () => {
                                    clipboard.current = selected;
                                    void navigator.clipboard
                                        ?.writeText(CLIP_MARK + JSON.stringify(selected))
                                        .catch(() => {});
                                },
                                'Ctrl+C',
                            )}
                            {menuItem(t('design.actions.duplicate'), () => place(selected, 16), 'Ctrl+D')}
                            {menuItem(t('design.actions.copyStyle'), copyStyle)}
                            {hasStyle && menuItem(t('design.actions.pasteStyle'), pasteStyle)}
                            <DropdownMenuSeparator />
                            {menuItem(
                                t('design.position.front'),
                                () => run([{ op: 'order', ids, to: 'front' }]),
                                'Ctrl+Shift+]',
                            )}
                            {menuItem(
                                t('design.position.back'),
                                () => run([{ op: 'order', ids, to: 'back' }]),
                                'Ctrl+Shift+[',
                            )}
                            {selected.length === 1 &&
                                selected[0].type === 'image' &&
                                selected[0].src &&
                                menuItem(t('design.actions.toBackground'), toBackground)}
                            {menuItem(t(selected[0].locked ? 'design.actions.unlock' : 'design.actions.lock'), () =>
                                update(ids, { locked: !selected[0].locked }),
                            )}
                            {aiEnabled && menuItem(t('design.actions.askAi'), () => setPanel('ai'))}
                            <DropdownMenuSeparator />
                            {menuItem(t('design.actions.delete'), removeSelected, 'Del')}
                        </>
                    )}
                    {selected.length === 0 && (
                        <>
                            {clipboard.current.length > 0 &&
                                menuItem(t('design.actions.paste'), () => place(clipboard.current, 16), 'Ctrl+V')}
                            {menuItem(
                                t('design.actions.selectAll'),
                                () =>
                                    setSelection(
                                        sheet.elements
                                            .filter((element) => !element.locked)
                                            .map((element) => element.id),
                                    ),
                                'Ctrl+A',
                            )}
                            {menuItem(t(isSlides ? 'design.slides.duplicate' : 'design.pages.duplicate'), () =>
                                run([{ op: 'copy_page', page: sheet.id }]),
                            )}
                        </>
                    )}
                </DropdownMenuContent>
            </DropdownMenu>
            <DesignDialog open={dialog} onClose={() => setDialog(null)} />
            {presenting && <DesignPresenter onClose={() => setPresenting(false)} />}
            {speaking && <PresenterView audience={speaking.audience} onClose={() => setSpeaking(null)} />}
            {isSlides && (
                <input
                    ref={picker}
                    type="file"
                    accept=".pptx,.potx,.ppsx"
                    className="hidden"
                    data-testid="slides-file"
                    onChange={(event) => {
                        const file = event.target.files?.[0];
                        event.target.value = '';
                        if (file) askImport(file);
                    }}
                />
            )}
            <ConfirmDialog
                open={toImport !== null}
                onOpenChange={(open) => !open && setToImport(null)}
                title={t('design.slides.replaceTitle')}
                description={t('design.slides.replaceDesc')}
                confirmLabel={t('design.slides.replace')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => toImport && void importSlides(toImport)}
            />
        </DesignContext.Provider>
    );
}

/** Small pictures of the pages; dragging one puts it in another place. */
function PageStrip({ current, onPick }: { current: string; onPick: (id: string) => void }) {
    const { t } = useTranslation();
    const { engine, generation, store } = useDesignEditor();
    const design = useDeferredValue(store.document);
    const [dragged, setDragged] = useState<string | null>(null);
    return (
        <div
            className="flex shrink-0 gap-2 overflow-x-auto border-t border-[var(--border-default)] bg-[var(--bg-elevated)] px-3 py-2 scrollbar-thin"
            data-testid="design-pages"
            data-print-hidden
        >
            {design.pages.map((page, index) => {
                const [width, height] = [page.width ?? design.width, page.height ?? design.height];
                return (
                    <button
                        key={page.id}
                        type="button"
                        aria-label={t('design.pages.number', { number: index + 1 })}
                        aria-current={page.id === current}
                        draggable={store.editable}
                        className={cn(
                            'relative shrink-0 rounded border-2 border-transparent bg-[var(--bg-subtle)] [contain-intrinsic-size:auto_64px] [content-visibility:auto]',
                            page.id === current && 'border-[var(--accent-primary)]',
                        )}
                        onClick={() => onPick(page.id)}
                        onDragStart={() => setDragged(page.id)}
                        onDragOver={(event) => event.preventDefault()}
                        onDrop={(event) => {
                            event.stopPropagation();
                            if (!dragged || dragged === page.id) return;
                            const ids = design.pages.map((item) => item.id).filter((id) => id !== dragged);
                            ids.splice(index, 0, dragged);
                            store.run([{ op: 'arrange_pages', ids }]);
                            setDragged(null);
                        }}
                    >
                        <SheetPicture
                            engine={engine}
                            generation={generation}
                            page={page}
                            width={width}
                            height={height}
                            prefix={`t${page.id}-`}
                            className="pointer-events-none h-16 bg-white"
                            finished={false}
                        />
                        <span className="absolute bottom-0.5 left-0.5 rounded bg-black/60 px-1 text-[10px] text-white tabular-nums">
                            {index + 1}
                        </span>
                    </button>
                );
            })}
        </div>
    );
}
