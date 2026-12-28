import { Command, MessageCirclePlus, PanelLeft, PanelRight, Play, Search, Variable } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { DesignOpening } from '@/components/docs/DesignOpening';
import { useTranslation } from '@/i18n';
import { useIsDarkTheme } from '@/hooks/useIsDarkTheme';
import { bindClipboard, copyLayers, cutLayers, pasteLayers } from '@/lib/interface-design/clipboard';
import { fromHex } from '@/lib/interface-design/color';
import { copyForPlaying, type Prototype } from '@/lib/interface-design/prototype';
import { placeOf, readPin } from '@/lib/interface-design/pins';
import type { DesignRoom } from '@/lib/interface-design/room';
import type { InterfaceSession } from '@/lib/interface-design/session';
import { cn } from '@/lib/utils';
import { AssetsPanel } from './AssetsPanel';
import { LibrariesDialog } from './LibrariesDialog';
import { VariablesDialog } from './VariablesDialog';
import { CodePanel } from './CodePanel';
import { CommentPins, type PinnedThread } from './CommentPins';
import { GuestCursors, GuestList } from './Guests';
import { CommandPalette } from './CommandPalette';
import { FindPanel } from './FindPanel';
import { InterfaceContext } from './engine';
import { IconButton } from './fields';
import { InterfaceCanvas } from './InterfaceCanvas';
import { InterfaceMenu } from './InterfaceMenu';
import { InterfaceToolbar } from './InterfaceToolbar';
import { LayersPanel } from './LayersPanel';
import { PropertiesPanel } from './PropertiesPanel';
import { PrototypeLinks } from './PrototypeLinks';
import { PrototypePanel } from './PrototypePanel';
import { PrototypeView } from './PrototypeView';

const PANEL =
    'flex w-60 shrink-0 flex-col bg-[var(--bg-elevated)] max-md:absolute max-md:inset-y-0 max-md:z-20 max-md:shadow-[var(--shadow-md)]';

function Tabs<Name extends 'layers' | 'assets' | 'design' | 'prototype' | 'code'>({
    names,
    shown,
    onShow,
}: {
    names: readonly Name[];
    shown: Name;
    onShow: (name: Name) => void;
}) {
    const { t } = useTranslation();
    return (
        <div role="tablist" className="flex min-w-0 flex-1">
            {names.map((name) => (
                <button
                    key={name}
                    type="button"
                    role="tab"
                    aria-selected={shown === name}
                    className={cn(
                        'h-7 truncate rounded-md px-1.5 text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]',
                        shown === name && 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]',
                    )}
                    onClick={() => onShow(name)}
                >
                    {t(`interface.${name}.title`)}
                </button>
            ))}
        </div>
    );
}

export interface InterfaceComments {
    threads: PinnedThread[];
    active: string | null;
    canAdd: boolean;
    /** The comment to show on the drawing; a new object shows it again. */
    located: { anchorId: string } | null;
    onOpen: (anchorId: string) => void;
    onAdd: (anchorId: string, quote: string) => void;
}

/** The interface design of an open session: pages and layers, the canvas, and the settings of the selection. */
export function InterfaceEditor({
    session,
    pageId,
    title,
    editable,
    view = null,
    room = null,
    comments,
    playsAtOnce = false,
    onFailed,
}: {
    session: InterfaceSession;
    /** The page it belongs to; left out for people without an account, who are offered no libraries. */
    pageId?: number;
    title: string;
    editable: boolean;
    /** What to show first; the whole first page when left out. */
    view?: { page: string; panX: number; panY: number; zoom: number } | null;
    /** The others who have it open. */
    room?: DesignRoom | null;
    comments?: InterfaceComments;
    /** Opens as a prototype, as from a link to one. */
    playsAtOnce?: boolean;
    onFailed: (reason: unknown) => void;
}) {
    const { t } = useTranslation();
    const { editor } = session;
    const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
    const [tab, setTab] = useState<'layers' | 'assets'>('layers');
    const [side, setSide] = useState<'design' | 'prototype' | 'code'>('design');
    const [variablesOpen, setVariablesOpen] = useState(false);
    const [librariesOpen, setLibrariesOpen] = useState(false);
    const [finding, setFinding] = useState(false);
    const [playing, setPlaying] = useState<{ prototype: Prototype; pageId: string; startId: string } | null>(null);
    const [commenting, setCommenting] = useState(false);
    const stopCommenting = useCallback(() => setCommenting(false), []);
    const [isShown, setIsShown] = useState(false);
    const [paletteOpen, setPaletteOpen] = useState(false);
    const isNarrow = window.matchMedia('(max-width: 767px)').matches;
    const [panels, setPanels] = useState({ left: !isNarrow, right: !isNarrow });

    const isDark = useIsDarkTheme();
    useEffect(() => {
        const style = getComputedStyle(document.documentElement);
        const color = (name: string) => fromHex(style.getPropertyValue(name).trim());
        const background = color('--bg-elevated');
        const tick = color('--border-default');
        const text = color('--text-muted');
        const accent = color('--accent-primary');
        if (background && tick && text) session.state.rulerTheme = { background, tick, text };
        if (accent) session.state.selectionTheme = { color: accent, foreground: { r: 1, g: 1, b: 1, a: 1 } };
        session.state.theme = isDark ? 'dark' : 'light';
        editor.requestRepaint();
    }, [session, editor, isDark]);

    useEffect(() => bindClipboard(session, editable), [session, editable]);

    useEffect(() => {
        const open = (event: KeyboardEvent) => {
            if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
            if (event.key === 'f') setFinding(true);
            else if (event.key === 'j' && editable) setPaletteOpen(true);
            else return;
            event.preventDefault();
        };
        window.addEventListener('keydown', open);
        return () => window.removeEventListener('keydown', open);
    }, [editable]);

    const showFirstView = async () => {
        const pages = editor.graph.getPages();
        const page = pages.find(({ id }) => id === view?.page);
        const first = page ?? pages[0];
        if (first) await editor.switchPage(first.id);
        if (page && view) {
            const { panX, panY, zoom } = view;
            Object.assign(session.state, { panX, panY, zoom });
            editor.requestRender();
        } else editor.zoomToFit();
        setIsShown(true);
    };

    const located = comments?.located;
    useEffect(() => {
        const pin = located && isShown ? readPin(located.anchorId) : null;
        if (!pin) return;
        const place = placeOf(editor.graph, pin);
        if (!place) {
            toast.info(t('interface.comments.gone'));
            return;
        }
        void (async () => {
            if (place.pageId !== session.state.currentPageId) await editor.switchPage(place.pageId);
            // The layer it follows may only be known once its page is loaded.
            const { x, y } = placeOf(editor.graph, pin) ?? place;
            const at = session.middle();
            const { state } = session;
            state.panX += (at.x - x) * state.zoom;
            state.panY += (at.y - y) * state.zoom;
            editor.requestRender();
        })();
    }, [located, isShown, editor, session, t]);

    /** Plays from the selected screen, or else from the first start, or the first screen. */
    const play = (from?: string) => {
        const { prototype } = session;
        const pageId = editor.state.currentPageId;
        const selected = editor.graph.getNode([...editor.state.selectedIds][0] ?? '');
        const startId =
            from ??
            (selected && prototype.screenOf(selected)?.id) ??
            prototype.flows(pageId)[0]?.id ??
            prototype.screens(pageId)[0]?.id;
        if (startId) setPlaying({ prototype: copyForPlaying(prototype), pageId, startId });
        else toast.info(t('interface.prototype.noScreens'));
    };

    const playFirst = useRef(playsAtOnce);
    useEffect(() => {
        if (!isShown || !playFirst.current) return;
        playFirst.current = false;
        play();
    });

    const openMenu = (event: React.MouseEvent) => {
        event.preventDefault();
        if (!editable) return;
        const target = event.target as HTMLElement;
        const layer = target.closest<HTMLElement>('[data-layer]')?.dataset.layer;
        if (layer) {
            if (!editor.state.selectedIds.has(layer)) editor.select([layer]);
        } else {
            const box = target.getBoundingClientRect();
            const at = editor.screenToCanvas(event.clientX - box.left, event.clientY - box.top);
            const before = [...editor.state.selectedIds];
            editor.selectAtPoint(at.x, at.y, null);
            // A right-click inside the selection is about the selection, not about what lies in it.
            const hit = [...editor.state.selectedIds][0];
            if (hit && before.some((id) => id === hit || editor.graph.isDescendant(hit, id))) editor.select(before);
        }
        setMenu({ x: event.clientX, y: event.clientY });
    };

    const paste = () =>
        void pasteLayers(session).catch((reason: unknown) => {
            console.error(reason);
            toast.error(t('interface.menu.pasteFailed'));
        });

    return (
        <InterfaceContext value={session}>
            <div className="relative flex min-h-0 flex-1" data-testid="interface-editor" data-own-keys>
                {panels.left && (
                    <aside
                        aria-label={t('interface.layers.title')}
                        className={cn(PANEL, 'border-r border-[var(--border-default)] max-md:left-0')}
                        onContextMenu={openMenu}
                    >
                        <div className="flex h-10 shrink-0 items-center border-b border-[var(--border-default)] px-2">
                            <Tabs names={['layers', 'assets']} shown={tab} onShow={setTab} />
                            <IconButton
                                icon={Search}
                                label={t('interface.find.title')}
                                shortcut="Ctrl+F"
                                onClick={() => setFinding(true)}
                            />
                            {editable && (
                                <IconButton
                                    icon={Command}
                                    label={t('interface.palette.title')}
                                    shortcut="Ctrl+J"
                                    onClick={() => setPaletteOpen(true)}
                                />
                            )}
                            <IconButton
                                icon={Variable}
                                label={t('interface.variables.title')}
                                onClick={() => setVariablesOpen(true)}
                            />
                        </div>
                        {tab === 'layers' ? (
                            <LayersPanel editable={editable} />
                        ) : (
                            <AssetsPanel
                                editable={editable}
                                onOpenLibraries={pageId ? () => setLibrariesOpen(true) : undefined}
                            />
                        )}
                    </aside>
                )}
                <div className="relative min-w-0 flex-1 bg-[var(--bg-subtle)]">
                    <div
                        className="absolute inset-0"
                        onContextMenu={openMenu}
                        onPointerMove={(event) => {
                            if (!room) return;
                            const box = event.currentTarget.getBoundingClientRect();
                            room.point(editor.screenToCanvas(event.clientX - box.left, event.clientY - box.top));
                        }}
                        onPointerLeave={() => room?.point(null)}
                    >
                        <InterfaceCanvas onReady={() => void showFirstView().catch(onFailed)} onFailed={onFailed}>
                            {side === 'prototype' && panels.right && <PrototypeLinks editable={editable} />}
                            {room && <GuestCursors room={room} />}
                            {comments && (
                                <CommentPins
                                    threads={comments.threads}
                                    active={comments.active}
                                    adding={commenting}
                                    onOpen={comments.onOpen}
                                    onAdd={(anchorId, quote) => {
                                        setCommenting(false);
                                        comments.onAdd(anchorId, quote);
                                    }}
                                    onStop={stopCommenting}
                                />
                            )}
                        </InterfaceCanvas>
                        {!isShown && <DesignOpening className="pointer-events-none absolute inset-0" />}
                    </div>
                    <div className="pointer-events-none absolute inset-x-7 top-7 z-10 flex justify-between">
                        {(['left', 'right'] as const).map((side) => (
                            <span
                                key={side}
                                className="pointer-events-auto flex rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] shadow-2xs"
                            >
                                {side === 'right' && room && <GuestList room={room} />}
                                {side === 'right' && comments?.canAdd && (
                                    <IconButton
                                        icon={MessageCirclePlus}
                                        label={t('interface.comments.add')}
                                        active={commenting}
                                        onClick={() => setCommenting((now) => !now)}
                                    />
                                )}
                                {side === 'right' && (
                                    <IconButton
                                        icon={Play}
                                        label={t('interface.prototype.play')}
                                        onClick={() => play()}
                                    />
                                )}
                                <IconButton
                                    icon={side === 'left' ? PanelLeft : PanelRight}
                                    label={t(`interface.panel.${side}`)}
                                    active={panels[side]}
                                    onClick={() => setPanels((now) => ({ ...now, [side]: !now[side] }))}
                                />
                            </span>
                        ))}
                    </div>
                    {finding && <FindPanel editable={editable} onClose={() => setFinding(false)} />}
                    <InterfaceToolbar editable={editable} />
                </div>
                {panels.right && (
                    <aside
                        aria-label={t('interface.properties')}
                        className={cn(
                            PANEL,
                            'overflow-y-auto border-l border-[var(--border-default)] scrollbar-thin max-md:right-0',
                        )}
                        data-testid="interface-properties"
                    >
                        <div className="sticky top-0 z-10 flex h-10 shrink-0 items-center border-b border-[var(--border-default)] bg-[var(--bg-elevated)] px-2">
                            <Tabs names={['design', 'prototype', 'code']} shown={side} onShow={setSide} />
                        </div>
                        {side === 'code' ? (
                            <CodePanel />
                        ) : (
                            <fieldset disabled={!editable} className="contents">
                                {side === 'prototype' ? (
                                    <PrototypePanel onPlay={play} />
                                ) : (
                                    <PropertiesPanel title={title} />
                                )}
                            </fieldset>
                        )}
                    </aside>
                )}
            </div>
            <CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} />
            <VariablesDialog open={variablesOpen} editable={editable} onClose={() => setVariablesOpen(false)} />
            {pageId && (
                <LibrariesDialog
                    open={librariesOpen}
                    pageId={pageId}
                    title={title}
                    editable={editable}
                    onClose={() => setLibrariesOpen(false)}
                />
            )}
            {playing && <PrototypeView {...playing} title={title} onClose={() => setPlaying(null)} />}
            {menu && (
                <InterfaceMenu
                    at={menu}
                    onCopy={() => void copyLayers(editor)}
                    onCut={() => void cutLayers(editor)}
                    onPaste={paste}
                    onClose={() => setMenu(null)}
                />
            )}
        </InterfaceContext>
    );
}
