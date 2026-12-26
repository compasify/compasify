import {
    Eraser,
    FileUp,
    Frame,
    Hand,
    Highlighter,
    ImagePlus,
    LayoutTemplate,
    Link2,
    ListPlus,
    type LucideIcon,
    MessageSquarePlus,
    MousePointer2,
    NotebookText,
    PenLine,
    Plus,
    Shapes,
    Spline,
    Stamp,
    StickyNote,
    Table,
    Type,
} from 'lucide-react';
import { useState } from 'react';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import {
    SHAPES,
    type ShapeKind,
    STAMPS,
    STROKES,
    WHITEBOARD_COLORS,
    type WhiteboardColor,
} from '@/lib/whiteboard/elements';
import { shapePath } from '@/lib/whiteboard/shapes';
import { NOTE_COLORS } from './WhiteboardElementView';

export type Tool =
    | 'select'
    | 'hand'
    | 'sticky'
    | 'text'
    | ShapeKind
    | 'section'
    | 'connector'
    | 'pen'
    | 'marker'
    | 'eraser'
    | 'note'
    | 'table'
    | 'stamp'
    | 'comment';

/** The shapes as they come out on the board. */
const SHAPE_ICONS = Object.fromEntries(
    SHAPES.map((kind) => [
        kind,
        ({ className }: { className?: string }) => (
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} className={className}>
                <path d={shapePath(kind, 20, 18)} transform="translate(2 3)" strokeLinejoin="round" />
            </svg>
        ),
    ]),
) as unknown as Record<ShapeKind, LucideIcon>;

type ToolItem = { tool: Tool; icon: LucideIcon; key: string };
const TOOLS: (ToolItem | 'divider' | 'shapes' | 'stamps')[] = [
    { tool: 'select', icon: MousePointer2, key: 'V' },
    { tool: 'hand', icon: Hand, key: 'H' },
    'divider',
    { tool: 'sticky', icon: StickyNote, key: 'N' },
    { tool: 'note', icon: NotebookText, key: 'W' },
    { tool: 'text', icon: Type, key: 'T' },
    'shapes',
    { tool: 'connector', icon: Spline, key: 'L' },
    { tool: 'section', icon: Frame, key: 'S' },
    { tool: 'table', icon: Table, key: 'G' },
    { tool: 'pen', icon: PenLine, key: 'P' },
    { tool: 'marker', icon: Highlighter, key: 'M' },
    { tool: 'eraser', icon: Eraser, key: 'E' },
    'stamps',
];
const SHAPE_KEYS: Partial<Record<ShapeKind, string>> = { rect: 'R', ellipse: 'O', diamond: 'D' };

export const isShape = (tool: Tool): tool is ShapeKind => (SHAPES as readonly string[]).includes(tool);

/** Every tool with a key of its own, for the keyboard and the list of shortcuts. */
export const TOOL_KEYS: { tool: Tool; key: string }[] = [
    ...TOOLS.flatMap((item) => (typeof item === 'object' ? [{ tool: item.tool, key: item.key }] : [])),
    { tool: 'comment', key: 'C' },
    ...SHAPES.flatMap((shape) => (SHAPE_KEYS[shape] ? [{ tool: shape, key: SHAPE_KEYS[shape] }] : [])),
];

export function toolForKey(key: string): Tool | undefined {
    return TOOL_KEYS.find((item) => item.key === key.toUpperCase())?.tool;
}

export const floatingButton = (active = false, className?: string) =>
    cn(
        'flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] disabled:cursor-default disabled:opacity-40 disabled:hover:bg-transparent max-sm:h-11 max-sm:w-11',
        active && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)] hover:bg-[var(--accent-subtle)]',
        className,
    );

/** An icon button of the bars floating over the board. */
export function FloatingButton({
    icon: Icon,
    label,
    shortcut,
    active = false,
    side = 'top',
    className,
    ...props
}: {
    icon: LucideIcon;
    label: string;
    shortcut?: string;
    active?: boolean;
    side?: 'top' | 'bottom' | 'left';
} & React.ComponentPropsWithoutRef<'button'>) {
    return (
        <Tooltip delayDuration={200}>
            <TooltipTrigger asChild>
                <button type="button" aria-label={label} className={floatingButton(active, className)} {...props}>
                    <Icon className="h-4 w-4" />
                </button>
            </TooltipTrigger>
            <TooltipContent side={side}>
                {label}
                {shortcut && <kbd className="ml-2 font-mono opacity-70">{shortcut}</kbd>}
            </TooltipContent>
        </Tooltip>
    );
}

export const FLOATING_BAR =
    'flex items-center gap-0.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 shadow-md';

export const Divider = () => <span className="mx-1 h-5 w-px shrink-0 bg-[var(--border-default)]" />;

export function ColorDots({
    value,
    onPick,
}: {
    value: (color: WhiteboardColor) => boolean;
    onPick: (color: WhiteboardColor) => void;
}) {
    const { t } = useTranslation();
    return WHITEBOARD_COLORS.map((color) => (
        <button
            key={color}
            type="button"
            title={t(`whiteboardHub.color.${color}`)}
            aria-label={t(`whiteboardHub.color.${color}`)}
            aria-pressed={value(color)}
            onClick={() => onPick(color)}
            className={cn(
                'mx-0.5 h-5 w-5 shrink-0 cursor-pointer rounded-full border-2',
                NOTE_COLORS[color],
                value(color) && 'outline-2 outline-offset-1 outline-[var(--accent-primary)]',
            )}
        />
    ));
}

/** Buttons for the line thicknesses, drawn as dots of that size. */
export function StrokeSizes({ value, onPick }: { value: number | undefined; onPick: (stroke: number) => void }) {
    const { t } = useTranslation();
    return STROKES.map((stroke, i) => {
        const label = t(`whiteboardHub.strokes.${(['thin', 'medium', 'thick'] as const)[i]}`);
        return (
            <button
                key={stroke}
                type="button"
                title={label}
                aria-label={label}
                aria-pressed={value === stroke}
                onClick={() => onPick(stroke)}
                className={cn(
                    'flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-md hover:bg-[var(--bg-hover)]',
                    value === stroke && 'bg-[var(--accent-subtle)]',
                )}
            >
                <span className="rounded-full bg-current" style={{ width: stroke + 3, height: stroke + 3 }} />
            </button>
        );
    });
}

const ITEM_ICON = 'h-4 w-4 shrink-0 text-[var(--text-muted)]';

export interface PenStyle {
    color: WhiteboardColor;
    stroke: number;
}

export function WhiteboardPalette({
    tool,
    onTool,
    pen,
    onPen,
    stamp,
    onStamp,
    onAddIssues,
    onAddImage,
    onAddLink,
    onTemplates,
    onImport,
}: {
    tool: Tool;
    onTool: (tool: Tool) => void;
    pen: PenStyle;
    onPen: (pen: PenStyle) => void;
    stamp: string;
    onStamp: (stamp: string) => void;
    onAddIssues: () => void;
    onAddImage: () => void;
    onAddLink: () => void;
    onTemplates: () => void;
    onImport: () => void;
}) {
    const { t } = useTranslation();
    const [choosing, setChoosing] = useState(false);
    const [stamping, setStamping] = useState(false);
    const shape = isShape(tool) ? tool : null;
    const button = ({ tool: item, icon, key }: ToolItem) => (
        <FloatingButton
            key={item}
            icon={icon}
            label={t(`whiteboardHub.tool.${item}`)}
            shortcut={key}
            active={tool === item}
            aria-pressed={tool === item}
            onClick={() => {
                setChoosing(false);
                onTool(item);
            }}
            data-testid={`whiteboard-tool-${item}`}
        />
    );
    return (
        <div className="absolute bottom-3 left-1/2 z-10 flex max-w-[calc(100%-1.5rem)] -translate-x-1/2 flex-col items-center gap-2">
            {(tool === 'pen' || tool === 'marker') && (
                <div className={FLOATING_BAR} data-testid="whiteboard-pen-style">
                    <ColorDots value={(color) => pen.color === color} onPick={(color) => onPen({ ...pen, color })} />
                    <Divider />
                    <StrokeSizes value={pen.stroke} onPick={(stroke) => onPen({ ...pen, stroke })} />
                </div>
            )}
            <div
                role="toolbar"
                aria-label={t('whiteboardHub.tools')}
                className={cn(FLOATING_BAR, 'max-w-full overflow-x-auto [scrollbar-width:none]')}
            >
                {TOOLS.map((item) => {
                    if (item === 'divider') return <Divider key={item} />;
                    if (item === 'stamps') {
                        return (
                            <Popover key={item} open={stamping} onOpenChange={setStamping}>
                                <PopoverTrigger asChild>
                                    <button
                                        type="button"
                                        title={t('whiteboardHub.tool.stamp')}
                                        aria-label={t('whiteboardHub.tool.stamp')}
                                        className={floatingButton(tool === 'stamp')}
                                        data-testid="whiteboard-stamps"
                                    >
                                        {tool === 'stamp' ? stamp : <Stamp className="h-4 w-4" />}
                                    </button>
                                </PopoverTrigger>
                                <PopoverContent
                                    side="top"
                                    align="center"
                                    className="grid w-auto grid-cols-5 gap-0.5 p-1"
                                    onCloseAutoFocus={(event) => event.preventDefault()}
                                >
                                    {STAMPS.map((emoji) => (
                                        <button
                                            key={emoji}
                                            type="button"
                                            aria-label={emoji}
                                            className={cn(
                                                floatingButton(tool === 'stamp' && stamp === emoji),
                                                'text-lg',
                                            )}
                                            onClick={() => {
                                                setStamping(false);
                                                onStamp(emoji);
                                            }}
                                        >
                                            {emoji}
                                        </button>
                                    ))}
                                </PopoverContent>
                            </Popover>
                        );
                    }
                    if (item !== 'shapes') return button(item);
                    return (
                        <Popover key={item} open={choosing} onOpenChange={setChoosing}>
                            <PopoverTrigger asChild>
                                <button
                                    type="button"
                                    title={t('whiteboardHub.shapes')}
                                    aria-label={t('whiteboardHub.shapes')}
                                    className={floatingButton(shape !== null)}
                                    data-testid="whiteboard-shapes"
                                >
                                    <ShapeIcon shape={shape} />
                                </button>
                            </PopoverTrigger>
                            <PopoverContent
                                side="top"
                                align="center"
                                className="grid w-auto grid-cols-5 gap-0.5 p-1"
                                onCloseAutoFocus={(event) => event.preventDefault()}
                            >
                                {SHAPES.map((kind) =>
                                    button({ tool: kind, icon: SHAPE_ICONS[kind], key: SHAPE_KEYS[kind] ?? '' }),
                                )}
                            </PopoverContent>
                        </Popover>
                    );
                })}
                <Divider />
                <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                        <button
                            type="button"
                            title={t('whiteboardHub.insert')}
                            aria-label={t('whiteboardHub.insert')}
                            className={floatingButton()}
                            data-testid="whiteboard-insert"
                        >
                            <Plus className="h-4 w-4" />
                        </button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent
                        side="top"
                        align="end"
                        className="w-60"
                        onCloseAutoFocus={(event) => event.preventDefault()}
                    >
                        <DropdownMenuItem onSelect={onTemplates} data-testid="whiteboard-templates-open">
                            <LayoutTemplate className={ITEM_ICON} />
                            {t('whiteboardHub.templates.title')}
                        </DropdownMenuItem>
                        <DropdownMenuSeparator />
                        <DropdownMenuItem onSelect={onAddIssues} data-testid="whiteboard-add-issues">
                            <ListPlus className={ITEM_ICON} />
                            {t('whiteboardHub.addIssues')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={onAddImage} data-testid="whiteboard-add-image">
                            <ImagePlus className={ITEM_ICON} />
                            {t('whiteboardHub.addImage')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={onAddLink} data-testid="whiteboard-add-link">
                            <Link2 className={ITEM_ICON} />
                            {t('whiteboardHub.link.add')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={() => onTool('comment')}>
                            <MessageSquarePlus className={ITEM_ICON} />
                            {t('whiteboardHub.tool.comment')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={onImport}>
                            <FileUp className={ITEM_ICON} />
                            {t('whiteboardHub.import.title')}
                        </DropdownMenuItem>
                    </DropdownMenuContent>
                </DropdownMenu>
            </div>
        </div>
    );
}

function ShapeIcon({ shape }: { shape: ShapeKind | null }) {
    const Icon = shape ? SHAPE_ICONS[shape] : Shapes;
    return <Icon className="h-4 w-4" />;
}
