import { Lock } from 'lucide-react';
import { memo, useEffect, useLayoutEffect, useRef } from 'react';
import { IssueTypeIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { ShapeKind, WhiteboardColor, WhiteboardElement } from '@/lib/whiteboard/elements';
import type { WhiteboardIssue } from '@/types/whiteboard';

export const NOTE_COLORS: Record<WhiteboardColor, string> = {
    yellow: 'border-amber-300 bg-amber-100 text-amber-950 dark:border-amber-700 dark:bg-amber-950 dark:text-amber-100',
    blue: 'border-sky-300 bg-sky-100 text-sky-950 dark:border-sky-700 dark:bg-sky-950 dark:text-sky-100',
    green: 'border-emerald-300 bg-emerald-100 text-emerald-950 dark:border-emerald-700 dark:bg-emerald-950 dark:text-emerald-100',
    pink: 'border-pink-300 bg-pink-100 text-pink-950 dark:border-pink-700 dark:bg-pink-950 dark:text-pink-100',
    purple: 'border-violet-300 bg-violet-100 text-violet-950 dark:border-violet-700 dark:bg-violet-950 dark:text-violet-100',
    gray: 'border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-primary)]',
};

const SHAPE_COLORS: Record<WhiteboardColor, string> = {
    yellow: 'fill-amber-100 stroke-amber-400 dark:fill-amber-950 dark:stroke-amber-600',
    blue: 'fill-sky-100 stroke-sky-400 dark:fill-sky-950 dark:stroke-sky-600',
    green: 'fill-emerald-100 stroke-emerald-400 dark:fill-emerald-950 dark:stroke-emerald-600',
    pink: 'fill-pink-100 stroke-pink-400 dark:fill-pink-950 dark:stroke-pink-600',
    purple: 'fill-violet-100 stroke-violet-400 dark:fill-violet-950 dark:stroke-violet-600',
    gray: 'fill-[var(--bg-elevated)] stroke-[var(--border-strong)]',
};

const SECTION_COLORS: Record<WhiteboardColor, string> = {
    yellow: 'border-amber-300 bg-amber-50/70 dark:border-amber-800 dark:bg-amber-950/30',
    blue: 'border-sky-300 bg-sky-50/70 dark:border-sky-800 dark:bg-sky-950/30',
    green: 'border-emerald-300 bg-emerald-50/70 dark:border-emerald-800 dark:bg-emerald-950/30',
    pink: 'border-pink-300 bg-pink-50/70 dark:border-pink-800 dark:bg-pink-950/30',
    purple: 'border-violet-300 bg-violet-50/70 dark:border-violet-800 dark:bg-violet-950/30',
    gray: 'border-[var(--border-strong)] bg-[var(--bg-elevated)]/60',
};

export const PEN_COLORS: Record<WhiteboardColor, string> = {
    yellow: 'stroke-amber-500',
    blue: 'stroke-sky-500',
    green: 'stroke-emerald-500',
    pink: 'stroke-pink-500',
    purple: 'stroke-violet-500',
    gray: 'stroke-[var(--text-primary)]',
};

export function strokePath(points: [number, number][]): string {
    return points.map(([x, y], i) => `${i === 0 ? 'M' : 'L'} ${x} ${y}`).join(' ');
}

function ShapeOutline({ shape, w, h, color }: { shape: ShapeKind; w: number; h: number; color: WhiteboardColor }) {
    const className = cn('stroke-2', SHAPE_COLORS[color]);
    return (
        <svg width={w} height={h} className="absolute inset-0 overflow-visible" aria-hidden="true">
            {shape === 'ellipse' ? (
                <ellipse cx={w / 2} cy={h / 2} rx={w / 2 - 1} ry={h / 2 - 1} className={className} />
            ) : shape === 'diamond' ? (
                <polygon points={`${w / 2},1 ${w - 1},${h / 2} ${w / 2},${h - 1} 1,${h / 2}`} className={className} />
            ) : (
                <rect x={1} y={1} width={w - 2} height={h - 2} rx={8} className={className} />
            )}
        </svg>
    );
}

/** The text being typed. Grows its element instead of scrolling inside it. */
function TextEditor({
    value,
    placeholder,
    className,
    onText,
    onDone,
}: {
    value: string;
    placeholder: string;
    className?: string;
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
            maxLength={2000}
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
                    onDone();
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
    selected,
    editing,
    editable,
    onText,
    onDone,
}: {
    element: WhiteboardElement;
    issue?: WhiteboardIssue;
    selected: boolean;
    editing: boolean;
    editable: boolean;
    onText: (id: string, text: string, height: number) => void;
    onDone: () => void;
}) {
    const { t } = useTranslation();
    const color = el.color ?? (el.type === 'sticky' ? 'yellow' : 'gray');
    const frame = {
        'data-element': el.id,
        'data-testid': `whiteboard-${el.type}`,
        style: { left: el.x, top: el.y, width: el.w, height: el.h },
    };
    const ring = selected && 'outline-2 outline-offset-2 outline-[var(--accent-primary)]';
    const cursor = editable ? 'cursor-move' : '';
    const body = (placeholder: string, chrome: number, className?: string) =>
        editing ? (
            <TextEditor
                value={el.text ?? ''}
                placeholder={placeholder}
                className={className}
                onText={(text, height) => onText(el.id, text, height + chrome)}
                onDone={onDone}
            />
        ) : (
            <p className={cn('w-full break-words whitespace-pre-wrap', !el.text && 'opacity-50', className)}>
                {el.text || (editable ? placeholder : '')}
            </p>
        );

    if (el.type === 'section') {
        return (
            <div {...frame} className={cn('absolute rounded-xl border-2', cursor, SECTION_COLORS[color], ring)}>
                <div className="px-4 py-3 text-base font-semibold text-[var(--text-primary)]">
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
    if (el.type === 'draw') {
        return (
            <svg {...frame} className={cn('absolute overflow-visible', cursor, ring)} aria-hidden="true">
                <path
                    d={strokePath(el.points ?? [])}
                    fill="none"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    className={cn('stroke-[3]', PEN_COLORS[color])}
                />
            </svg>
        );
    }
    if (el.type === 'text') {
        return (
            <div {...frame} className={cn('absolute px-1 py-1 text-base text-[var(--text-primary)]', cursor, ring)}>
                {body(t('whiteboardHub.textPlaceholder'), 8)}
            </div>
        );
    }
    if (el.type === 'shape') {
        const inset = el.shape === 'rect' ? 'px-3 py-2' : 'px-[18%] py-[12%]';
        return (
            <div {...frame} className={cn('absolute rounded-lg', cursor, ring)}>
                <ShapeOutline shape={el.shape ?? 'rect'} w={el.w} h={el.h} color={color} />
                <div
                    className={cn(
                        'relative flex h-full items-center justify-center overflow-hidden text-center text-sm text-[var(--text-primary)]',
                        inset,
                    )}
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
            <div className="min-h-0 flex-1 px-3 py-2.5 text-sm leading-snug">
                {body(t('whiteboardHub.stickyPlaceholder'), 50)}
            </div>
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
