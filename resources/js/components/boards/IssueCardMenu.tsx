import {
    ArrowDownToLine,
    ArrowUpToLine,
    Copy,
    Ellipsis,
    ExternalLink,
    Flag,
    FlagOff,
    Link2,
    PanelRightOpen,
    Pencil,
    Trash2,
    UserRound,
} from 'lucide-react';
import { useRef } from 'react';
import { PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import {
    DropdownMenu,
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
import type { AvailableTransitionDto, BoardIssueDto, BoardMetadata, BoardPermissions } from '@/types/board';

export type CardAction =
    | { type: 'open' }
    | { type: 'transition'; transition: AvailableTransitionDto }
    | { type: 'assign'; userId: number | null }
    | { type: 'priority'; priorityId: number }
    | { type: 'move'; where: 'top' | 'bottom' }
    | { type: 'copyLink' }
    | { type: 'copyKey' }
    | { type: 'flag'; flagged: boolean }
    | { type: 'editSummary' }
    | { type: 'rename'; summary: string }
    | { type: 'delete' };

export function IssueCardMenu({
    issue,
    metadata,
    permissions,
    currentUserId,
    open,
    onOpenChange,
    onAction,
}: {
    issue: BoardIssueDto;
    metadata: BoardMetadata;
    permissions: BoardPermissions;
    currentUserId: number | null;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    onAction: (action: CardAction) => void;
}) {
    const { t } = useTranslation();
    const skipFocusRestore = useRef(false);
    const transitions = issue.available_transitions.filter((tr) => tr.to_status_id !== issue.status_id);

    return (
        // Menu events bubble through the React tree into the draggable card; stop them here.
        <div
            role="presentation"
            onClick={(e) => e.stopPropagation()}
            onPointerDown={(e) => e.stopPropagation()}
            onKeyDown={(e) => e.stopPropagation()}
        >
            <DropdownMenu open={open} onOpenChange={onOpenChange}>
                <Tooltip>
                    <TooltipTrigger asChild>
                        <DropdownMenuTrigger asChild>
                            <button
                                type="button"
                                aria-label={t('agile.board.cardActions')}
                                data-testid={`board-card-menu-${issue.key}`}
                                className="flex h-6 w-6 items-center justify-center rounded text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] data-[state=open]:bg-[var(--accent-subtle)] data-[state=open]:text-[var(--accent-fg)] cursor-pointer"
                            >
                                <Ellipsis className="h-4 w-4" />
                            </button>
                        </DropdownMenuTrigger>
                    </TooltipTrigger>
                    <TooltipContent>{t('agile.board.cardActions')}</TooltipContent>
                </Tooltip>
                <DropdownMenuContent
                    align="start"
                    className="w-56"
                    onCloseAutoFocus={(e) => {
                        if (skipFocusRestore.current) e.preventDefault();
                        skipFocusRestore.current = false;
                    }}
                >
                    <DropdownMenuItem onSelect={() => onAction({ type: 'open' })}>
                        <PanelRightOpen className="h-4 w-4 text-[var(--text-muted)]" />
                        {t('agile.board.openIssue')}
                    </DropdownMenuItem>
                    <DropdownMenuItem asChild>
                        <a href={`/browse/${issue.key}`}>
                            <ExternalLink className="h-4 w-4 text-[var(--text-muted)]" />
                            {t('agile.board.openInNewTab')}
                        </a>
                    </DropdownMenuItem>
                    <DropdownMenuSeparator />

                    {permissions.canEdit && (
                        <>
                            <DropdownMenuItem
                                onSelect={() => onAction({ type: 'flag', flagged: !issue.is_flagged })}
                                data-testid={`board-card-flag-${issue.key}`}
                            >
                                {issue.is_flagged ? (
                                    <FlagOff className="h-4 w-4 text-[var(--text-muted)]" />
                                ) : (
                                    <Flag className="h-4 w-4 text-[var(--text-muted)]" />
                                )}
                                {issue.is_flagged ? t('agile.board.removeFlag') : t('agile.board.addFlag')}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                onSelect={() => {
                                    skipFocusRestore.current = true;
                                    onAction({ type: 'editSummary' });
                                }}
                            >
                                <Pencil className="h-4 w-4 text-[var(--text-muted)]" />
                                {t('agile.board.editSummary')}
                            </DropdownMenuItem>
                        </>
                    )}

                    {permissions.canTransition && (
                        <DropdownMenuSub>
                            <DropdownMenuSubTrigger>{t('agile.board.changeStatus')}</DropdownMenuSubTrigger>
                            <DropdownMenuSubContent>
                                {transitions.length === 0 ? (
                                    <DropdownMenuItem disabled>{t('agile.board.noTransitions')}</DropdownMenuItem>
                                ) : (
                                    transitions.map((tr) => (
                                        <DropdownMenuItem
                                            key={tr.id}
                                            disabled={!tr.allowed}
                                            title={tr.denial_reason ?? undefined}
                                            onSelect={() => onAction({ type: 'transition', transition: tr })}
                                        >
                                            {tr.name !== tr.to_status.name && (
                                                <span className="truncate">{tr.name}</span>
                                            )}
                                            <StatusBadge
                                                name={tr.to_status.name}
                                                category={tr.to_status.category}
                                                className="text-[10px]"
                                            />
                                        </DropdownMenuItem>
                                    ))
                                )}
                            </DropdownMenuSubContent>
                        </DropdownMenuSub>
                    )}

                    {permissions.canAssign && (
                        <DropdownMenuSub>
                            <DropdownMenuSubTrigger>{t('agile.board.assignee')}</DropdownMenuSubTrigger>
                            <DropdownMenuSubContent className="w-56">
                                {currentUserId !== null && issue.assignee_id !== currentUserId && (
                                    <>
                                        <DropdownMenuItem
                                            onSelect={() => onAction({ type: 'assign', userId: currentUserId })}
                                        >
                                            <UserRound className="h-4 w-4 text-[var(--text-muted)]" />
                                            {t('agile.board.assignToMe')}
                                        </DropdownMenuItem>
                                        <DropdownMenuSeparator />
                                    </>
                                )}
                                <DropdownMenuRadioGroup
                                    value={String(issue.assignee_id ?? 'none')}
                                    onValueChange={(v) =>
                                        onAction({ type: 'assign', userId: v === 'none' ? null : Number(v) })
                                    }
                                >
                                    <DropdownMenuRadioItem value="none">
                                        {t('agile.board.unassigned')}
                                    </DropdownMenuRadioItem>
                                    {metadata.users.map((u) => (
                                        <DropdownMenuRadioItem key={u.id} value={String(u.id)}>
                                            <span className="truncate">{u.name}</span>
                                        </DropdownMenuRadioItem>
                                    ))}
                                </DropdownMenuRadioGroup>
                            </DropdownMenuSubContent>
                        </DropdownMenuSub>
                    )}

                    {permissions.canEdit && (
                        <DropdownMenuSub>
                            <DropdownMenuSubTrigger>{t('agile.board.priority')}</DropdownMenuSubTrigger>
                            <DropdownMenuSubContent>
                                <DropdownMenuRadioGroup
                                    value={String(issue.priority_id)}
                                    onValueChange={(v) => onAction({ type: 'priority', priorityId: Number(v) })}
                                >
                                    {metadata.priorities.map((p) => (
                                        <DropdownMenuRadioItem key={p.id} value={String(p.id)}>
                                            <PriorityIcon slug={p.slug} color={p.color} size={14} />
                                            {p.name}
                                        </DropdownMenuRadioItem>
                                    ))}
                                </DropdownMenuRadioGroup>
                            </DropdownMenuSubContent>
                        </DropdownMenuSub>
                    )}

                    {permissions.canEdit && (
                        <>
                            <DropdownMenuSeparator />
                            <DropdownMenuItem onSelect={() => onAction({ type: 'move', where: 'top' })}>
                                <ArrowUpToLine className="h-4 w-4 text-[var(--text-muted)]" />
                                {t('agile.board.moveToTop')}
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={() => onAction({ type: 'move', where: 'bottom' })}>
                                <ArrowDownToLine className="h-4 w-4 text-[var(--text-muted)]" />
                                {t('agile.board.moveToBottom')}
                            </DropdownMenuItem>
                        </>
                    )}

                    <DropdownMenuSeparator />
                    <DropdownMenuItem onSelect={() => onAction({ type: 'copyLink' })}>
                        <Link2 className="h-4 w-4 text-[var(--text-muted)]" />
                        {t('agile.board.copyLink')}
                    </DropdownMenuItem>
                    <DropdownMenuItem onSelect={() => onAction({ type: 'copyKey' })}>
                        <Copy className="h-4 w-4 text-[var(--text-muted)]" />
                        {t('agile.board.copyKey')}
                    </DropdownMenuItem>
                    {permissions.canDelete && (
                        <>
                            <DropdownMenuSeparator />
                            <DropdownMenuItem
                                className="text-[var(--danger-fg)] focus:text-[var(--danger-fg)]"
                                onSelect={() => onAction({ type: 'delete' })}
                                data-testid={`board-card-delete-${issue.key}`}
                            >
                                <Trash2 className="h-4 w-4" />
                                {t('agile.board.deleteIssue')}
                            </DropdownMenuItem>
                        </>
                    )}
                </DropdownMenuContent>
            </DropdownMenu>
        </div>
    );
}
