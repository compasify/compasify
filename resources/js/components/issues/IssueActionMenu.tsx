import {
    Archive,
    ArrowDown,
    ArrowDownToLine,
    ArrowRightLeft,
    ArrowUp,
    ArrowUpToLine,
    Clock,
    Copy,
    CopyPlus,
    Ellipsis,
    ExternalLink,
    Eye,
    EyeOff,
    Flag,
    FlagOff,
    Globe,
    KanbanSquare,
    Link2,
    Loader2,
    MessageSquare,
    PanelRightOpen,
    Paperclip,
    Pencil,
    Plus,
    ThumbsUp,
    Trash2,
    UserRound,
} from 'lucide-react';
import { type ComponentProps, type ReactNode, useState } from 'react';
import { PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import type { IssueDetailAction } from '@/components/issues/IssueDetailView';
import { PersonList } from '@/components/people/PersonSelect';
import {
    DropdownMenu,
    DropdownMenuCheckboxItem,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuSeparator,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import { cn } from '@/lib/utils';
import type { UserSummary } from '@/types/auth';
import type { AvailableTransitionDto, BoardPermissions, SprintDto } from '@/types/board';
import type { IssueTypeDto, LabelDto, PriorityDto } from '@/types/issue';

export type IssueMove = 'top' | 'up' | 'down' | 'bottom';

export type IssueMenuAction =
    | { type: 'open' }
    | { type: 'move'; where: IssueMove }
    | { type: 'sprint'; sprintId: number | null }
    | { type: 'transition'; transition: AvailableTransitionDto }
    | { type: 'assign'; userId: number | null }
    | { type: 'priority'; priorityId: number }
    | { type: 'epic'; epicId: number | null }
    | { type: 'labels'; names: string[] }
    | { type: 'flag'; flagged: boolean }
    | { type: 'watch'; watching: boolean }
    | { type: 'vote'; voted: boolean }
    | { type: 'editSummary' }
    | { type: 'copyLink' }
    | { type: 'copyKey' }
    | { type: 'detail'; action: IssueDetailAction }
    | { type: 'webLink' }
    | { type: 'addChild' }
    | { type: 'clone' }
    | { type: 'archive' }
    | { type: 'delete' };

/** The part of an issue every surface already has loaded. */
export interface IssueMenuIssue {
    id: number;
    key: string;
    summary: string;
    issue_type: IssueTypeDto;
    status_id: number;
    priority_id: number;
    assignee_id: number | null;
    epic_id: number | null;
    sprint_id: number | null;
    labels: LabelDto[];
    is_flagged: boolean;
    is_watching?: boolean;
    has_voted?: boolean;
    /** Loaded when the status list opens if the surface does not have them. */
    available_transitions?: AvailableTransitionDto[];
}

export type IssueMenuPermissions = Omit<BoardPermissions, 'canAdminister'>;

export interface IssueMenuOptions {
    users: UserSummary[];
    priorities: PriorityDto[];
    epics: { id: number; key: string; summary: string }[];
    labels: LabelDto[];
    sprints: SprintDto[];
}

export interface IssueMenuTarget<T extends IssueMenuIssue> {
    issue: T;
    x: number;
    y: number;
    /** Moves this surface can make; `false` shows the move disabled, a missing one hides it. */
    moves: Partial<Record<IssueMove, boolean>>;
    boardHref?: string;
    canAddChild?: boolean;
    /** Set where the summary can be edited in place. */
    onEditSummary?: () => void;
    /** Actions only this surface has, shown after the open actions. */
    extra?: ReactNode;
}

const MOVES = [
    { where: 'top', icon: ArrowUpToLine, label: 'issueMenu.toTop' },
    { where: 'up', icon: ArrowUp, label: 'issueMenu.up' },
    { where: 'down', icon: ArrowDown, label: 'issueMenu.down' },
    { where: 'bottom', icon: ArrowDownToLine, label: 'issueMenu.toBottom' },
] as const;

const ICON = 'h-4 w-4 shrink-0 text-[var(--text-muted)]';

export function sameNames(a: readonly string[], b: readonly string[]): boolean {
    return a.length === b.length && a.every((name) => b.includes(name));
}

export function IssueMenuButton({
    issueKey,
    busy = false,
    className,
    onOpen,
    ...props
}: {
    issueKey: string;
    busy?: boolean;
    onOpen: (event: React.MouseEvent<HTMLButtonElement>) => void;
} & Omit<ComponentProps<'button'>, 'onClick'>) {
    const { t } = useTranslation();
    return (
        <Tooltip>
            <TooltipTrigger asChild>
                <button
                    type="button"
                    aria-haspopup="menu"
                    aria-label={`${t('agile.board.cardActions')} ${issueKey}`}
                    {...props}
                    onPointerDown={(e) => e.stopPropagation()}
                    onKeyDown={(e) => e.stopPropagation()}
                    onClick={(e) => {
                        e.stopPropagation();
                        onOpen(e);
                    }}
                    className={cn(
                        'grid size-6 shrink-0 cursor-pointer place-items-center rounded text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] disabled:pointer-events-none disabled:opacity-50',
                        className,
                    )}
                >
                    {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <Ellipsis className="h-4 w-4" />}
                </button>
            </TooltipTrigger>
            <TooltipContent>{t('agile.board.cardActions')}</TooltipContent>
        </Tooltip>
    );
}

function StatusItems({
    issue,
    onSelect,
    transitions,
    failed,
}: {
    issue: IssueMenuIssue;
    onSelect: (transition: AvailableTransitionDto) => void;
    transitions: AvailableTransitionDto[] | null;
    failed: boolean;
}) {
    const { t } = useTranslation();
    if (failed) return <DropdownMenuItem disabled>{t('agile.board.requestFailed')}</DropdownMenuItem>;
    if (!transitions) {
        return (
            <DropdownMenuItem disabled>
                <Loader2 className="h-4 w-4 animate-spin" />
                {t('common.loading')}
            </DropdownMenuItem>
        );
    }
    const choices = transitions.filter((tr) => tr.to_status_id !== issue.status_id);
    if (choices.length === 0) return <DropdownMenuItem disabled>{t('agile.board.noTransitions')}</DropdownMenuItem>;
    return choices.map((tr) => (
        <DropdownMenuItem
            key={tr.id}
            disabled={!tr.allowed}
            title={tr.denial_reason ?? undefined}
            onSelect={() => onSelect(tr)}
        >
            {tr.name !== tr.to_status.name && <span className="truncate">{tr.name}</span>}
            <StatusBadge name={tr.to_status.name} category={tr.to_status.category} className="text-[10px]" />
        </DropdownMenuItem>
    ));
}

/** The one set of actions for an issue, opened by a right-click or the "…" button on every surface. */
export function IssueActionMenu<T extends IssueMenuIssue>({
    target,
    permissions,
    options,
    currentUserId,
    onAction,
    onClose,
    onRestoreFocus,
}: {
    target: IssueMenuTarget<T>;
    permissions: IssueMenuPermissions;
    options: IssueMenuOptions;
    currentUserId: number | null;
    onAction: (action: IssueMenuAction) => void;
    onClose: () => void;
    onRestoreFocus: () => void;
}) {
    const { t } = useTranslation();
    const { issue, moves } = target;
    const { canEdit, canAssign, canTransition, canCreate, canDelete, canLink, canComment, canWork } = permissions;
    const savedLabels = issue.labels.map((label) => label.name);
    const [labelNames, setLabelNames] = useState(savedLabels);
    const [transitions, setTransitions] = useState<AvailableTransitionDto[] | null>(
        issue.available_transitions ?? null,
    );
    const [transitionsFailed, setTransitionsFailed] = useState(false);

    const detail = (action: IssueDetailAction) => onAction({ type: 'detail', action });

    const loadTransitions = async () => {
        if (transitions) return;
        setTransitionsFailed(false);
        try {
            const res = await fetch(`/issues/${issue.id}/transitions`, { headers: buildJsonHeaders() });
            if (!res.ok) throw new Error(String(res.status));
            const body = (await res.json()) as { transitions?: AvailableTransitionDto[] };
            setTransitions(body.transitions ?? []);
        } catch {
            setTransitionsFailed(true);
        }
    };

    const isSubtask = issue.issue_type.is_subtask;
    const isEpic = issue.issue_type.hierarchy_level >= 2;
    const shownMoves = canEdit ? MOVES.filter(({ where }) => moves[where] !== undefined) : [];
    const showSprints = Boolean(permissions.canManageSprints) && options.sprints.length > 0 && !isSubtask && !isEpic;
    const showEpics = canEdit && !isSubtask && !isEpic && options.epics.length > 0;
    const showLabels = canEdit && (options.labels.length > 0 || savedLabels.length > 0);
    const labelChoices = [
        ...options.labels,
        ...issue.labels.filter((label) => !options.labels.some((option) => option.name === label.name)),
    ];
    const epics = [...options.epics].sort((a, b) => b.id - a.id);
    const showAdd = canComment || canWork || canEdit || canLink || target.canAddChild;

    const close = () => {
        // Labels are chosen together and saved once, when the menu closes.
        if (!sameNames(labelNames, savedLabels)) onAction({ type: 'labels', names: labelNames });
        onClose();
    };

    return (
        <DropdownMenu open onOpenChange={(open) => !open && close()}>
            <DropdownMenuTrigger asChild>
                <button
                    type="button"
                    aria-hidden="true"
                    tabIndex={-1}
                    className="pointer-events-none fixed size-px opacity-0"
                    style={{ left: target.x, top: target.y }}
                />
            </DropdownMenuTrigger>
            <DropdownMenuContent
                side="right"
                align="start"
                sideOffset={2}
                collisionPadding={8}
                aria-label={`${t('agile.board.cardActions')} ${issue.key}`}
                data-testid={`issue-menu-${issue.key}`}
                className="max-h-[var(--radix-dropdown-menu-content-available-height)] w-60 overflow-y-auto"
                onContextMenu={(e) => e.preventDefault()}
                onCloseAutoFocus={(e) => {
                    e.preventDefault();
                    // Leave focus alone when the chosen action already moved it to a dialog or an editor.
                    if (document.activeElement === document.body) onRestoreFocus();
                }}
            >
                <DropdownMenuItem onSelect={() => onAction({ type: 'open' })}>
                    <PanelRightOpen className={ICON} />
                    {t('agile.board.openIssue')}
                </DropdownMenuItem>
                <DropdownMenuItem asChild>
                    <a href={`/browse/${issue.key}`} target="_blank" rel="noreferrer">
                        <ExternalLink className={ICON} />
                        {t('issueMenu.openInNewTab')}
                    </a>
                </DropdownMenuItem>
                {target.boardHref && (
                    <DropdownMenuItem asChild>
                        <a href={target.boardHref}>
                            <KanbanSquare className={ICON} />
                            {t('issues.openOnBoard')}
                        </a>
                    </DropdownMenuItem>
                )}

                {target.extra && (
                    <>
                        <DropdownMenuSeparator />
                        {target.extra}
                    </>
                )}

                <DropdownMenuSeparator />
                {(shownMoves.length > 0 || showSprints || canEdit) && (
                    <DropdownMenuSub>
                        <DropdownMenuSubTrigger>{t('issueMenu.move')}</DropdownMenuSubTrigger>
                        <DropdownMenuSubContent>
                            {shownMoves.map(({ where, icon: Icon, label }) => (
                                <DropdownMenuItem
                                    key={where}
                                    disabled={!moves[where]}
                                    onSelect={() => onAction({ type: 'move', where })}
                                >
                                    <Icon className={ICON} />
                                    {t(label)}
                                </DropdownMenuItem>
                            ))}
                            {showSprints && (
                                <>
                                    {shownMoves.length > 0 && <DropdownMenuSeparator />}
                                    <DropdownMenuRadioGroup
                                        value={String(issue.sprint_id ?? 'backlog')}
                                        onValueChange={(v) =>
                                            onAction({ type: 'sprint', sprintId: v === 'backlog' ? null : Number(v) })
                                        }
                                    >
                                        {options.sprints.map((sprint) => (
                                            <DropdownMenuRadioItem key={sprint.id} value={String(sprint.id)}>
                                                <span className="truncate">{sprint.name}</span>
                                            </DropdownMenuRadioItem>
                                        ))}
                                        <DropdownMenuRadioItem value="backlog">
                                            {t('agile.backlog.backlogSection')}
                                        </DropdownMenuRadioItem>
                                    </DropdownMenuRadioGroup>
                                </>
                            )}
                            {canEdit && (
                                <>
                                    {(shownMoves.length > 0 || showSprints) && <DropdownMenuSeparator />}
                                    <DropdownMenuItem onSelect={() => detail('move')}>
                                        <ArrowRightLeft className={ICON} />
                                        {t('issueMenu.toProject')}
                                    </DropdownMenuItem>
                                </>
                            )}
                        </DropdownMenuSubContent>
                    </DropdownMenuSub>
                )}

                {canTransition && (
                    <DropdownMenuSub onOpenChange={(open) => open && void loadTransitions()}>
                        <DropdownMenuSubTrigger>{t('agile.board.changeStatus')}</DropdownMenuSubTrigger>
                        <DropdownMenuSubContent>
                            <StatusItems
                                issue={issue}
                                transitions={transitions}
                                failed={transitionsFailed}
                                onSelect={(transition) => onAction({ type: 'transition', transition })}
                            />
                        </DropdownMenuSubContent>
                    </DropdownMenuSub>
                )}

                {canAssign && (
                    <DropdownMenuSub>
                        <DropdownMenuSubTrigger>{t('agile.board.assignee')}</DropdownMenuSubTrigger>
                        <DropdownMenuSubContent className="w-72 overflow-hidden">
                            {currentUserId !== null && issue.assignee_id !== currentUserId && (
                                <>
                                    <DropdownMenuItem
                                        onSelect={() => onAction({ type: 'assign', userId: currentUserId })}
                                    >
                                        <UserRound className={ICON} />
                                        {t('agile.board.assignToMe')}
                                    </DropdownMenuItem>
                                    <DropdownMenuSeparator />
                                </>
                            )}
                            {/* Typing belongs to the search box here, not to the menu's own keyboard shortcuts. */}
                            <div
                                onPointerEnter={(e) => e.currentTarget.querySelector('input')?.focus()}
                                onKeyDown={(e) => {
                                    if (e.key !== 'Escape') e.stopPropagation();
                                }}
                            >
                                <PersonList
                                    listClassName="max-h-52"
                                    people={options.users}
                                    selected={[String(issue.assignee_id ?? 'none')]}
                                    extraOptions={[{ value: 'none', label: t('agile.board.unassigned') }]}
                                    onSelect={(_, person) => {
                                        onAction({ type: 'assign', userId: person?.id ?? null });
                                        close();
                                    }}
                                />
                            </div>
                        </DropdownMenuSubContent>
                    </DropdownMenuSub>
                )}

                {canEdit && (
                    <DropdownMenuSub>
                        <DropdownMenuSubTrigger>{t('agile.board.priority')}</DropdownMenuSubTrigger>
                        <DropdownMenuSubContent>
                            <DropdownMenuRadioGroup
                                value={String(issue.priority_id)}
                                onValueChange={(v) => onAction({ type: 'priority', priorityId: Number(v) })}
                            >
                                {options.priorities.map((priority) => (
                                    <DropdownMenuRadioItem key={priority.id} value={String(priority.id)}>
                                        <PriorityIcon slug={priority.slug} color={priority.color} size={14} />
                                        {priority.name}
                                    </DropdownMenuRadioItem>
                                ))}
                            </DropdownMenuRadioGroup>
                        </DropdownMenuSubContent>
                    </DropdownMenuSub>
                )}

                {showEpics && (
                    <DropdownMenuSub>
                        <DropdownMenuSubTrigger>{t('issueMenu.epic')}</DropdownMenuSubTrigger>
                        <DropdownMenuSubContent className="w-64">
                            <DropdownMenuRadioGroup
                                value={String(issue.epic_id ?? 'none')}
                                onValueChange={(v) =>
                                    onAction({ type: 'epic', epicId: v === 'none' ? null : Number(v) })
                                }
                            >
                                <DropdownMenuRadioItem value="none">{t('issueMenu.noEpic')}</DropdownMenuRadioItem>
                                {epics.map((epic) => (
                                    <DropdownMenuRadioItem
                                        key={epic.id}
                                        value={String(epic.id)}
                                        textValue={epic.summary}
                                    >
                                        <span className="shrink-0 font-mono text-xs text-[var(--text-muted)]">
                                            {epic.key}
                                        </span>
                                        <span className="truncate">{epic.summary}</span>
                                    </DropdownMenuRadioItem>
                                ))}
                            </DropdownMenuRadioGroup>
                        </DropdownMenuSubContent>
                    </DropdownMenuSub>
                )}

                {showLabels && (
                    <DropdownMenuSub>
                        <DropdownMenuSubTrigger>{t('issues.labels')}</DropdownMenuSubTrigger>
                        <DropdownMenuSubContent className="w-56">
                            {labelChoices.map((label) => (
                                <DropdownMenuCheckboxItem
                                    key={label.id}
                                    checked={labelNames.includes(label.name)}
                                    onSelect={(e) => e.preventDefault()}
                                    onCheckedChange={(checked) =>
                                        setLabelNames((names) =>
                                            checked
                                                ? [...names, label.name]
                                                : names.filter((name) => name !== label.name),
                                        )
                                    }
                                >
                                    <span className="truncate">{label.name}</span>
                                </DropdownMenuCheckboxItem>
                            ))}
                        </DropdownMenuSubContent>
                    </DropdownMenuSub>
                )}

                {canEdit && (
                    <DropdownMenuItem
                        data-testid={`issue-menu-flag-${issue.key}`}
                        onSelect={() => onAction({ type: 'flag', flagged: !issue.is_flagged })}
                    >
                        {issue.is_flagged ? <FlagOff className={ICON} /> : <Flag className={ICON} />}
                        {t(issue.is_flagged ? 'agile.board.removeFlag' : 'agile.board.addFlag')}
                    </DropdownMenuItem>
                )}
                {canEdit && target.onEditSummary && (
                    <DropdownMenuItem onSelect={() => onAction({ type: 'editSummary' })}>
                        <Pencil className={ICON} />
                        {t('agile.board.editSummary')}
                    </DropdownMenuItem>
                )}

                {(canEdit || canAssign || canTransition || showSprints) && <DropdownMenuSeparator />}
                <DropdownMenuItem onSelect={() => onAction({ type: 'copyLink' })}>
                    <Link2 className={ICON} />
                    {t('agile.board.copyLink')}
                </DropdownMenuItem>
                <DropdownMenuItem onSelect={() => onAction({ type: 'copyKey' })}>
                    <Copy className={ICON} />
                    {t('agile.board.copyKey')}
                </DropdownMenuItem>

                {(showAdd || canCreate || issue.is_watching !== undefined) && <DropdownMenuSeparator />}
                {canLink && (
                    <DropdownMenuItem onSelect={() => detail('link')}>
                        <Link2 className={ICON} />
                        {t('issues.addLink')}
                    </DropdownMenuItem>
                )}
                {showAdd && (
                    <DropdownMenuSub>
                        <DropdownMenuSubTrigger>{t('issueMenu.add')}</DropdownMenuSubTrigger>
                        <DropdownMenuSubContent>
                            {target.canAddChild && (
                                <DropdownMenuItem onSelect={() => onAction({ type: 'addChild' })}>
                                    <Plus className={ICON} />
                                    {t('issues.addSubtask')}
                                </DropdownMenuItem>
                            )}
                            {canComment && (
                                <DropdownMenuItem onSelect={() => detail('comment')}>
                                    <MessageSquare className={ICON} />
                                    {t('issueMenu.comment')}
                                </DropdownMenuItem>
                            )}
                            {canWork && (
                                <DropdownMenuItem onSelect={() => detail('worklog')}>
                                    <Clock className={ICON} />
                                    {t('issues.logWorkTitle')}
                                </DropdownMenuItem>
                            )}
                            {canEdit && (
                                <DropdownMenuItem onSelect={() => detail('attachment')}>
                                    <Paperclip className={ICON} />
                                    {t('issues.uploadFile')}
                                </DropdownMenuItem>
                            )}
                            {canLink && (
                                <DropdownMenuItem
                                    data-testid={`issue-menu-weblink-${issue.key}`}
                                    onSelect={() => onAction({ type: 'webLink' })}
                                >
                                    <Globe className={ICON} />
                                    {t('issues.addWebLink')}
                                </DropdownMenuItem>
                            )}
                        </DropdownMenuSubContent>
                    </DropdownMenuSub>
                )}
                {canCreate && (
                    <DropdownMenuItem
                        data-testid={`issue-menu-clone-${issue.key}`}
                        onSelect={() => onAction({ type: 'clone' })}
                    >
                        <CopyPlus className={ICON} />
                        {t('issues.cloneIssue')}
                    </DropdownMenuItem>
                )}
                {issue.is_watching !== undefined && (
                    <DropdownMenuItem onSelect={() => onAction({ type: 'watch', watching: !issue.is_watching })}>
                        {issue.is_watching ? <EyeOff className={ICON} /> : <Eye className={ICON} />}
                        {t(issue.is_watching ? 'issues.unwatch' : 'issues.watch')}
                    </DropdownMenuItem>
                )}
                {issue.has_voted !== undefined && (
                    <DropdownMenuItem onSelect={() => onAction({ type: 'vote', voted: !issue.has_voted })}>
                        <ThumbsUp className={ICON} />
                        {t(issue.has_voted ? 'issues.unvote' : 'issues.vote')}
                    </DropdownMenuItem>
                )}

                {(canEdit || canDelete) && <DropdownMenuSeparator />}
                {canEdit && (
                    <DropdownMenuItem onSelect={() => onAction({ type: 'archive' })}>
                        <Archive className={ICON} />
                        {t('issues.archive')}
                    </DropdownMenuItem>
                )}
                {canDelete && (
                    <DropdownMenuItem
                        className="text-[var(--danger-fg)] focus:text-[var(--danger-fg)]"
                        data-testid={`issue-menu-delete-${issue.key}`}
                        onSelect={() => onAction({ type: 'delete' })}
                    >
                        <Trash2 className="h-4 w-4 shrink-0" />
                        {t('agile.board.deleteIssue')}
                    </DropdownMenuItem>
                )}
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
