import { useDroppable } from '@dnd-kit/core';
import { SortableContext, verticalListSortingStrategy } from '@dnd-kit/sortable';
import { Link } from '@inertiajs/react';
import {
    AlertCircle,
    ArrowLeft,
    ArrowRight,
    CalendarDays,
    ChevronDown,
    ChevronRight,
    ChevronsRightLeft,
    CornerDownLeft,
    Ellipsis,
    Gauge,
    LoaderCircle,
    PauseCircle,
    Pencil,
    Plus,
    Settings2,
    Trash2,
    UnfoldHorizontal,
    UserRound,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { Select, SelectContent, SelectItem, SelectTrigger } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { BoardColumnDto, BoardIssueDto, ExtendedBoardCardLayout } from '@/types/board';
import type { IssueTypeDto } from '@/types/issue';
import type { BoardScrollMode } from './boardView';
import { COLUMN_CARD_BATCH, LANE_CARD_BATCH, NextCardBatch, useCardBatches } from './cardBatches';
import { IssueCard, type IssueCardActions } from './IssueCard';

export type ColumnMenuAction = 'setLimit' | 'moveLeft' | 'moveRight' | 'delete';

function wipState(column: BoardColumnDto, count: number) {
    const exceedsMax = column.max_wip !== null && count > column.max_wip;
    const belowMin = column.min_wip !== null && count < column.min_wip;
    return { exceedsMax, belowMin };
}

const iconButton =
    'flex h-6 w-6 items-center justify-center rounded text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer';

export function BoardColumnHeader({
    column,
    columnsFingerprint,
    count,
    collapsed,
    index,
    columnCount,
    canAdminister,
    settingsHref,
    detached,
    onToggleCollapse,
    onMenuAction,
    onRename,
}: {
    column: BoardColumnDto;
    columnsFingerprint: string;
    count: number;
    collapsed: boolean;
    index: number;
    columnCount: number;
    canAdminister: boolean;
    settingsHref: string;
    detached: boolean;
    onToggleCollapse: () => void;
    onMenuAction: (action: ColumnMenuAction) => void;
    onRename: (name: string, snapshot: string) => void;
}) {
    const { t } = useTranslation();
    const [menuOpen, setMenuOpen] = useState(false);
    const [renaming, setRenaming] = useState(false);
    const [draftName, setDraftName] = useState(column.name);
    const renameRef = useRef<HTMLInputElement>(null);
    const renameSnapshot = useRef(columnsFingerprint);

    useEffect(() => {
        if (renaming) renameRef.current?.focus();
    }, [renaming]);

    const startRename = () => {
        renameSnapshot.current = columnsFingerprint;
        setDraftName(column.name);
        setRenaming(true);
    };
    const commitRename = () => {
        const next = draftName.trim();
        setRenaming(false);
        if (next && next !== column.name) onRename(next, renameSnapshot.current);
    };
    const { exceedsMax, belowMin } = wipState(column, count);
    const wipMessage = exceedsMax
        ? t('agile.board.wipMaxWarning', { max: column.max_wip ?? 0 })
        : belowMin
          ? t('agile.board.wipMinWarning', { min: column.min_wip ?? 0 })
          : null;

    const tone = exceedsMax
        ? 'bg-[var(--danger-bg)] text-[var(--danger-fg)]'
        : belowMin
          ? 'bg-[var(--warning-bg)] text-[var(--warning-fg)]'
          : 'bg-[var(--bg-surface)] text-[var(--text-secondary)]';
    const radius = detached ? 'rounded-md' : 'rounded-t-md';

    if (collapsed) {
        return (
            <Tooltip>
                <TooltipTrigger asChild>
                    <button
                        type="button"
                        onClick={onToggleCollapse}
                        data-testid={`board-column-header-${column.id}`}
                        className={`flex h-9 w-full items-center justify-center gap-1 pt-1 text-xs font-semibold hover:brightness-95 cursor-pointer ${radius} ${tone}`}
                    >
                        <UnfoldHorizontal className="h-3.5 w-3.5 shrink-0" />
                        <span className="sr-only">{column.name}</span>
                        <span data-testid={`column-count-${column.id}`}>{count}</span>
                    </button>
                </TooltipTrigger>
                <TooltipContent>{`${t('agile.board.expandColumn')}: ${column.name}`}</TooltipContent>
            </Tooltip>
        );
    }

    return (
        <div
            data-testid={`board-column-header-${column.id}`}
            className={`group/colhead flex h-9 items-center justify-between gap-2 px-3 pt-1 ${radius} ${tone}`}
        >
            <div className="flex min-w-0 flex-1 items-center gap-1.5 text-xs font-semibold">
                {renaming ? (
                    <input
                        ref={renameRef}
                        value={draftName}
                        maxLength={80}
                        aria-label={t('agile.board.renameColumn')}
                        data-testid={`column-rename-input-${column.id}`}
                        onChange={(e) => setDraftName(e.target.value)}
                        onFocus={(e) => e.currentTarget.select()}
                        onBlur={commitRename}
                        onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                                e.preventDefault();
                                commitRename();
                            } else if (e.key === 'Escape') {
                                e.preventDefault();
                                setRenaming(false);
                            }
                        }}
                        className="h-7 min-w-0 flex-1 rounded border-2 border-[var(--accent-primary)] bg-[var(--bg-canvas)] px-1.5 text-xs font-semibold text-[var(--text-primary)] outline-none"
                    />
                ) : canAdminister ? (
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <button
                                type="button"
                                onClick={startRename}
                                className="truncate rounded px-0.5 text-left hover:bg-[var(--bg-hover)] cursor-text"
                            >
                                <h3 className="truncate">{column.name}</h3>
                            </button>
                        </TooltipTrigger>
                        <TooltipContent>{t('agile.board.renameColumn')}</TooltipContent>
                    </Tooltip>
                ) : (
                    <h3 className="truncate" title={column.name}>
                        {column.name}
                    </h3>
                )}
                <span
                    className="shrink-0 font-normal opacity-80"
                    data-testid={`column-count-${column.id}`}
                    title={wipMessage ?? undefined}
                >
                    {count}
                    {column.max_wip !== null && <> / {column.max_wip}</>}
                </span>
                {wipMessage && (
                    <span data-testid={`column-wip-warning-${column.id}`} title={wipMessage}>
                        <AlertCircle className="h-3.5 w-3.5" />
                    </span>
                )}
            </div>

            <div
                className={`flex items-center gap-0.5 transition-opacity ${
                    menuOpen
                        ? 'opacity-100'
                        : 'opacity-0 group-hover/colhead:opacity-100 focus-within:opacity-100 pointer-coarse:opacity-100'
                }`}
            >
                <Tooltip>
                    <TooltipTrigger asChild>
                        <button
                            type="button"
                            aria-label={t('agile.board.collapseColumn')}
                            onClick={onToggleCollapse}
                            className={iconButton}
                        >
                            <ChevronsRightLeft className="h-3.5 w-3.5" />
                        </button>
                    </TooltipTrigger>
                    <TooltipContent>{t('agile.board.collapseColumn')}</TooltipContent>
                </Tooltip>
                {canAdminister && (
                    <DropdownMenu open={menuOpen} onOpenChange={setMenuOpen}>
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <DropdownMenuTrigger asChild>
                                    <button
                                        type="button"
                                        aria-label={t('agile.board.columnActions')}
                                        className={`${iconButton} data-[state=open]:bg-[var(--accent-subtle)] data-[state=open]:text-[var(--accent-fg)]`}
                                    >
                                        <Ellipsis className="h-4 w-4" />
                                    </button>
                                </DropdownMenuTrigger>
                            </TooltipTrigger>
                            <TooltipContent>{t('agile.board.columnActions')}</TooltipContent>
                        </Tooltip>
                        <DropdownMenuContent
                            align="end"
                            className="w-48"
                            onCloseAutoFocus={(e) => {
                                if (renaming) e.preventDefault();
                            }}
                        >
                            <DropdownMenuItem onSelect={startRename}>
                                <Pencil className="h-4 w-4 text-[var(--text-muted)]" />
                                {t('agile.board.renameColumn')}
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={() => onMenuAction('setLimit')}>
                                <Gauge className="h-4 w-4 text-[var(--text-muted)]" />
                                {t('agile.board.setLimit')}
                            </DropdownMenuItem>
                            <DropdownMenuSeparator />
                            <DropdownMenuItem disabled={index === 0} onSelect={() => onMenuAction('moveLeft')}>
                                <ArrowLeft className="h-4 w-4 text-[var(--text-muted)]" />
                                {t('agile.board.moveLeft')}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                disabled={index === columnCount - 1}
                                onSelect={() => onMenuAction('moveRight')}
                            >
                                <ArrowRight className="h-4 w-4 text-[var(--text-muted)]" />
                                {t('agile.board.moveRight')}
                            </DropdownMenuItem>
                            <DropdownMenuSeparator />
                            <DropdownMenuItem asChild>
                                <Link href={settingsHref}>
                                    <Settings2 className="h-4 w-4 text-[var(--text-muted)]" />
                                    {t('agile.board.configureColumns')}
                                </Link>
                            </DropdownMenuItem>
                            <DropdownMenuSeparator />
                            <DropdownMenuItem
                                disabled={columnCount <= 1}
                                onSelect={() => onMenuAction('delete')}
                                className="text-[var(--danger-fg)] focus:text-[var(--danger-fg)]"
                                data-testid={`column-delete-${column.id}`}
                            >
                                <Trash2 className="h-4 w-4" />
                                {t('agile.board.deleteColumn')}
                            </DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenu>
                )}
            </div>
        </div>
    );
}

export interface ColumnCreateConfig {
    issueTypes: IssueTypeDto[];
    defaultTypeId: number | null;
    assignees?: { id: number; name: string }[];
    onCreate: (
        column: BoardColumnDto,
        fields: { summary: string; issue_type_id: number; due_date?: string; assignee_id?: number },
        onCreated: () => void,
    ) => Promise<void>;
}

export function BoardColumn({
    column,
    droppableId,
    sortableIdPrefix,
    issues,
    totalColumnCount,
    cardLayout,
    scrollMode = 'board',
    canDrag,
    collapsed,
    detached,
    onSelectIssue,
    cardActions,
    create,
}: {
    column: BoardColumnDto;
    droppableId: string;
    sortableIdPrefix?: string;
    issues: BoardIssueDto[];
    totalColumnCount: number;
    cardLayout: ExtendedBoardCardLayout;
    scrollMode?: BoardScrollMode;
    canDrag: boolean;
    collapsed: boolean;
    detached: boolean;
    onSelectIssue: (issue: BoardIssueDto) => void;
    cardActions?: IssueCardActions;
    create?: ColumnCreateConfig;
}) {
    const { t } = useTranslation();
    const [onHoldExpanded, setOnHoldExpanded] = useState(true);
    const activeIssues = issues.filter((i) => !i.is_on_hold);
    const onHoldIssues = issues.filter((i) => i.is_on_hold);
    const batch = detached ? LANE_CARD_BATCH : COLUMN_CARD_BATCH;
    const activeCards = useCardBatches(activeIssues, batch);
    const onHoldCards = useCardBatches(onHoldIssues, batch);

    const { setNodeRef, isOver } = useDroppable({
        id: droppableId,
        data: {
            type: 'column',
            column,
        },
    });

    const { exceedsMax } = wipState(column, totalColumnCount);
    const tone = isOver
        ? 'bg-[var(--accent-subtle)] ring-2 ring-inset ring-[var(--accent-primary)]/40'
        : exceedsMax
          ? 'bg-[var(--danger-bg)]/60'
          : 'bg-[var(--bg-surface)]';
    const sortableIdFor = (i: BoardIssueDto) =>
        sortableIdPrefix ? `${sortableIdPrefix}::issue-${i.id}` : `issue-${i.id}`;

    return (
        <div
            data-testid={`board-column-${column.id}`}
            className={`group/col flex min-w-0 flex-col self-start px-1.5 pt-0.5 pb-1.5 transition-colors ${detached ? 'rounded-md' : 'rounded-b-md'} ${
                scrollMode === 'column' ? 'min-h-0 max-h-full overflow-hidden' : ''
            } ${tone}`}
        >
            <SortableContext
                items={[...activeCards.shown, ...onHoldCards.shown].map(sortableIdFor)}
                strategy={verticalListSortingStrategy}
            >
                <div
                    ref={setNodeRef}
                    className={`flex flex-1 flex-col ${collapsed ? 'min-h-24 items-center' : 'min-h-16'} ${
                        scrollMode === 'column'
                            ? detached
                                ? 'min-h-0 max-h-96 overflow-y-auto pr-0.5'
                                : 'min-h-0 max-h-[calc(100vh-17rem)] overflow-y-auto pr-0.5'
                            : ''
                    }`}
                    style={{ gap: 'calc(var(--density-gap) * 0.75)' }}
                >
                    {collapsed && !detached && (
                        <span className="pt-1 text-xs font-semibold whitespace-nowrap text-[var(--text-secondary)] [writing-mode:vertical-rl]">
                            {column.name}
                        </span>
                    )}
                    {!collapsed &&
                        activeCards.shown.map((issue) => (
                            <IssueCard
                                key={sortableIdFor(issue)}
                                sortableId={sortableIdFor(issue)}
                                issue={issue}
                                layout={cardLayout}
                                disabled={!canDrag}
                                onSelect={onSelectIssue}
                                actions={cardActions}
                            />
                        ))}
                    {!collapsed && activeCards.hasMore && (
                        <NextCardBatch limit={activeCards.limit} onReach={activeCards.showMore} />
                    )}
                    {!collapsed && onHoldIssues.length > 0 && (
                        <div
                            data-testid={`board-column-on-hold-${column.id}`}
                            className="mt-1 rounded-md border border-amber-500/30 bg-amber-500/5 p-1.5 space-y-1.5"
                        >
                            <button
                                type="button"
                                onClick={() => setOnHoldExpanded((v) => !v)}
                                className="flex w-full items-center justify-between text-[11px] font-semibold text-amber-700 dark:text-amber-300 cursor-pointer"
                            >
                                <span className="inline-flex items-center gap-1">
                                    {onHoldExpanded ? (
                                        <ChevronDown className="h-3 w-3" />
                                    ) : (
                                        <ChevronRight className="h-3 w-3" />
                                    )}
                                    <PauseCircle className="h-3 w-3" />
                                    {t('powerUx.onHold')} ({onHoldIssues.length})
                                </span>
                            </button>
                            {onHoldExpanded && (
                                <div className="flex flex-col gap-1.5">
                                    {onHoldCards.shown.map((issue) => (
                                        <IssueCard
                                            key={sortableIdFor(issue)}
                                            sortableId={sortableIdFor(issue)}
                                            issue={issue}
                                            layout={cardLayout}
                                            disabled={!canDrag}
                                            onSelect={onSelectIssue}
                                            actions={cardActions}
                                        />
                                    ))}
                                    {onHoldCards.hasMore && (
                                        <NextCardBatch limit={onHoldCards.limit} onReach={onHoldCards.showMore} />
                                    )}
                                </div>
                            )}
                        </div>
                    )}
                    {!collapsed && create && column.status_ids.length > 0 && (
                        <ColumnQuickCreate column={column} config={create} />
                    )}
                </div>
            </SortableContext>
        </div>
    );
}

function ColumnQuickCreate({ column, config }: { column: BoardColumnDto; config: ColumnCreateConfig }) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [summary, setSummary] = useState('');
    const [typeId, setTypeId] = useState<number | null>(config.defaultTypeId);
    const [submitting, setSubmitting] = useState(false);
    const [dueDate, setDueDate] = useState('');
    const [assignee, setAssignee] = useState('default');
    const [assigneeOpen, setAssigneeOpen] = useState(false);
    const [assigneeSearch, setAssigneeSearch] = useState('');
    const dateRef = useRef<HTMLInputElement>(null);
    const assigneeSearchRef = useRef<HTMLInputElement>(null);
    const assigneeOptions = [
        { value: 'default', name: t('agile.components.projectDefault') },
        ...(config.assignees ?? []).map(({ id, name }) => ({ value: String(id), name })),
    ];
    const matches = assigneeOptions.filter(({ name }) =>
        name.toLocaleLowerCase().includes(assigneeSearch.trim().toLocaleLowerCase()),
    );
    const inputRef = useRef<HTMLTextAreaElement>(null);
    const selectedType = config.issueTypes.find((it) => it.id === typeId) ?? config.issueTypes[0];

    // The textarea is disabled while submitting, so focus can only be restored after re-render.
    useEffect(() => {
        if (open && !submitting) inputRef.current?.focus();
    }, [open, submitting]);

    const close = () => {
        setOpen(false);
        setSummary('');
        setDueDate('');
        setAssignee('default');
    };

    const submit = async () => {
        const text = summary.trim();
        if (!text || !selectedType || submitting) return;
        setSubmitting(true);
        try {
            await config.onCreate(
                column,
                {
                    summary: text,
                    issue_type_id: selectedType.id,
                    ...(dueDate ? { due_date: dueDate } : {}),
                    ...(assignee !== 'default' ? { assignee_id: Number(assignee) } : {}),
                },
                () => {
                    setSummary('');
                    setDueDate('');
                    setAssignee('default');
                },
            );
        } finally {
            setSubmitting(false);
        }
    };

    if (!open) {
        return (
            <Tooltip>
                <TooltipTrigger asChild>
                    <button
                        type="button"
                        onClick={() => setOpen(true)}
                        data-testid={`column-create-${column.id}`}
                        aria-label={t('agile.board.createInColumn')}
                        className="flex h-7 w-full shrink-0 cursor-pointer items-center justify-center rounded-md border border-dashed border-[var(--border-default)] text-[var(--text-secondary)] transition-colors group-hover/col:border-solid hover:bg-[var(--bg-hover)] focus-visible:border-solid focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                    >
                        <Plus aria-hidden="true" className="size-3.5" />
                    </button>
                </TooltipTrigger>
                <TooltipContent>{t('agile.board.createInColumn')}</TooltipContent>
            </Tooltip>
        );
    }

    return (
        <div
            onKeyDown={(e) => {
                if (e.key === 'Escape' && !submitting && !e.defaultPrevented) close();
            }}
            className="relative rounded-lg border-2 border-[var(--accent-primary)] bg-[var(--bg-elevated)] p-2 shadow-[var(--shadow-card)]"
        >
            {submitting && (
                <span role="status" className="absolute top-2 right-2 text-[var(--text-secondary)]">
                    <LoaderCircle aria-hidden="true" className="size-4 motion-safe:animate-spin" />
                    <span className="sr-only">{t('common.loading')}</span>
                </span>
            )}
            <textarea
                ref={inputRef}
                value={summary}
                rows={2}
                maxLength={500}
                disabled={submitting}
                placeholder={t('agile.backlog.quickCreatePlaceholder')}
                onChange={(e) => setSummary(e.target.value)}
                onKeyDown={(e) => {
                    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
                    if (e.key === 'Enter' && !e.shiftKey) {
                        e.preventDefault();
                        void submit();
                    } else if (e.key === 'Escape') {
                        e.preventDefault();
                        close();
                    }
                }}
                data-testid={`column-create-input-${column.id}`}
                className="w-full resize-none bg-transparent pr-6 text-sm text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
            />
            <div className="mt-1 flex items-center gap-1">
                <Select
                    disabled={submitting}
                    value={selectedType ? String(selectedType.id) : ''}
                    onValueChange={(v) => setTypeId(Number(v))}
                >
                    <SelectTrigger
                        aria-label={`${t('agile.board.filterWorkType')}: ${selectedType?.name ?? ''}`}
                        className="h-7 w-auto gap-1.5 border-none px-1.5 text-xs shadow-none hover:bg-[var(--bg-hover)]"
                    >
                        {selectedType && (
                            <span className="flex items-center gap-1.5">
                                <IssueTypeIcon
                                    slug={selectedType.slug}
                                    icon={selectedType.icon}
                                    color={selectedType.color}
                                    size={14}
                                />
                            </span>
                        )}
                    </SelectTrigger>
                    <SelectContent>
                        {config.issueTypes.map((it) => (
                            <SelectItem key={it.id} value={String(it.id)}>
                                <span className="flex items-center gap-1.5">
                                    <IssueTypeIcon slug={it.slug} icon={it.icon} color={it.color} size={14} />
                                    {it.name}
                                </span>
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
                <span className="relative inline-flex">
                    <input
                        ref={dateRef}
                        type="date"
                        aria-label={t('issues.dueDate')}
                        tabIndex={-1}
                        value={dueDate}
                        onChange={(e) => setDueDate(e.target.value)}
                        disabled={submitting}
                        className="absolute inset-0 w-full opacity-0"
                    />
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <button
                                type="button"
                                aria-label={t('issues.dueDate')}
                                className={`${iconButton} relative`}
                                disabled={submitting}
                                onClick={() => {
                                    const input = dateRef.current;
                                    if (!input) return;
                                    if (typeof input.showPicker === 'function') input.showPicker();
                                    else input.focus();
                                }}
                            >
                                <CalendarDays
                                    aria-hidden="true"
                                    className={dueDate ? 'size-4 text-[var(--accent-fg)]' : 'size-4'}
                                />
                            </button>
                        </TooltipTrigger>
                        <TooltipContent>
                            {t('issues.dueDate')}
                            {dueDate ? `: ${dueDate}` : ''}
                        </TooltipContent>
                    </Tooltip>
                </span>
                {!!config.assignees?.length && (
                    <Popover
                        open={assigneeOpen}
                        onOpenChange={(next) => {
                            setAssigneeOpen(next);
                            if (!next) setAssigneeSearch('');
                        }}
                    >
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <PopoverTrigger asChild>
                                    <button
                                        type="button"
                                        aria-label={t('issues.assignee')}
                                        className={iconButton}
                                        disabled={submitting}
                                    >
                                        <UserRound
                                            aria-hidden="true"
                                            className={
                                                assignee !== 'default' ? 'size-4 text-[var(--accent-fg)]' : 'size-4'
                                            }
                                        />
                                    </button>
                                </PopoverTrigger>
                            </TooltipTrigger>
                            <TooltipContent>{`${t('issues.assignee')}: ${assigneeOptions.find(({ value }) => value === assignee)?.name ?? ''}`}</TooltipContent>
                        </Tooltip>
                        <PopoverContent
                            aria-label={t('issues.assignee')}
                            align="start"
                            className="w-56 p-2"
                            onOpenAutoFocus={(e) => {
                                e.preventDefault();
                                assigneeSearchRef.current?.focus();
                            }}
                            onKeyDown={(e) => e.stopPropagation()}
                        >
                            <input
                                ref={assigneeSearchRef}
                                type="search"
                                aria-label={`${t('common.search')}: ${t('issues.assignee')}`}
                                placeholder={t('common.search')}
                                value={assigneeSearch}
                                onChange={(e) => setAssigneeSearch(e.target.value)}
                                className="mb-1 w-full rounded-md border border-[var(--border-default)] bg-transparent px-2 py-1 text-sm"
                            />
                            <div className="max-h-48 overflow-y-auto">
                                {matches.map(({ value, name }) => (
                                    <button
                                        key={value}
                                        type="button"
                                        aria-pressed={value === assignee}
                                        className="block w-full rounded px-2 py-1 text-left text-sm hover:bg-[var(--bg-hover)] aria-pressed:bg-[var(--accent-subtle)]"
                                        onClick={() => {
                                            setAssignee(value);
                                            setAssigneeOpen(false);
                                            setAssigneeSearch('');
                                        }}
                                    >
                                        {name}
                                    </button>
                                ))}
                                {!matches.length && (
                                    <p className="px-2 py-1 text-xs text-[var(--text-muted)]">
                                        {t('common.noResults')}
                                    </p>
                                )}
                            </div>
                        </PopoverContent>
                    </Popover>
                )}
                <Tooltip>
                    <TooltipTrigger asChild>
                        <span className="ml-auto inline-flex">
                            <button
                                type="button"
                                aria-label={t('agile.board.createInColumn')}
                                className={`${iconButton} disabled:cursor-default disabled:opacity-40`}
                                disabled={!summary.trim() || !selectedType || submitting}
                                onClick={() => void submit()}
                            >
                                <CornerDownLeft aria-hidden="true" className="size-4" />
                            </button>
                        </span>
                    </TooltipTrigger>
                    <TooltipContent>{t('agile.board.createInColumnHint')}</TooltipContent>
                </Tooltip>
            </div>
        </div>
    );
}
