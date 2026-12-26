import { EyeOff, Link2, Lock } from 'lucide-react';
import { memo, useEffect, useLayoutEffect, useRef } from 'react';
import { IssueTypeIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { textLimit, type WhiteboardColor, type WhiteboardElement } from '@/lib/whiteboard/elements';
import { isBoardImage } from '@/lib/whiteboard/images';
import { hostOf } from '@/lib/whiteboard/links';
import { fontSize, shapePath, strokePath, strokeWidth } from '@/lib/whiteboard/shapes';
import type { Cell } from '@/lib/whiteboard/table';
import type { WhiteboardIssue } from '@/types/whiteboard';
import { WhiteboardTable } from './WhiteboardTable';

export const NOTE_COLORS: Record<WhiteboardColor, string> = {
    yellow: 'border-amber-300 bg-amber-100 text-amber-950 dark:border-amber-700 dark:bg-amber-950 dark:text-amber-100',
    blue: 'border-sky-300 bg-sky-100 text-sky-950 dark:border-sky-700 dark:bg-sky-950 dark:text-sky-100',
    green: 'border-emerald-300 bg-emerald-100 text-emerald-950 dark:border-emerald-700 dark:bg-emerald-950 dark:text-emerald-100',
    pink: 'border-pink-300 bg-pink-100 text-pink-950 dark:border-pink-700 dark:bg-pink-950 dark:text-pink-100',
    purple: 'border-violet-300 bg-violet-100 text-violet-950 dark:border-violet-700 dark:bg-violet-950 dark:text-violet-100',
    orange: 'border-orange-300 bg-orange-100 text-orange-950 dark:border-orange-700 dark:bg-orange-950 dark:text-orange-100',
    red: 'border-red-300 bg-red-100 text-red-950 dark:border-red-700 dark:bg-red-950 dark:text-red-100',
    teal: 'border-teal-300 bg-teal-100 text-teal-950 dark:border-teal-700 dark:bg-teal-950 dark:text-teal-100',
    gray: 'border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-primary)]',
};

const SHAPE_COLORS: Record<WhiteboardColor, string> = {
    yellow: 'fill-amber-100 stroke-amber-400 dark:fill-amber-950 dark:stroke-amber-600',
    blue: 'fill-sky-100 stroke-sky-400 dark:fill-sky-950 dark:stroke-sky-600',
    green: 'fill-emerald-100 stroke-emerald-400 dark:fill-emerald-950 dark:stroke-emerald-600',
    pink: 'fill-pink-100 stroke-pink-400 dark:fill-pink-950 dark:stroke-pink-600',
    purple: 'fill-violet-100 stroke-violet-400 dark:fill-violet-950 dark:stroke-violet-600',
    orange: 'fill-orange-100 stroke-orange-400 dark:fill-orange-950 dark:stroke-orange-600',
    red: 'fill-red-100 stroke-red-400 dark:fill-red-950 dark:stroke-red-600',
    teal: 'fill-teal-100 stroke-teal-400 dark:fill-teal-950 dark:stroke-teal-600',
    gray: 'fill-[var(--bg-elevated)] stroke-[var(--border-strong)]',
};

const SECTION_COLORS: Record<WhiteboardColor, string> = {
    yellow: 'border-amber-300 bg-amber-50/70 dark:border-amber-800 dark:bg-amber-950/30',
    blue: 'border-sky-300 bg-sky-50/70 dark:border-sky-800 dark:bg-sky-950/30',
    green: 'border-emerald-300 bg-emerald-50/70 dark:border-emerald-800 dark:bg-emerald-950/30',
    pink: 'border-pink-300 bg-pink-50/70 dark:border-pink-800 dark:bg-pink-950/30',
    purple: 'border-violet-300 bg-violet-50/70 dark:border-violet-800 dark:bg-violet-950/30',
    orange: 'border-orange-300 bg-orange-50/70 dark:border-orange-800 dark:bg-orange-950/30',
    red: 'border-red-300 bg-red-50/70 dark:border-red-800 dark:bg-red-950/30',
    teal: 'border-teal-300 bg-teal-50/70 dark:border-teal-800 dark:bg-teal-950/30',
    gray: 'border-[var(--border-strong)] bg-[var(--bg-elevated)]/60',
};

export const PEN_COLORS: Record<WhiteboardColor, string> = {
    yellow: 'stroke-amber-500',
    blue: 'stroke-sky-500',
    green: 'stroke-emerald-500',
    pink: 'stroke-pink-500',
    purple: 'stroke-violet-500',
    orange: 'stroke-orange-500',
    red: 'stroke-red-500',
    teal: 'stroke-teal-500',
    gray: 'stroke-[var(--text-primary)]',
};

export const PEN_FILLS: Record<WhiteboardColor, string> = {
    yellow: 'fill-amber-500',
    blue: 'fill-sky-500',
    green: 'fill-emerald-500',
    pink: 'fill-pink-500',
    purple: 'fill-violet-500',
    orange: 'fill-orange-500',
    red: 'fill-red-500',
    teal: 'fill-teal-500',
    gray: 'fill-[var(--text-primary)]',
};
const TEXT_COLORS: Record<WhiteboardColor, string> = {
    yellow: 'text-amber-500',
    blue: 'text-sky-500',
    green: 'text-emerald-500',
    pink: 'text-pink-500',
    purple: 'text-violet-500',
    orange: 'text-orange-500',
    red: 'text-red-500',
    teal: 'text-teal-500',
    gray: 'text-[var(--text-primary)]',
};
const NOTE_EDGES: Record<WhiteboardColor, string> = {
    yellow: 'border-amber-400',
    blue: 'border-sky-400',
    green: 'border-emerald-400',
    pink: 'border-pink-400',
    purple: 'border-violet-400',
    orange: 'border-orange-400',
    red: 'border-red-400',
    teal: 'border-teal-400',
    gray: 'border-[var(--border-default)]',
};
const ALIGN = { left: 'text-left', center: 'text-center', right: 'text-right' };

/** The dashes of a line, in proportion to its thickness. */
export const dashOf = (el: WhiteboardElement) =>
    el.dash ? `${strokeWidth(el) * 4} ${strokeWidth(el) * 3}` : undefined;

export function Stroke({ element: el }: { element: WhiteboardElement }) {
    return (
        <path
            d={strokePath(el.points ?? [])}
            fill="none"
            strokeWidth={strokeWidth(el)}
            strokeLinecap="round"
            strokeLinejoin="round"
            opacity={el.marker ? 0.4 : undefined}
            className={PEN_COLORS[el.color ?? 'gray']}
        />
    );
}

/** Ends typing by giving the keyboard back to the board at once, so that the next key is a shortcut again. */
export function leaveEditor(input: HTMLElement) {
    input.blur();
    input.closest<HTMLElement>('[data-testid="whiteboard-canvas"]')?.focus({ preventScroll: true });
}

/** The text being typed. Grows its element instead of scrolling inside it. */
export function TextEditor({
    value,
    placeholder,
    className,
    limit = 2000,
    onText,
    onTab,
    onDone,
}: {
    value: string;
    placeholder: string;
    className?: string;
    limit?: number;
    /** Where Tab leads; without it, the key leaves the text. */
    onTab?: (step: 1 | -1) => void;
    onText: (text: string, height: number) => void;
    onDone: () => void;
}) {
    const ref = useRef<HTMLTextAreaElement>(null);
    useEffect(() => {
        ref.current?.focus({ preventScroll: true });
        ref.current?.select();
    }, []);
    useLayoutEffect(() => {
        const area = ref.current;
        if (!area) return;
        area.style.height = '0';
        area.style.height = `${area.scrollHeight}px`;
    }, [value]);
    return (
        <textarea
            ref={ref}
            rows={1}
            value={value}
            maxLength={limit}
            placeholder={placeholder}
            aria-label={placeholder}
            className={cn(
                'block w-full resize-none overflow-hidden bg-transparent outline-none placeholder:text-current placeholder:opacity-50',
                className,
            )}
            onChange={(event) => {
                const area = event.currentTarget;
                area.style.height = '0';
                onText(area.value, area.scrollHeight);
            }}
            onBlur={onDone}
            onPointerDown={(event) => event.stopPropagation()}
            onDoubleClick={(event) => event.stopPropagation()}
            onContextMenu={(event) => event.stopPropagation()}
            onKeyDown={(event) => {
                event.stopPropagation();
                if (event.key === 'Escape' || (event.key === 'Enter' && (event.ctrlKey || event.metaKey))) {
                    event.preventDefault();
                    leaveEditor(event.currentTarget);
                } else if (event.key === 'Tab' && onTab) {
                    event.preventDefault();
                    onTab(event.shiftKey ? -1 : 1);
                }
            }}
        />
    );
}

function IssueCardBody({ issue, issueKey }: { issue?: WhiteboardIssue; issueKey?: string }) {
    const { t } = useTranslation();
    if (!issue) {
        return (
            <div className="flex h-full items-center gap-2 text-xs text-[var(--text-muted)]">
                <Lock className="h-3.5 w-3.5 shrink-0" />
                <span>{t('whiteboardHub.issueUnavailable', { key: issueKey ?? '' })}</span>
            </div>
        );
    }
    return (
        <div className="flex h-full min-w-0 flex-col gap-1.5">
            <div className="flex min-w-0 items-center gap-1.5">
                <IssueTypeIcon
                    slug={issue.issue_type.slug}
                    icon={issue.issue_type.icon}
                    color={issue.issue_type.color}
                    size={14}
                />
                <span className="font-mono text-[11px] font-semibold text-[var(--accent-fg)]">{issue.key}</span>
                <span className="ml-auto min-w-0 truncate">
                    <StatusBadge name={issue.status.name} category={issue.status.category} />
                </span>
            </div>
            <div className="flex min-h-0 flex-1 items-end gap-2">
                <p className="line-clamp-2 min-w-0 flex-1 self-start text-[13px] leading-snug text-[var(--text-primary)]">
                    {issue.summary}
                </p>
                {issue.assignee && (
                    <Avatar className="h-5 w-5 shrink-0" title={issue.assignee.name}>
                        {issue.assignee.avatar_url && <AvatarImage src={issue.assignee.avatar_url} alt="" />}
                        <AvatarFallback className="bg-[var(--accent-primary)] text-[9px] text-white">
                            {issue.assignee.name.slice(0, 1).toUpperCase()}
                        </AvatarFallback>
                    </Avatar>
                )}
            </div>
        </div>
    );
}

export const WhiteboardElementView = memo(function WhiteboardElementView({
    element: el,
    issue,
    author,
    selected,
    editing,
    cell = null,
    editable,
    onText,
    onCell,
    onCellMove,
    onDone,
}: {
    element: WhiteboardElement;
    issue?: WhiteboardIssue;
    /** Whoever added the element, when that is shown. */
    author?: string;
    selected: boolean;
    editing: boolean;
    /** The cell being typed in, for a table. */
    cell?: Cell | null;
    editable: boolean;
    onText: (id: string, text: string, height: number) => void;
    onCell: (id: string, cell: Cell, text: string, height: number) => void;
    onCellMove: (id: string, cell: Cell, step: 1 | -1) => void;
    onDone: () => void;
}) {
    const { t } = useTranslation();
    const color = el.color ?? (el.type === 'sticky' ? 'yellow' : 'gray');
    const frame = {
        'data-element': el.id,
        'data-testid': `whiteboard-${el.type}`,
        style: { left: el.x, top: el.y, width: el.w, height: el.h } as React.CSSProperties,
    };
    const ring = selected && 'outline-2 outline-offset-2 outline-[var(--accent-primary)]';
    const cursor = editable && !el.locked ? 'cursor-move' : '';
    const letters = cn(el.bold && 'font-semibold', el.align && ALIGN[el.align]);
    const lettering = { fontSize: fontSize(el), lineHeight: 1.4 };
    const body = (placeholder: string, chrome: number, className?: string) =>
        editing ? (
            <TextEditor
                value={el.text ?? ''}
                placeholder={placeholder}
                className={cn(className, letters)}
                limit={textLimit(el.type)}
                onText={(text, height) => onText(el.id, text, height + chrome)}
                onDone={onDone}
            />
        ) : (
            <p className={cn('w-full break-words whitespace-pre-wrap', !el.text && 'opacity-50', className, letters)}>
                {el.text || (editable ? placeholder : '')}
            </p>
        );

    if (el.hidden) {
        return (
            <div
                {...frame}
                className="pointer-events-none absolute flex flex-col items-center justify-center gap-1 overflow-hidden rounded-md border border-dashed border-[var(--border-strong)] bg-[var(--bg-hover)] p-2 text-center text-xs text-[var(--text-muted)]"
            >
                <EyeOff className="h-4 w-4 shrink-0" />
                {author && <span className="line-clamp-2">{author}</span>}
            </div>
        );
    }
    if (el.type === 'table') {
        return (
            <div {...frame} className={cn('absolute', cursor, ring)} style={{ ...frame.style, ...lettering }}>
                <WhiteboardTable
                    element={el}
                    cell={editing ? cell : null}
                    letters={letters}
                    onText={(at, text, height) => onCell(el.id, at, text, height)}
                    onMove={(at, step) => onCellMove(el.id, at, step)}
                    onDone={onDone}
                />
            </div>
        );
    }
    if (el.type === 'note') {
        const [first, ...rest] = (el.text ?? '').split('\n');
        return (
            <div
                {...frame}
                className={cn(
                    'absolute overflow-hidden rounded-lg border bg-[var(--bg-elevated)] px-4 py-3.5 text-[var(--text-primary)] shadow-sm',
                    cursor,
                    el.color ? NOTE_EDGES[el.color] : NOTE_EDGES.gray,
                    ring,
                )}
                style={{ ...frame.style, ...lettering }}
            >
                {editing || !el.text ? (
                    body(t('whiteboardHub.notePlaceholder'), 34)
                ) : (
                    <div className={cn('break-words whitespace-pre-wrap', letters)}>
                        <p className="mb-1.5 text-base leading-snug font-semibold">{first}</p>
                        {rest.join('\n')}
                    </div>
                )}
            </div>
        );
    }
    if (el.type === 'stamp') {
        return (
            <div
                {...frame}
                className={cn('absolute flex items-center justify-center rounded-lg leading-none', cursor, ring)}
                style={{ ...frame.style, fontSize: Math.min(el.w, el.h) * 0.72 }}
            >
                {el.text}
            </div>
        );
    }
    if (el.type === 'link') {
        return (
            <div
                {...frame}
                className={cn(
                    'absolute flex items-center gap-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 shadow-sm',
                    editable && !el.locked ? 'cursor-move' : 'cursor-pointer',
                    ring,
                )}
            >
                <Link2 className="h-5 w-5 shrink-0 text-[var(--text-muted)]" />
                <span className="min-w-0">
                    <span className="line-clamp-2 text-sm leading-snug font-medium break-words text-[var(--accent-fg)]">
                        {el.text}
                    </span>
                    <span className="block truncate text-xs text-[var(--text-muted)]">{hostOf(el.href)}</span>
                </span>
            </div>
        );
    }
    if (el.type === 'section') {
        return (
            <div {...frame} className={cn('absolute rounded-xl border-2', cursor, SECTION_COLORS[color], ring)}>
                <div className="px-4 py-3 font-semibold text-[var(--text-primary)]" style={lettering}>
                    {body(t('whiteboardHub.sectionPlaceholder'), 0)}
                </div>
            </div>
        );
    }
    if (el.type === 'issue') {
        return (
            <div
                {...frame}
                className={cn(
                    'absolute overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-2.5 shadow-sm',
                    editable ? 'cursor-move' : 'cursor-pointer',
                    ring,
                )}
            >
                <IssueCardBody issue={issue} issueKey={el.issue_key} />
            </div>
        );
    }
    if (el.type === 'image') {
        return (
            <div {...frame} className={cn('absolute', cursor, ring)}>
                {isBoardImage(el.src) && (
                    <img src={el.src} alt="" draggable={false} className="pointer-events-none h-full w-full" />
                )}
            </div>
        );
    }
    if (el.type === 'draw') {
        // Only the line itself can be hit, not the empty room around it.
        return (
            <svg
                {...frame}
                className={cn('pointer-events-none absolute overflow-visible', cursor, ring)}
                aria-hidden="true"
            >
                <Stroke element={el} />
                <path
                    d={strokePath(el.points ?? [])}
                    fill="none"
                    stroke="transparent"
                    strokeWidth={Math.max(16, strokeWidth(el))}
                    style={{ pointerEvents: 'stroke' }}
                />
            </svg>
        );
    }
    if (el.type === 'text') {
        return (
            <div
                {...frame}
                className={cn('absolute px-1 py-1', el.color ? TEXT_COLORS[el.color] : TEXT_COLORS.gray, cursor, ring)}
                style={{ ...frame.style, ...lettering }}
            >
                {body(t('whiteboardHub.textPlaceholder'), 8)}
            </div>
        );
    }
    if (el.type === 'shape') {
        const inset = !el.shape || el.shape === 'rect' ? 'px-3 py-2' : 'px-[18%] py-[6%]';
        return (
            <div {...frame} className={cn('absolute rounded-lg', cursor, ring)}>
                <svg width={el.w} height={el.h} className="absolute inset-0 overflow-visible" aria-hidden="true">
                    <path
                        d={shapePath(el.shape ?? 'rect', el.w, el.h)}
                        strokeDasharray={dashOf(el)}
                        className={cn(
                            'stroke-2',
                            SHAPE_COLORS[color],
                            el.hollow && 'fill-transparent dark:fill-transparent',
                        )}
                    />
                </svg>
                <div
                    className={cn(
                        'relative flex h-full items-center justify-center overflow-hidden text-[var(--text-primary)]',
                        inset,
                    )}
                    style={lettering}
                >
                    {editing || el.text ? body(t('whiteboardHub.shapePlaceholder'), 16, 'text-center') : null}
                </div>
            </div>
        );
    }
    return (
        <div
            {...frame}
            className={cn(
                'absolute flex flex-col overflow-hidden rounded-md border shadow-sm',
                cursor,
                NOTE_COLORS[color],
                ring,
            )}
        >
            <div className="min-h-0 flex-1 px-3 py-2.5" style={lettering}>
                {body(t('whiteboardHub.stickyPlaceholder'), 50)}
            </div>
            {author && <div className="shrink-0 truncate px-3 pb-2 text-[11px] opacity-70">{author}</div>}
            {el.issue_key && (
                <div className="flex h-7 shrink-0 items-center gap-1.5 border-t border-current/15 px-3">
                    <span className="font-mono text-[11px] font-semibold">{el.issue_key}</span>
                    {issue && (
                        <span className="ml-auto min-w-0 truncate">
                            <StatusBadge name={issue.status.name} category={issue.status.category} />
                        </span>
                    )}
                </div>
            )}
        </div>
    );
});
