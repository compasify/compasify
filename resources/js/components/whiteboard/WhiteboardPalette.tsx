import {
    Circle,
    Diamond,
    Frame,
    Hand,
    ListPlus,
    type LucideIcon,
    MousePointer2,
    PenLine,
    Spline,
    Square,
    StickyNote,
    Type,
} from 'lucide-react';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

export type Tool =
    | 'select'
    | 'hand'
    | 'sticky'
    | 'text'
    | 'rect'
    | 'ellipse'
    | 'diamond'
    | 'section'
    | 'connector'
    | 'pen';

const TOOLS: ({ tool: Tool; icon: LucideIcon; key: string } | null)[] = [
    { tool: 'select', icon: MousePointer2, key: 'V' },
    { tool: 'hand', icon: Hand, key: 'H' },
    null,
    { tool: 'sticky', icon: StickyNote, key: 'N' },
    { tool: 'text', icon: Type, key: 'T' },
    { tool: 'rect', icon: Square, key: 'R' },
    { tool: 'ellipse', icon: Circle, key: 'O' },
    { tool: 'diamond', icon: Diamond, key: 'D' },
    { tool: 'connector', icon: Spline, key: 'L' },
    { tool: 'section', icon: Frame, key: 'S' },
    { tool: 'pen', icon: PenLine, key: 'P' },
];

export function toolForKey(key: string): Tool | undefined {
    return TOOLS.find((item) => item?.key === key.toUpperCase())?.tool;
}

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
    side?: 'top' | 'bottom';
} & React.ComponentPropsWithoutRef<'button'>) {
    return (
        <Tooltip delayDuration={200}>
            <TooltipTrigger asChild>
                <button
                    type="button"
                    aria-label={label}
                    className={cn(
                        'flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] disabled:cursor-default disabled:opacity-40 disabled:hover:bg-transparent max-sm:h-11 max-sm:w-11',
                        active && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)] hover:bg-[var(--accent-subtle)]',
                        className,
                    )}
                    {...props}
                >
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

export function WhiteboardPalette({
    tool,
    onTool,
    onAddIssues,
}: {
    tool: Tool;
    onTool: (tool: Tool) => void;
    onAddIssues: () => void;
}) {
    const { t } = useTranslation();
    return (
        <div
            role="toolbar"
            aria-label={t('whiteboardHub.tools')}
            className={cn(
                FLOATING_BAR,
                'absolute bottom-3 left-1/2 z-10 max-w-[calc(100%-1.5rem)] -translate-x-1/2 overflow-x-auto [scrollbar-width:none]',
            )}
        >
            {TOOLS.map((item) =>
                item ? (
                    <FloatingButton
                        key={item.tool}
                        icon={item.icon}
                        label={t(`whiteboardHub.tool.${item.tool}`)}
                        shortcut={item.key}
                        active={tool === item.tool}
                        aria-pressed={tool === item.tool}
                        onClick={() => onTool(item.tool)}
                        data-testid={`whiteboard-tool-${item.tool}`}
                    />
                ) : (
                    <span key="divider" className="mx-1 h-5 w-px shrink-0 bg-[var(--border-default)]" />
                ),
            )}
            <span className="mx-1 h-5 w-px shrink-0 bg-[var(--border-default)]" />
            <FloatingButton
                icon={ListPlus}
                label={t('whiteboardHub.addIssues')}
                shortcut="I"
                onClick={onAddIssues}
                data-testid="whiteboard-add-issues"
            />
        </div>
    );
}
