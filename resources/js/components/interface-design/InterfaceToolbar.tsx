import { EDITOR_TOOLS, type Tool } from '@open-pencil/core';
import {
    ChevronDown,
    Circle,
    Diamond,
    Frame,
    Hand,
    type LucideIcon,
    Maximize,
    Minus,
    MousePointer2,
    Pencil,
    PenTool,
    Pipette,
    Plus,
    Redo2,
    Scaling,
    Slash,
    Spline,
    Square,
    SquareDashed,
    Star,
    StickyNote,
    Triangle,
    Type,
    Undo2,
} from 'lucide-react';
import { useRef, useState } from 'react';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { observed, useSession } from './engine';
import { IconButton } from './fields';

const ICONS = {
    SELECT: MousePointer2,
    SCALE: Scaling,
    FRAME: Frame,
    SECTION: SquareDashed,
    RECTANGLE: Square,
    LINE: Slash,
    ELLIPSE: Circle,
    POLYGON: Triangle,
    STAR: Star,
    PEN: PenTool,
    PENCIL: Pencil,
    TEXT: Type,
    STICKY: StickyNote,
    SHAPE_WITH_TEXT: Diamond,
    CONNECTOR: Spline,
    HAND: Hand,
    EYEDROPPER: Pipette,
} satisfies Partial<Record<Tool, LucideIcon>>;
type ShownTool = keyof typeof ICONS;

const SHORTCUTS: Partial<Record<ShownTool, string>> = {
    SELECT: 'V',
    SCALE: 'K',
    FRAME: 'F',
    SECTION: 'Shift+S',
    RECTANGLE: 'R',
    LINE: 'L',
    ELLIPSE: 'O',
    PEN: 'P',
    PENCIL: 'Shift+P',
    TEXT: 'T',
    HAND: 'H',
    EYEDROPPER: 'I',
};
const isShown = (tool: Tool): tool is ShownTool => tool in ICONS;
const GROUPS = EDITOR_TOOLS.map(({ key, flyout }) => (flyout ?? [key]).filter(isShown)).filter(
    (group) => group.length > 0,
);

function ToolGroup({ tools, active, onPick }: { tools: ShownTool[]; active: Tool; onPick: (tool: Tool) => void }) {
    const { t } = useTranslation();
    const last = useRef(tools[0]);
    const current = tools.find((tool) => tool === active);
    if (current) last.current = current;
    const shown = last.current;
    return (
        <div className="flex items-center">
            <IconButton
                icon={ICONS[shown]}
                label={t(`interface.tool.${shown}`)}
                shortcut={SHORTCUTS[shown]}
                active={current !== undefined}
                className="h-8 w-8"
                onClick={() => onPick(shown)}
            />
            {tools.length > 1 && (
                <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                        <button
                            type="button"
                            aria-label={t('interface.tool.more', { name: t(`interface.tool.${shown}`) })}
                            className="flex h-8 w-4 items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
                        >
                            <ChevronDown className="h-3 w-3" />
                        </button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent
                        side="top"
                        align="start"
                        className="w-52"
                        onCloseAutoFocus={(event) => event.preventDefault()}
                    >
                        {tools.map((tool) => {
                            const Icon = ICONS[tool];
                            return (
                                <DropdownMenuItem key={tool} onSelect={() => onPick(tool)}>
                                    <Icon className="h-4 w-4" />
                                    {t(`interface.tool.${tool}`)}
                                    <span className="ml-auto text-xs text-[var(--text-muted)]">{SHORTCUTS[tool]}</span>
                                </DropdownMenuItem>
                            );
                        })}
                    </DropdownMenuContent>
                </DropdownMenu>
            )}
        </div>
    );
}

const ZOOMS = [0.25, 0.5, 1, 2, 4];

/** The tools at the bottom of the canvas, with undo and zoom. */
export const InterfaceToolbar = observed(function InterfaceToolbar({ editable }: { editable: boolean }) {
    const { t } = useTranslation();
    const { editor, state } = useSession();
    const [menu, setMenu] = useState(false);
    void state.sceneVersion;
    const { activeTool, zoom } = state;
    const divider = <span className="mx-1 h-5 w-px shrink-0 bg-[var(--border-default)]" />;
    return (
        <div
            role="toolbar"
            aria-label={t('interface.toolbar')}
            className="absolute bottom-3 left-1/2 z-10 flex max-w-[calc(100%-1.5rem)] -translate-x-1/2 items-center overflow-x-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 shadow-[var(--shadow-md)] scrollbar-thin"
        >
            {editable && (
                <>
                    {GROUPS.map((group) => (
                        <ToolGroup
                            key={group[0]}
                            tools={group}
                            active={activeTool}
                            onPick={(tool) => editor.setTool(tool)}
                        />
                    ))}
                    {divider}
                    <IconButton
                        icon={Undo2}
                        label={t('interface.undo')}
                        shortcut="Ctrl+Z"
                        disabled={!editor.undo.canUndo}
                        onClick={() => editor.undoAction()}
                    />
                    <IconButton
                        icon={Redo2}
                        label={t('interface.redo')}
                        shortcut="Ctrl+Shift+Z"
                        disabled={!editor.undo.canRedo}
                        onClick={() => editor.redoAction()}
                    />
                    {divider}
                </>
            )}
            <IconButton icon={Minus} label={t('interface.zoom.out')} onClick={() => editor.zoomToLevel(zoom / 1.25)} />
            <DropdownMenu open={menu} onOpenChange={setMenu}>
                <DropdownMenuTrigger asChild>
                    <button
                        type="button"
                        aria-label={t('interface.zoom.title')}
                        className={cn(
                            'h-7 w-12 shrink-0 rounded-md text-xs text-[var(--text-secondary)] tabular-nums hover:bg-[var(--bg-hover)]',
                        )}
                    >
                        {Math.round(zoom * 100)}%
                    </button>
                </DropdownMenuTrigger>
                <DropdownMenuContent
                    side="top"
                    align="end"
                    className="w-56"
                    onCloseAutoFocus={(event) => event.preventDefault()}
                >
                    <DropdownMenuItem onSelect={() => editor.zoomToFit()}>
                        <Maximize className="h-4 w-4" />
                        {t('interface.zoom.fit')}
                        <span className="ml-auto text-xs text-[var(--text-muted)]">Shift+1</span>
                    </DropdownMenuItem>
                    <DropdownMenuItem disabled={state.selectedIds.size === 0} onSelect={() => editor.zoomToSelection()}>
                        <Maximize className="h-4 w-4" />
                        {t('interface.zoom.selection')}
                        <span className="ml-auto text-xs text-[var(--text-muted)]">Shift+2</span>
                    </DropdownMenuItem>
                    <DropdownMenuSeparator />
                    {ZOOMS.map((level) => (
                        <DropdownMenuItem key={level} onSelect={() => editor.zoomToLevel(level)}>
                            {level * 100}%
                        </DropdownMenuItem>
                    ))}
                    <DropdownMenuSeparator />
                    <DropdownMenuItem onSelect={() => (state.showRulers = !state.showRulers)}>
                        {t(state.showRulers ? 'interface.hideRulers' : 'interface.showRulers')}
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
            <IconButton icon={Plus} label={t('interface.zoom.in')} onClick={() => editor.zoomToLevel(zoom * 1.25)} />
        </div>
    );
});
