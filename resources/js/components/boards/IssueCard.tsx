import { useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import {
    Activity,
    AlertTriangle,
    CalendarDays,
    Flag,
    GitBranch,
    GitCommit,
    GitPullRequest,
    PauseCircle,
    UserRound,
} from 'lucide-react';
import { memo, useEffect, useRef, useState } from 'react';
import { IssueTypeIcon, PriorityIcon } from '@/components/icons/JiraIcons';
import { ScopedLabelBadge } from '@/components/issues/ScopedLabelBadge';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import type { BoardIssueDto, BoardMetadata, BoardPermissions, ExtendedBoardCardLayout } from '@/types/board';
import { dueState, formatShortDate, initials } from './boardView';
import { type CardAction, IssueCardMenu } from './IssueCardMenu';

function isSafeHttpUrl(url: string | null | undefined): url is string {
    if (!url) return false;
    const trimmed = url.trim();
    return (
        trimmed.startsWith('https://') ||
        trimmed.startsWith('http://') ||
        (trimmed.startsWith('/') && !trimmed.startsWith('//'))
    );
}

export interface IssueCardActions {
    metadata: BoardMetadata;
    permissions: BoardPermissions;
    currentUserId: number | null;
    onAction: (issue: BoardIssueDto, action: CardAction) => void;
}

export const IssueCard = memo(function IssueCard({
    issue,
    layout,
    sortableId,
    disabled = false,
    isOverlay = false,
    onSelect,
    actions,
}: {
    issue: BoardIssueDto;
    layout: ExtendedBoardCardLayout;
    sortableId?: string;
    disabled?: boolean;
    isOverlay?: boolean;
    onSelect?: (issue: BoardIssueDto) => void;
    actions?: IssueCardActions;
}) {
    const { t, locale } = useTranslation();
    const [menuOpen, setMenuOpen] = useState(false);
    const [editing, setEditing] = useState(false);
    const [peeking, setPeeking] = useState(false);
    const [hovered, setHovered] = useState(false);
    const [draft, setDraft] = useState(issue.summary);
    const editRef = useRef<HTMLTextAreaElement>(null);
    const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
        id: sortableId ?? `issue-${issue.id}`,
        data: {
            type: 'issue',
            issue,
        },
        disabled: disabled || editing,
    });

    useEffect(() => {
        if (editing) {
            editRef.current?.focus();
            editRef.current?.select();
        }
    }, [editing]);

    useEffect(() => {
        if (!hovered || editing) {
            setPeeking(false);
            return;
        }
        const onKeyDown = (e: KeyboardEvent) => {
            if (e.code === 'Space' && !e.repeat) {
                const tag = (e.target as HTMLElement | null)?.tagName;
                if (tag === 'INPUT' || tag === 'TEXTAREA' || (e.target as HTMLElement | null)?.isContentEditable)
                    return;
                e.preventDefault();
                setPeeking(true);
            }
        };
        const onKeyUp = (e: KeyboardEvent) => {
            if (e.code === 'Space') setPeeking(false);
        };
        window.addEventListener('keydown', onKeyDown);
        window.addEventListener('keyup', onKeyUp);
        return () => {
            window.removeEventListener('keydown', onKeyDown);
            window.removeEventListener('keyup', onKeyUp);
        };
    }, [hovered, editing]);

    const handleAction = (action: CardAction) => {
        if (action.type === 'editSummary') {
            setDraft(issue.summary);
            setEditing(true);
            return;
        }
        actions?.onAction(issue, action);
    };

    const commitEdit = () => {
        const next = draft.trim();
        setEditing(false);
        if (next && next !== issue.summary) actions?.onAction(issue, { type: 'rename', summary: next });
    };

    const style = {
        transform: CSS.Transform.toString(transform),
        transition,
        padding: 'var(--density-card-p)',
    };

    const showKey = layout.show_key !== false;
    const showAssignee = layout.show_assignee !== false;
    const priorityLabel = `${t('issues.priority')}: ${issue.priority.name}`;
    const assigneeLabel = `${t('issues.assignee')}: ${issue.assignee?.name ?? t('agile.board.unassigned')}`;
    const showPriority = layout.show_priority !== false;
    const showPoints = layout.show_story_points !== false;
    const showLabels = layout.show_labels !== false;
    const showEpic = layout.show_epic !== false;
    const showDueDate = layout.show_due_date !== false;
    const showFlagged = layout.show_flagged !== false;
    const showDevelopment = layout.show_development !== false;
    const versions = layout.show_versions !== false ? issue.fix_versions : [];
    const isFlaggedVisible = showFlagged && issue.is_flagged;
    const devLinks = showDevelopment ? (issue.dev_links ?? []) : [];

    const isDone = issue.status.category === 'done';
    const due = showDueDate ? dueState(issue.due_date, isDone) : null;
    const configuredCustomFieldIds =
        (layout as ExtendedBoardCardLayout & { custom_field_ids?: number[] }).custom_field_ids ?? [];
    const visibleCustomFields = configuredCustomFieldIds
        .map((id) => {
            const meta = actions?.metadata.customFields?.find((cf) => cf.id === id);
            const raw = issue.custom_fields?.[`cf_${id}`];
            if (raw === undefined || raw === null || raw === '') return null;
            const formatted = Array.isArray(raw)
                ? raw.join(', ')
                : typeof raw === 'object'
                  ? JSON.stringify(raw)
                  : String(raw as string | number | boolean);
            return { id, label: meta?.name ?? `CF #${id}`, value: formatted };
        })
        .filter((x): x is { id: number; label: string; value: string } => x !== null)
        .slice(0, 3);
    const hasTags =
        (showEpic && issue.epic) ||
        (showLabels && issue.labels.length > 0) ||
        versions.length > 0 ||
        Boolean(issue.is_on_hold);

    return (
        <div
            ref={setNodeRef}
            style={style}
            {...attributes}
            {...listeners}
            onMouseEnter={() => setHovered(true)}
            onMouseLeave={() => {
                setHovered(false);
                setPeeking(false);
            }}
            onClick={() => {
                if (!isDragging && !editing && onSelect) onSelect(issue);
            }}
            data-testid={`board-card-${issue.key}`}
            data-flagged={isFlaggedVisible || undefined}
            className={`group/card relative rounded-lg border text-left transition-[box-shadow,background-color,border-color] cursor-pointer select-none focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] ${
                isFlaggedVisible ? 'bg-amber-50 dark:bg-amber-500/10' : 'bg-[var(--bg-elevated)]'
            } ${
                isOverlay
                    ? 'rotate-[1.5deg] border-[var(--accent-primary)] shadow-[var(--shadow-lg)]'
                    : isDragging
                      ? 'border-dashed border-[var(--accent-primary)]/50 bg-[var(--accent-subtle)]/40 opacity-50 shadow-none'
                      : isFlaggedVisible
                        ? 'border-amber-300/70 shadow-[var(--shadow-card)] hover:bg-amber-100/70 dark:border-amber-500/30 dark:hover:bg-amber-500/15'
                        : 'border-transparent shadow-[var(--shadow-card)] hover:bg-[var(--bg-surface)]'
            }`}
        >
            <div className="flex items-start gap-2">
                {editing ? (
                    <textarea
                        ref={editRef}
                        value={draft}
                        rows={3}
                        maxLength={500}
                        aria-label={t('agile.board.editSummary')}
                        data-testid={`board-card-edit-${issue.key}`}
                        onChange={(e) => setDraft(e.target.value)}
                        onClick={(e) => e.stopPropagation()}
                        onPointerDown={(e) => e.stopPropagation()}
                        onKeyDown={(e) => {
                            e.stopPropagation();
                            if (e.key === 'Enter' && !e.shiftKey) {
                                e.preventDefault();
                                commitEdit();
                            } else if (e.key === 'Escape') {
                                e.preventDefault();
                                setEditing(false);
                            }
                        }}
                        onBlur={commitEdit}
                        className="min-w-0 flex-1 resize-none rounded border-2 border-[var(--accent-primary)] bg-[var(--bg-canvas)] px-1.5 py-1 text-sm leading-snug text-[var(--text-primary)] outline-none"
                    />
                ) : (
                    <p
                        className={`min-w-0 flex-1 text-sm leading-snug break-words line-clamp-3 ${
                            isDone ? 'text-[var(--text-secondary)]' : 'text-[var(--text-primary)]'
                        }`}
                    >
                        {issue.summary}
                    </p>
                )}
                {actions && !isOverlay && !editing && (
                    <div
                        className={`-mt-0.5 -mr-1 shrink-0 transition-opacity ${
                            menuOpen
                                ? 'opacity-100'
                                : 'opacity-0 group-hover/card:opacity-100 group-focus-within/card:opacity-100 pointer-coarse:opacity-100'
                        }`}
                    >
                        <IssueCardMenu
                            issue={issue}
                            metadata={actions.metadata}
                            permissions={actions.permissions}
                            currentUserId={actions.currentUserId}
                            open={menuOpen}
                            onOpenChange={setMenuOpen}
                            onAction={handleAction}
                        />
                    </div>
                )}
            </div>

            {hasTags && (
                <div className="mt-2 flex flex-wrap gap-1">
                    {showEpic && issue.epic && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span
                                    className="inline-flex max-w-full items-center truncate rounded-sm px-1.5 py-px text-[11px] font-semibold"
                                    style={{
                                        color: issue.epic.color || '#6E5DC6',
                                        backgroundColor: `color-mix(in srgb, ${issue.epic.color || '#6E5DC6'} 14%, transparent)`,
                                    }}
                                >
                                    {issue.epic.summary}
                                </span>
                            </TooltipTrigger>
                            <TooltipContent>{`${issue.epic.key} · ${issue.epic.summary}`}</TooltipContent>
                        </Tooltip>
                    )}
                    {issue.is_on_hold && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span
                                    data-testid={`board-card-on-hold-${issue.key}`}
                                    className="inline-flex items-center gap-1 rounded-sm bg-amber-500/15 px-1.5 py-px text-[10px] font-semibold text-amber-700 dark:text-amber-300"
                                >
                                    <PauseCircle className="h-2.5 w-2.5" />
                                    {t('powerUx.onHold')}
                                </span>
                            </TooltipTrigger>
                            <TooltipContent className="max-w-xs leading-snug">
                                {issue.on_hold_reason || t('powerUx.onHoldTooltip')}
                            </TooltipContent>
                        </Tooltip>
                    )}
                    {showLabels &&
                        issue.labels.slice(0, 3).map((label) => <ScopedLabelBadge key={label.id} label={label} />)}
                    {showLabels && issue.labels.length > 3 && (
                        <span className="text-[11px] text-[var(--text-muted)]">+{issue.labels.length - 3}</span>
                    )}
                    {versions.length > 0 && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span className="max-w-full truncate rounded-sm bg-[var(--accent-subtle)] px-1.5 py-px text-[11px] text-[var(--accent-fg)]">
                                    {versions[0].name}
                                    {versions.length > 1 ? ` +${versions.length - 1}` : ''}
                                </span>
                            </TooltipTrigger>
                            <TooltipContent>{`${t('issues.fixVersions')}: ${versions.map((version) => version.name).join(', ')}`}</TooltipContent>
                        </Tooltip>
                    )}
                </div>
            )}

            {visibleCustomFields.length > 0 && (
                <div className="mt-1.5 flex flex-wrap gap-1" data-testid={`board-card-cf-${issue.key}`}>
                    {visibleCustomFields.map((cf) => (
                        <span
                            key={cf.id}
                            className="inline-flex max-w-full items-center gap-1 truncate rounded-sm border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-1.5 py-px text-[10px] text-[var(--text-secondary)]"
                        >
                            <span className="font-medium text-[var(--text-muted)]">{cf.label}:</span>
                            <span className="truncate font-mono">{cf.value}</span>
                        </span>
                    ))}
                </div>
            )}

            {peeking && (
                <div
                    data-testid={`board-card-peek-${issue.key}`}
                    className="absolute left-full top-0 z-50 ml-2 w-72 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 shadow-xl pointer-events-none"
                >
                    <div className="flex items-center justify-between gap-2 text-[11px] text-[var(--text-muted)]">
                        <span className="font-mono font-semibold">{issue.key}</span>
                        <span>{issue.status.name}</span>
                    </div>
                    <p className="mt-1 text-xs font-semibold text-[var(--text-primary)]">{issue.summary}</p>
                    {issue.description_text && (
                        <p className="mt-1.5 line-clamp-4 text-[11px] text-[var(--text-secondary)]">
                            {issue.description_text}
                        </p>
                    )}
                    <div className="mt-2 flex flex-wrap gap-2 text-[10px] text-[var(--text-muted)]">
                        <span>{priorityLabel}</span>
                        <span>• {assigneeLabel}</span>
                        {issue.story_points !== null && <span>• {issue.story_points} pts</span>}
                    </div>
                </div>
            )}

            {due && issue.due_date && (
                <div className="mt-2">
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <span
                                className={`inline-flex items-center gap-1 rounded-sm border px-1.5 py-px text-[11px] font-medium ${
                                    due === 'overdue'
                                        ? 'border-[var(--danger-fg)]/40 bg-[var(--danger-fg)]/10 text-[var(--danger-fg)]'
                                        : due === 'soon'
                                          ? 'border-amber-500/40 bg-amber-500/10 text-amber-700 dark:text-amber-400'
                                          : 'border-[var(--border-default)] text-[var(--text-secondary)]'
                                }`}
                            >
                                <CalendarDays className="h-3 w-3" />
                                {formatShortDate(issue.due_date, locale)}
                            </span>
                        </TooltipTrigger>
                        <TooltipContent>{`${t('issues.dueDate')}: ${formatShortDate(issue.due_date, locale)}${due === 'overdue' ? ` · ${t('agile.board.overdue')}` : ''}`}</TooltipContent>
                    </Tooltip>
                </div>
            )}

            {devLinks.length > 0 && (
                <div
                    className="mt-2 flex flex-wrap gap-1"
                    data-testid={`board-card-dev-${issue.key}`}
                    onClick={(e) => e.stopPropagation()}
                    onPointerDown={(e) => e.stopPropagation()}
                >
                    {devLinks.slice(0, 3).map((dl) => {
                        const Icon =
                            dl.kind === 'pull_request'
                                ? GitPullRequest
                                : dl.kind === 'commit'
                                  ? GitCommit
                                  : dl.kind === 'ci_run'
                                    ? Activity
                                    : GitBranch;
                        const content = (
                            <>
                                <Icon className="h-2.5 w-2.5 shrink-0" />
                                <span className="truncate">{dl.branch_name || dl.title}</span>
                            </>
                        );
                        if (isSafeHttpUrl(dl.url)) {
                            return (
                                <Tooltip key={dl.id}>
                                    <TooltipTrigger asChild>
                                        <a
                                            href={dl.url.trim()}
                                            target="_blank"
                                            rel="noreferrer"
                                            onClick={(e) => e.stopPropagation()}
                                            onPointerDown={(e) => e.stopPropagation()}
                                            className="inline-flex max-w-full items-center gap-1 rounded-sm border border-[var(--border-default)] bg-[var(--bg-surface)] px-1.5 py-px text-[10px] font-medium text-[var(--text-secondary)] hover:border-[var(--accent-primary)] hover:text-[var(--accent-fg)]"
                                        >
                                            {content}
                                        </a>
                                    </TooltipTrigger>
                                    <TooltipContent>{`${dl.title} (${dl.status})`}</TooltipContent>
                                </Tooltip>
                            );
                        }
                        return (
                            <Tooltip key={dl.id}>
                                <TooltipTrigger asChild>
                                    <span className="inline-flex max-w-full items-center gap-1 rounded-sm border border-[var(--border-default)] bg-[var(--bg-surface)] px-1.5 py-px text-[10px] font-medium text-[var(--text-secondary)]">
                                        {content}
                                    </span>
                                </TooltipTrigger>
                                <TooltipContent>{`${dl.title} (${dl.status})`}</TooltipContent>
                            </Tooltip>
                        );
                    })}
                    {devLinks.length > 3 && (
                        <span className="text-[10px] text-[var(--text-muted)]">+{devLinks.length - 3}</span>
                    )}
                </div>
            )}

            <div className="mt-2.5 flex items-center justify-between gap-2 text-xs text-[var(--text-muted)]">
                <div className="flex min-w-0 items-center gap-1.5">
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <span className="inline-flex" role="img" aria-label={issue.issue_type.name}>
                                <IssueTypeIcon
                                    slug={issue.issue_type.slug}
                                    icon={issue.issue_type.icon}
                                    color={issue.issue_type.color}
                                    size={16}
                                />
                            </span>
                        </TooltipTrigger>
                        <TooltipContent>{issue.issue_type.name}</TooltipContent>
                    </Tooltip>
                    {showKey && (
                        <span
                            className={`truncate text-xs font-semibold text-[var(--text-secondary)] ${
                                isDone ? 'line-through decoration-[var(--text-muted)]' : ''
                            }`}
                        >
                            {issue.key}
                        </span>
                    )}
                    {isFlaggedVisible && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span
                                    className="inline-flex items-center rounded-sm bg-amber-500/15 p-0.5 text-amber-700 dark:text-amber-400"
                                    data-testid={`board-card-flagged-${issue.key}`}
                                >
                                    <Flag className="h-3 w-3 fill-current" />
                                </span>
                            </TooltipTrigger>
                            <TooltipContent>{t('agile.board.flagged')}</TooltipContent>
                        </Tooltip>
                    )}
                    {issue.is_blocked && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span className="inline-flex items-center rounded-sm bg-[var(--danger-fg)]/10 p-0.5 text-[var(--danger-fg)]">
                                    <AlertTriangle className="h-3 w-3" />
                                </span>
                            </TooltipTrigger>
                            <TooltipContent>{t('agile.board.blocked')}</TooltipContent>
                        </Tooltip>
                    )}
                    {issue.subtask_count > 0 && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span className="inline-flex items-center gap-0.5 text-[11px]">
                                    <GitBranch className="h-3 w-3" />
                                    <span>{issue.subtask_count}</span>
                                </span>
                            </TooltipTrigger>
                            <TooltipContent>{t('agile.board.subtasks', { count: issue.subtask_count })}</TooltipContent>
                        </Tooltip>
                    )}
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                    {showPoints && issue.story_points !== null && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span className="inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-[var(--bg-subtle)] px-1.5 text-[11px] font-semibold text-[var(--text-primary)]">
                                    {issue.story_points}
                                </span>
                            </TooltipTrigger>
                            <TooltipContent>{`${t('agile.board.fieldStoryPoints')}: ${issue.story_points}`}</TooltipContent>
                        </Tooltip>
                    )}
                    {showPriority && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span className="inline-flex" role="img" aria-label={priorityLabel}>
                                    <PriorityIcon slug={issue.priority.slug} color={issue.priority.color} size={16} />
                                </span>
                            </TooltipTrigger>
                            <TooltipContent>{priorityLabel}</TooltipContent>
                        </Tooltip>
                    )}
                    {showAssignee && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span className="inline-flex" role="img" aria-label={assigneeLabel}>
                                    {issue.assignee ? (
                                        <Avatar className="size-6">
                                            {issue.assignee.avatar_url && (
                                                <AvatarImage src={issue.assignee.avatar_url} alt="" />
                                            )}
                                            <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] text-white">
                                                {initials(issue.assignee.name)}
                                            </AvatarFallback>
                                        </Avatar>
                                    ) : (
                                        <span className="flex size-6 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                                            <UserRound aria-hidden="true" className="size-3.5" />
                                        </span>
                                    )}
                                </span>
                            </TooltipTrigger>
                            <TooltipContent>{assigneeLabel}</TooltipContent>
                        </Tooltip>
                    )}
                </div>
            </div>
        </div>
    );
});
