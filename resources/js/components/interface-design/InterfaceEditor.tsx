import { Command, PanelLeft, PanelRight, Search, Variable } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { useTranslation } from '@/i18n';
import { useIsDarkTheme } from '@/hooks/useIsDarkTheme';
import { bindClipboard, copyLayers, cutLayers, pasteLayers } from '@/lib/interface-design/clipboard';
import { fromHex } from '@/lib/interface-design/color';
import type { InterfaceSession } from '@/lib/interface-design/session';
import { cn } from '@/lib/utils';
import { AssetsPanel } from './AssetsPanel';
import { VariablesDialog } from './VariablesDialog';
import { CodePanel } from './CodePanel';
import { CommandPalette } from './CommandPalette';
import { FindPanel } from './FindPanel';
import { InterfaceContext } from './engine';
import { IconButton } from './fields';
import { InterfaceCanvas } from './InterfaceCanvas';
import { InterfaceMenu } from './InterfaceMenu';
import { InterfaceToolbar } from './InterfaceToolbar';
import { LayersPanel } from './LayersPanel';
import { PropertiesPanel } from './PropertiesPanel';

const PANEL =
    'flex w-60 shrink-0 flex-col bg-[var(--bg-elevated)] max-md:absolute max-md:inset-y-0 max-md:z-20 max-md:shadow-[var(--shadow-md)]';

function Tabs<Name extends 'layers' | 'assets' | 'design' | 'code'>({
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

/** The interface design of an open session: pages and layers, the canvas, and the settings of the selection. */
export function InterfaceEditor({
    session,
    title,
    editable,
    view = null,
    onFailed,
}: {
    session: InterfaceSession;
    title: string;
    editable: boolean;
    /** What to show first; the whole first page when left out. */
    view?: { page: string; panX: number; panY: number; zoom: number } | null;
    onFailed: (reason: unknown) => void;
}) {
    const { t } = useTranslation();
    const { editor } = session;
    const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
    const [tab, setTab] = useState<'layers' | 'assets'>('layers');
    const [side, setSide] = useState<'design' | 'code'>('design');
    const [variablesOpen, setVariablesOpen] = useState(false);
    const [finding, setFinding] = useState(false);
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
    };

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
                        {tab === 'layers' ? <LayersPanel editable={editable} /> : <AssetsPanel editable={editable} />}
                    </aside>
                )}
                <div className="relative min-w-0 flex-1 bg-[var(--bg-subtle)]">
                    <div className="absolute inset-0" onContextMenu={openMenu}>
                        <InterfaceCanvas onReady={() => void showFirstView()} onFailed={onFailed} />
                    </div>
                    <div className="pointer-events-none absolute inset-x-7 top-7 z-10 flex justify-between">
                        {(['left', 'right'] as const).map((side) => (
                            <span
                                key={side}
                                className="pointer-events-auto rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] shadow-2xs"
                            >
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
                            <Tabs names={['design', 'code']} shown={side} onShow={setSide} />
                        </div>
                        {side === 'code' ? (
                            <CodePanel />
                        ) : (
                            <fieldset disabled={!editable} className="contents">
                                <PropertiesPanel title={title} />
                            </fieldset>
                        )}
                    </aside>
                )}
            </div>
            <CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} />
            <VariablesDialog open={variablesOpen} editable={editable} onClose={() => setVariablesOpen(false)} />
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
