import { Link } from '@inertiajs/react';
import {
    ArrowDown,
    ArrowUp,
    Bot,
    Check,
    FileText,
    Flag,
    GitBranch,
    Link2,
    MessageSquare,
    RotateCcw,
    Search,
    SlidersHorizontal,
    UserRound,
} from 'lucide-react';
import { type MouseEvent, useEffect, useMemo, useState } from 'react';
import { initials } from '@/components/boards/boardView';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger } from '@/components/ui/select';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { UserSummary } from '@/types/auth';
import type { IssueMetadata, IssuePermissions, IssueSummaryDto } from '@/types/issue';

export type ChildColumnId =
    | 'issue_type'
    | 'key'
    | 'summary'
    | 'priority'
    | 'assignee'
    | 'status'
    | 'sigma_progress'
    | 'sigma_remaining'
    | 'sigma_original'
    | 'sigma_time_spent'
    | 'comments'
    | 'components'
    | 'confluence'
    | 'created'
    | 'creator'
    | 'development'
    | 'rank'
    | 'agent_sessions'
    | 'description'
    | 'due_date'
    | 'fix_versions'
    | 'flagged'
    | 'linked_issues'
    | 'labels'
    | 'sprint'
    | 'story_points'
    | 'updated';

export interface ChildColumnDef {
    id: ChildColumnId;
    labelKey: TranslationKey;
    group: 'default' | 'extra';
    sortable?: boolean;
    align?: 'left' | 'center' | 'right';
}

export const MAX_CHILD_COLUMNS = 7;

export const DEFAULT_CHILD_COLUMNS: ChildColumnId[] = [
    'issue_type',
    'key',
    'summary',
    'priority',
    'assignee',
    'status',
];

export const CHILD_ISSUE_COLUMNS: readonly ChildColumnDef[] = [
    { id: 'issue_type', labelKey: 'issues.childTableColIssueType', group: 'default', align: 'center' },
    { id: 'key', labelKey: 'issues.childTableColKey', group: 'default', sortable: true },
    { id: 'summary', labelKey: 'issues.childTableColSummary', group: 'default', sortable: true },
    { id: 'priority', labelKey: 'issues.childTableColPriority', group: 'default', sortable: true, align: 'center' },
    { id: 'assignee', labelKey: 'issues.childTableColAssignee', group: 'default', sortable: true, align: 'center' },
    { id: 'status', labelKey: 'issues.childTableColStatus', group: 'default', sortable: true, align: 'right' },
    { id: 'sigma_progress', labelKey: 'issues.childTableColSigmaProgress', group: 'extra', sortable: true },
    {
        id: 'sigma_remaining',
        labelKey: 'issues.childTableColSigmaRemaining',
        group: 'extra',
        sortable: true,
        align: 'right',
    },
    {
        id: 'sigma_original',
        labelKey: 'issues.childTableColSigmaOriginal',
        group: 'extra',
        sortable: true,
        align: 'right',
    },
    {
        id: 'sigma_time_spent',
        labelKey: 'issues.childTableColSigmaTimeSpent',
        group: 'extra',
        sortable: true,
        align: 'right',
    },
    { id: 'comments', labelKey: 'issues.childTableColComments', group: 'extra', sortable: true, align: 'right' },
    { id: 'components', labelKey: 'issues.childTableColComponents', group: 'extra' },
    { id: 'confluence', labelKey: 'issues.childTableColConfluence', group: 'extra', sortable: true, align: 'right' },
    { id: 'created', labelKey: 'issues.childTableColCreated', group: 'extra', sortable: true },
    { id: 'creator', labelKey: 'issues.childTableColCreator', group: 'extra', sortable: true, align: 'center' },
    {
        id: 'development',
        labelKey: 'issues.childTableColDevelopment',
        group: 'extra',
        sortable: true,
        align: 'right',
    },
    { id: 'rank', labelKey: 'issues.childTableColRank', group: 'extra', sortable: true },
    {
        id: 'agent_sessions',
        labelKey: 'issues.childTableColAgentSessions',
        group: 'extra',
        sortable: true,
        align: 'right',
    },
    { id: 'description', labelKey: 'issues.childTableColDescription', group: 'extra' },
    { id: 'due_date', labelKey: 'issues.childTableColDueDate', group: 'extra', sortable: true },
    { id: 'fix_versions', labelKey: 'issues.childTableColFixVersions', group: 'extra' },
    { id: 'flagged', labelKey: 'issues.childTableColFlagged', group: 'extra', sortable: true, align: 'center' },
    {
        id: 'linked_issues',
        labelKey: 'issues.childTableColLinkedIssues',
        group: 'extra',
        sortable: true,
        align: 'right',
    },
    { id: 'labels', labelKey: 'issues.childTableColLabels', group: 'extra' },
    { id: 'sprint', labelKey: 'issues.childTableColSprint', group: 'extra', sortable: true },
    {
        id: 'story_points',
        labelKey: 'issues.childTableColStoryPoints',
        group: 'extra',
        sortable: true,
        align: 'right',
    },
    { id: 'updated', labelKey: 'issues.childTableColUpdated', group: 'extra', sortable: true },
];

const VALID_COLUMN_IDS = new Set<string>(CHILD_ISSUE_COLUMNS.map((c) => c.id));
const COLUMN_ORDER = new Map<ChildColumnId, number>(CHILD_ISSUE_COLUMNS.map((c, idx) => [c.id, idx]));
const STORAGE_KEY = 'compasify:child-issues-columns:v1';

export function normalizeChildColumns(raw: unknown): ChildColumnId[] {
    if (!Array.isArray(raw)) return [...DEFAULT_CHILD_COLUMNS];
    const unique: ChildColumnId[] = [];
    for (const item of raw) {
        if (typeof item === 'string' && VALID_COLUMN_IDS.has(item)) {
            const id = item as ChildColumnId;
            if (!unique.includes(id)) unique.push(id);
        }
        if (unique.length >= MAX_CHILD_COLUMNS) break;
    }
    if (unique.length === 0) return [...DEFAULT_CHILD_COLUMNS];
    return unique.sort((a, b) => (COLUMN_ORDER.get(a) ?? 99) - (COLUMN_ORDER.get(b) ?? 99));
}

export function toggleChildColumn(current: readonly ChildColumnId[], id: ChildColumnId): ChildColumnId[] {
    if (current.includes(id)) {
        if (current.length <= 1) return [...current];
        return current.filter((c) => c !== id);
    }
    if (current.length >= MAX_CHILD_COLUMNS) return [...current];
    return [...current, id].sort((a, b) => (COLUMN_ORDER.get(a) ?? 99) - (COLUMN_ORDER.get(b) ?? 99));
}

export function formatDurationMinutes(minutes: number | null | undefined): string {
    if (!minutes || minutes <= 0) return '—';
    const d = Math.floor(minutes / 480);
    const h = Math.floor((minutes % 480) / 60);
    const m = minutes % 60;
    const parts: string[] = [];
    if (d) parts.push(`${d}d`);
    if (h) parts.push(`${h}h`);
    if (m) parts.push(`${m}m`);
    return parts.join(' ') || '0m';
}

function formatShortDate(value: string | null | undefined, locale: string): string {
    if (!value) return '—';
    const d = new Date(value);
    if (Number.isNaN(d.getTime())) return value;
    return new Intl.DateTimeFormat(locale === 'vi' ? 'vi-VN' : 'en-US', {
        day: '2-digit',
        month: 'short',
        year: 'numeric',
    }).format(d);
}

function isPastDue(dueDate: string | null | undefined, statusCategory: string): boolean {
    if (!dueDate || statusCategory === 'done') return false;
    const due = new Date(`${dueDate}T23:59:59`);
    return !Number.isNaN(due.getTime()) && due.getTime() < Date.now();
}

function sortValue(child: IssueSummaryDto, col: ChildColumnId): string | number {
    switch (col) {
        case 'key':
            return child.key;
        case 'summary':
            return child.summary.toLowerCase();
        case 'priority':
            return child.priority.rank;
        case 'assignee':
            return child.assignee?.name.toLowerCase() ?? '\uffff';
        case 'status':
            return child.status.name.toLowerCase();
        case 'sigma_progress':
            return child.sigma_progress_pct ?? -1;
        case 'sigma_remaining':
            return child.sigma_remaining_estimate_minutes ?? child.remaining_estimate_minutes ?? 0;
        case 'sigma_original':
            return child.sigma_original_estimate_minutes ?? child.original_estimate_minutes ?? 0;
        case 'sigma_time_spent':
            return child.sigma_time_spent_minutes ?? child.time_spent_minutes ?? 0;
        case 'comments':
            return child.comments_count ?? 0;
        case 'confluence':
            return child.confluence_count ?? 0;
        case 'created':
            return child.created_at ?? '';
        case 'creator':
            return child.reporter?.name.toLowerCase() ?? '\uffff';
        case 'development':
            return child.dev_links_count ?? 0;
        case 'rank':
            return child.rank ?? '';
        case 'agent_sessions':
            return child.agent_sessions_count ?? 0;
        case 'due_date':
            return child.due_date ?? '\uffff';
        case 'flagged':
            return child.is_flagged ? 1 : 0;
        case 'linked_issues':
            return child.linked_issues_count ?? 0;
        case 'sprint':
            return child.sprint?.name.toLowerCase() ?? '\uffff';
        case 'story_points':
            return child.story_points ?? -1;
        case 'updated':
            return child.updated_at;
        default:
            return '';
    }
}

export function useChildTableColumns(): {
    visibleColumns: ChildColumnId[];
    toggle: (id: ChildColumnId) => void;
    reset: () => void;
    isDefault: boolean;
} {
    const [visibleColumns, setVisibleColumns] = useState<ChildColumnId[]>(() => {
        if (typeof window === 'undefined') return [...DEFAULT_CHILD_COLUMNS];
        try {
            const saved = window.localStorage.getItem(STORAGE_KEY);
            if (!saved) return [...DEFAULT_CHILD_COLUMNS];
            return normalizeChildColumns(JSON.parse(saved));
        } catch {
            return [...DEFAULT_CHILD_COLUMNS];
        }
    });

    useEffect(() => {
        if (typeof window === 'undefined') return;
        try {
            window.localStorage.setItem(STORAGE_KEY, JSON.stringify(visibleColumns));
        } catch {
            // ignore storage quota errors
        }
    }, [visibleColumns]);

    const toggle = (id: ChildColumnId) => setVisibleColumns((prev) => toggleChildColumn(prev, id));
    const reset = () => setVisibleColumns([...DEFAULT_CHILD_COLUMNS]);
    const isDefault =
        visibleColumns.length === DEFAULT_CHILD_COLUMNS.length &&
        visibleColumns.every((id, idx) => id === DEFAULT_CHILD_COLUMNS[idx]);

    return { visibleColumns, toggle, reset, isDefault };
}

export function ChildIssuesColumnPicker({
    visibleColumns,
    onToggle,
    onReset,
    isDefault,
}: {
    visibleColumns: readonly ChildColumnId[];
    onToggle: (id: ChildColumnId) => void;
    onReset: () => void;
    isDefault: boolean;
}) {
    const { t } = useTranslation();
    const [query, setQuery] = useState('');
    const atLimit = visibleColumns.length >= MAX_CHILD_COLUMNS;
    const normalizedQuery = query.trim().toLowerCase();

    const matches = (col: ChildColumnDef) => {
        if (!normalizedQuery) return true;
        return t(col.labelKey).toLowerCase().includes(normalizedQuery) || col.id.includes(normalizedQuery);
    };

    const defaultCols = CHILD_ISSUE_COLUMNS.filter((c) => c.group === 'default' && matches(c));
    const extraCols = CHILD_ISSUE_COLUMNS.filter((c) => c.group === 'extra' && matches(c));

    const renderOption = (col: ChildColumnDef) => {
        const checked = visibleColumns.includes(col.id);
        const disabled = (!checked && atLimit) || (checked && visibleColumns.length <= 1);
        return (
            <label
                key={col.id}
                data-testid={`child-col-option-${col.id}`}
                className={`flex items-center gap-2 rounded px-2 py-1.5 text-xs select-none ${
                    disabled
                        ? 'cursor-not-allowed text-[var(--text-muted)] opacity-55'
                        : 'cursor-pointer text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                }`}
            >
                <Checkbox
                    checked={checked}
                    disabled={disabled}
                    onCheckedChange={() => onToggle(col.id)}
                    aria-label={t(col.labelKey)}
                />
                <span className="min-w-0 flex-1 truncate">{t(col.labelKey)}</span>
            </label>
        );
    };

    return (
        <TooltipProvider>
            <Popover onOpenChange={(open) => !open && setQuery('')}>
                <Tooltip>
                    <TooltipTrigger asChild>
                        <PopoverTrigger asChild>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                data-testid="child-issues-columns-btn"
                                aria-label={t('issues.childTableColumns')}
                                className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)] print:hidden"
                            >
                                <SlidersHorizontal className="h-3.5 w-3.5" />
                            </Button>
                        </PopoverTrigger>
                    </TooltipTrigger>
                    <TooltipContent>{t('issues.childTableColumns')}</TooltipContent>
                </Tooltip>
                <PopoverContent align="end" className="w-64 p-2" data-testid="child-issues-columns-popover">
                    <div className="relative mb-2">
                        <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                        <Input
                            value={query}
                            onChange={(e) => setQuery(e.target.value)}
                            placeholder={t('issues.childTableSearchColumns')}
                            data-testid="child-issues-columns-search"
                            className="h-8 pl-8 text-xs"
                        />
                    </div>

                    <div className="max-h-72 overflow-y-auto pr-0.5">
                        {defaultCols.length === 0 && extraCols.length === 0 ? (
                            <p className="px-2 py-4 text-center text-xs text-[var(--text-muted)]">
                                {t('issues.childTableNoColumns')}
                            </p>
                        ) : (
                            <>
                                {defaultCols.length > 0 && (
                                    <div className="space-y-0.5">{defaultCols.map(renderOption)}</div>
                                )}
                                {defaultCols.length > 0 && extraCols.length > 0 && (
                                    <div className="my-1.5 border-t border-[var(--border-subtle)]" />
                                )}
                                {extraCols.length > 0 && (
                                    <div className="space-y-0.5">{extraCols.map(renderOption)}</div>
                                )}
                            </>
                        )}
                    </div>

                    <div className="mt-2 flex items-center justify-between border-t border-[var(--border-subtle)] pt-2 text-[11px] text-[var(--text-muted)]">
                        <span data-testid="child-issues-columns-count">
                            {t('issues.childTableMaxColumns', {
                                count: visibleColumns.length,
                                max: MAX_CHILD_COLUMNS,
                            })}
                        </span>
                        {!isDefault && (
                            <button
                                type="button"
                                onClick={onReset}
                                data-testid="child-issues-columns-reset"
                                className="inline-flex cursor-pointer items-center gap-1 text-[var(--accent-fg)] hover:underline"
                            >
                                <RotateCcw className="h-3 w-3" />
                                <span>{t('issues.childTableResetColumns')}</span>
                            </button>
                        )}
                    </div>
                </PopoverContent>
            </Popover>
        </TooltipProvider>
    );
}

function PillList({ items }: { items: { id: number; name: string; color?: string | null }[] }) {
    if (items.length === 0) return <span className="text-[var(--text-muted)]">—</span>;
    const shown = items.slice(0, 2);
    const extra = items.length - shown.length;
    return (
        <div className="flex flex-wrap items-center gap-1">
            {shown.map((item) => (
                <Badge
                    key={item.id}
                    variant="outline"
                    className="h-4 max-w-[96px] truncate px-1.5 text-[10px] font-normal"
                    title={item.name}
                >
                    {item.name}
                </Badge>
            ))}
            {extra > 0 && (
                <span
                    className="text-[10px] font-medium text-[var(--text-muted)]"
                    title={items.map((i) => i.name).join(', ')}
                >
                    +{extra}
                </span>
            )}
        </div>
    );
}

export function ChildIssuesTable({
    items,
    visibleColumns,
    initialVisibleCount = 5,
    showAll,
    onToggleShowAll,
    isEpic,
    metadata,
    permissions,
    updatingChildId,
    onSelectChild,
    onPatchChild,
}: {
    items: IssueSummaryDto[];
    visibleColumns: readonly ChildColumnId[];
    initialVisibleCount?: number;
    showAll: boolean;
    onToggleShowAll: () => void;
    isEpic: boolean;
    metadata: IssueMetadata;
    permissions: IssuePermissions;
    updatingChildId: number | null;
    onSelectChild: (event: MouseEvent<Element>, child: IssueSummaryDto) => void;
    onPatchChild: (child: IssueSummaryDto, payload: Record<string, unknown>) => void;
}) {
    const { t, locale } = useTranslation();
    const [sortCol, setSortCol] = useState<ChildColumnId | null>(null);
    const [sortDir, setSortDir] = useState<'asc' | 'desc'>('asc');

    const activeColumns = useMemo(
        () =>
            visibleColumns
                .map((id) => CHILD_ISSUE_COLUMNS.find((c) => c.id === id))
                .filter((c): c is ChildColumnDef => Boolean(c)),
        [visibleColumns],
    );

    const sortedItems = useMemo(() => {
        if (!sortCol) return items;
        const copy = [...items];
        copy.sort((a, b) => {
            const av = sortValue(a, sortCol);
            const bv = sortValue(b, sortCol);
            const cmp =
                typeof av === 'number' && typeof bv === 'number'
                    ? av - bv
                    : String(av).localeCompare(String(bv), undefined, { numeric: true });
            return sortDir === 'asc' ? cmp : -cmp;
        });
        return copy;
    }, [items, sortCol, sortDir]);

    const hasMore = sortedItems.length > initialVisibleCount;
    const visibleRows = hasMore && !showAll ? sortedItems.slice(0, initialVisibleCount) : sortedItems;

    const handleHeaderClick = (col: ChildColumnDef) => {
        if (!col.sortable) return;
        if (sortCol !== col.id) {
            setSortCol(col.id);
            setSortDir('asc');
        } else if (sortDir === 'asc') {
            setSortDir('desc');
        } else {
            setSortCol(null);
        }
    };

    const renderAssigneeCell = (child: IssueSummaryDto) => {
        const label = child.assignee ? child.assignee.name : t('globalCreate.unassigned');
        const avatarNode = child.assignee ? (
            <Avatar className="size-5">
                {child.assignee.avatar_url && <AvatarImage src={child.assignee.avatar_url} alt="" />}
                <AvatarFallback className="bg-[var(--accent-primary)] text-[9px] font-semibold text-white">
                    {initials(child.assignee.name)}
                </AvatarFallback>
            </Avatar>
        ) : (
            <span className="flex size-5 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                <UserRound aria-hidden="true" className="size-3" />
            </span>
        );

        if (!permissions.canAssign || metadata.users.length === 0) {
            return (
                <Tooltip>
                    <TooltipTrigger asChild>
                        <span className="inline-flex shrink-0" role="img" aria-label={label}>
                            {avatarNode}
                        </span>
                    </TooltipTrigger>
                    <TooltipContent>{label}</TooltipContent>
                </Tooltip>
            );
        }

        return (
            <DropdownMenu>
                <Tooltip>
                    <TooltipTrigger asChild>
                        <DropdownMenuTrigger asChild>
                            <button
                                type="button"
                                disabled={updatingChildId === child.id}
                                aria-label={`${child.key} ${label}`}
                                data-testid={`child-assignee-btn-${child.id}`}
                                className="inline-flex size-6 cursor-pointer items-center justify-center rounded-full hover:bg-[var(--bg-hover)] disabled:opacity-50"
                            >
                                {avatarNode}
                            </button>
                        </DropdownMenuTrigger>
                    </TooltipTrigger>
                    <TooltipContent>{label}</TooltipContent>
                </Tooltip>
                <DropdownMenuContent align="end" className="max-h-60 w-52 overflow-y-auto text-xs">
                    <DropdownMenuItem
                        onSelect={() => child.assignee && onPatchChild(child, { assignee_id: null })}
                        className="gap-2"
                    >
                        <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                            <UserRound className="size-3" />
                        </span>
                        <span className="flex-1 truncate">{t('globalCreate.unassigned')}</span>
                        {!child.assignee && <Check className="size-3.5 text-[var(--accent-fg)]" />}
                    </DropdownMenuItem>
                    <DropdownMenuSeparator />
                    {metadata.users.map((u: UserSummary) => (
                        <DropdownMenuItem
                            key={u.id}
                            onSelect={() => child.assignee?.id !== u.id && onPatchChild(child, { assignee_id: u.id })}
                            className="gap-2"
                        >
                            <Avatar className="size-5 shrink-0">
                                {u.avatar_url && <AvatarImage src={u.avatar_url} alt="" />}
                                <AvatarFallback className="bg-[var(--accent-primary)] text-[9px] text-white">
                                    {initials(u.name)}
                                </AvatarFallback>
                            </Avatar>
                            <span className="flex-1 truncate">{u.name}</span>
                            {child.assignee?.id === u.id && <Check className="size-3.5 text-[var(--accent-fg)]" />}
                        </DropdownMenuItem>
                    ))}
                </DropdownMenuContent>
            </DropdownMenu>
        );
    };

    const renderPriorityCell = (child: IssueSummaryDto) => {
        const iconNode = (
            <PriorityIcon
                slug={child.priority.slug}
                color={child.priority.color}
                size={14}
                title={child.priority.name}
            />
        );
        if (!permissions.canEdit || metadata.priorities.length === 0) {
            return (
                <Tooltip>
                    <TooltipTrigger asChild>
                        <span className="inline-flex">{iconNode}</span>
                    </TooltipTrigger>
                    <TooltipContent>{child.priority.name}</TooltipContent>
                </Tooltip>
            );
        }

        return (
            <DropdownMenu>
                <Tooltip>
                    <TooltipTrigger asChild>
                        <DropdownMenuTrigger asChild>
                            <button
                                type="button"
                                disabled={updatingChildId === child.id}
                                aria-label={`${child.key} ${child.priority.name}`}
                                data-testid={`child-priority-btn-${child.id}`}
                                className="inline-flex size-6 cursor-pointer items-center justify-center rounded hover:bg-[var(--bg-hover)] disabled:opacity-50"
                            >
                                {iconNode}
                            </button>
                        </DropdownMenuTrigger>
                    </TooltipTrigger>
                    <TooltipContent>{child.priority.name}</TooltipContent>
                </Tooltip>
                <DropdownMenuContent align="end" className="w-40 text-xs">
                    {metadata.priorities.map((pr) => (
                        <DropdownMenuItem
                            key={pr.id}
                            onSelect={() => child.priority.id !== pr.id && onPatchChild(child, { priority_id: pr.id })}
                            className="gap-2"
                        >
                            <PriorityIcon slug={pr.slug} color={pr.color} size={13} />
                            <span className="flex-1 truncate">{pr.name}</span>
                            {child.priority.id === pr.id && <Check className="size-3.5 text-[var(--accent-fg)]" />}
                        </DropdownMenuItem>
                    ))}
                </DropdownMenuContent>
            </DropdownMenu>
        );
    };

    const renderCell = (child: IssueSummaryDto, col: ChildColumnDef) => {
        switch (col.id) {
            case 'issue_type':
                return (
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <span className="inline-flex">
                                <IssueTypeIcon
                                    slug={child.issue_type.slug}
                                    icon={child.issue_type.icon}
                                    color={child.issue_type.color}
                                    size={14}
                                    title={child.issue_type.name}
                                />
                            </span>
                        </TooltipTrigger>
                        <TooltipContent>{child.issue_type.name}</TooltipContent>
                    </Tooltip>
                );
            case 'key':
                return (
                    <Link
                        href={`/browse/${child.key}`}
                        onClick={(event) => onSelectChild(event, child)}
                        className="whitespace-nowrap font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                    >
                        {child.key}
                    </Link>
                );
            case 'summary':
                return (
                    <Link
                        href={`/browse/${child.key}`}
                        onClick={(event) => onSelectChild(event, child)}
                        title={child.summary}
                        className="block max-w-[260px] truncate text-[var(--text-primary)] hover:text-[var(--accent-fg)] 2xl:max-w-[340px]"
                    >
                        {child.summary}
                    </Link>
                );
            case 'priority':
                return renderPriorityCell(child);
            case 'assignee':
                return renderAssigneeCell(child);
            case 'status':
                return permissions.canTransition && metadata.statuses.length > 0 ? (
                    <Select
                        disabled={updatingChildId === child.id}
                        value={String(child.status.id)}
                        onValueChange={(val) => {
                            const nextId = Number(val);
                            if (nextId !== child.status.id) onPatchChild(child, { status_id: nextId });
                        }}
                    >
                        <SelectTrigger
                            data-testid={`child-status-select-${child.id}`}
                            aria-label={`${child.key} ${t('issues.status')}`}
                            className="ml-auto h-6 w-auto gap-1 border-transparent bg-transparent px-1 py-0 text-[10px] shadow-none hover:border-[var(--border-default)] hover:bg-[var(--bg-hover)]"
                        >
                            <StatusBadge
                                name={child.status.name}
                                category={child.status.category}
                                className="text-[10px]"
                            />
                        </SelectTrigger>
                        <SelectContent align="end">
                            {metadata.statuses.map((st) => (
                                <SelectItem key={st.id} value={String(st.id)}>
                                    {st.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                ) : (
                    <StatusBadge name={child.status.name} category={child.status.category} className="text-[10px]" />
                );
            case 'sigma_progress': {
                const pct = child.sigma_progress_pct;
                if (pct === null || pct === undefined) {
                    return <span className="text-[var(--text-muted)]">—</span>;
                }
                const detail =
                    (child.sigma_time_spent_minutes ?? 0) > 0 || (child.sigma_remaining_estimate_minutes ?? 0) > 0
                        ? `${formatDurationMinutes(child.sigma_time_spent_minutes)} / ${formatDurationMinutes(
                              (child.sigma_time_spent_minutes ?? 0) + (child.sigma_remaining_estimate_minutes ?? 0),
                          )}`
                        : (child.subtask_count ?? 0) > 0
                          ? `${child.subtask_done_count ?? 0}/${child.subtask_count}`
                          : `${pct}%`;
                return (
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <div className="inline-flex items-center gap-1.5 whitespace-nowrap">
                                <div className="h-1.5 w-14 overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                    <div
                                        className={`h-full rounded-full ${
                                            pct >= 100 ? 'bg-[#1F845A]' : 'bg-[var(--accent-primary)]'
                                        }`}
                                        style={{ width: `${pct}%` }}
                                    />
                                </div>
                                <span className="font-mono text-[11px] tabular-nums text-[var(--text-secondary)]">
                                    {pct}%
                                </span>
                            </div>
                        </TooltipTrigger>
                        <TooltipContent>{detail}</TooltipContent>
                    </Tooltip>
                );
            }
            case 'sigma_remaining':
                return (
                    <span className="whitespace-nowrap font-mono text-[11px] text-[var(--text-secondary)]">
                        {formatDurationMinutes(
                            child.sigma_remaining_estimate_minutes ?? child.remaining_estimate_minutes,
                        )}
                    </span>
                );
            case 'sigma_original':
                return (
                    <span className="whitespace-nowrap font-mono text-[11px] text-[var(--text-secondary)]">
                        {formatDurationMinutes(
                            child.sigma_original_estimate_minutes ?? child.original_estimate_minutes,
                        )}
                    </span>
                );
            case 'sigma_time_spent':
                return (
                    <span className="whitespace-nowrap font-mono text-[11px] text-[var(--text-secondary)]">
                        {formatDurationMinutes(child.sigma_time_spent_minutes ?? child.time_spent_minutes)}
                    </span>
                );
            case 'comments':
                return (child.comments_count ?? 0) > 0 ? (
                    <span className="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--text-secondary)]">
                        <MessageSquare className="size-3 text-[var(--text-muted)]" />
                        {child.comments_count}
                    </span>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'components':
                return <PillList items={child.components ?? []} />;
            case 'confluence':
                return (child.confluence_count ?? 0) > 0 ? (
                    <span className="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--text-secondary)]">
                        <FileText className="size-3 text-[var(--text-muted)]" />
                        {child.confluence_count}
                    </span>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'created':
                return (
                    <span className="whitespace-nowrap text-[11px] text-[var(--text-secondary)]">
                        {formatShortDate(child.created_at, locale)}
                    </span>
                );
            case 'creator':
                return child.reporter ? (
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <span className="inline-flex" role="img" aria-label={child.reporter.name}>
                                <Avatar className="size-5">
                                    {child.reporter.avatar_url && (
                                        <AvatarImage src={child.reporter.avatar_url} alt="" />
                                    )}
                                    <AvatarFallback className="bg-[var(--bg-subtle)] text-[9px] font-semibold text-[var(--text-secondary)]">
                                        {initials(child.reporter.name)}
                                    </AvatarFallback>
                                </Avatar>
                            </span>
                        </TooltipTrigger>
                        <TooltipContent>{child.reporter.name}</TooltipContent>
                    </Tooltip>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'development':
                return (child.dev_links_count ?? 0) > 0 ? (
                    <span className="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--text-secondary)]">
                        <GitBranch className="size-3 text-[var(--text-muted)]" />
                        {child.dev_links_count}
                    </span>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'rank':
                return child.rank ? (
                    <span className="font-mono text-[10px] text-[var(--text-muted)]">{child.rank}</span>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'agent_sessions':
                return (child.agent_sessions_count ?? 0) > 0 ? (
                    <span className="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--text-secondary)]">
                        <Bot className="size-3 text-[var(--text-muted)]" />
                        {child.agent_sessions_count}
                    </span>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'description':
                return child.description_excerpt ? (
                    <span
                        title={child.description_excerpt}
                        className="block max-w-[180px] truncate text-[11px] text-[var(--text-secondary)]"
                    >
                        {child.description_excerpt}
                    </span>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'due_date': {
                const overdue = isPastDue(child.due_date, child.status.category);
                return child.due_date ? (
                    <span
                        className={`whitespace-nowrap text-[11px] ${
                            overdue ? 'font-semibold text-[var(--danger-fg)]' : 'text-[var(--text-secondary)]'
                        }`}
                    >
                        {formatShortDate(child.due_date, locale)}
                    </span>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            }
            case 'fix_versions':
                return <PillList items={child.fix_versions ?? []} />;
            case 'flagged':
                return child.is_flagged ? (
                    <span
                        title={t('issues.flaggedBadge')}
                        className="inline-flex size-5 items-center justify-center rounded bg-amber-500/15 text-amber-600 dark:text-amber-400"
                    >
                        <Flag className="size-3 fill-current" />
                    </span>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'linked_issues':
                return (child.linked_issues_count ?? 0) > 0 ? (
                    <span className="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--text-secondary)]">
                        <Link2 className="size-3 text-[var(--text-muted)]" />
                        {child.linked_issues_count}
                    </span>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'labels':
                return <PillList items={child.labels ?? []} />;
            case 'sprint':
                return child.sprint ? (
                    <Badge variant="outline" className="h-4 max-w-[110px] truncate px-1.5 text-[10px] font-normal">
                        {child.sprint.name}
                    </Badge>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'story_points':
                return child.story_points !== null && child.story_points !== undefined ? (
                    <span className="inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-[var(--bg-subtle)] px-1.5 font-mono text-[11px] font-semibold text-[var(--text-primary)]">
                        {child.story_points}
                    </span>
                ) : (
                    <span className="text-[var(--text-muted)]">—</span>
                );
            case 'updated':
                return (
                    <span className="whitespace-nowrap text-[11px] text-[var(--text-secondary)]">
                        {formatShortDate(child.updated_at, locale)}
                    </span>
                );
        }
    };

    return (
        <TooltipProvider>
            <div className="overflow-hidden rounded-md border border-[var(--border-default)]">
                <div className="overflow-x-auto">
                    <table className="w-full border-collapse text-xs" data-testid="child-issues-table">
                        <thead>
                            <tr className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)]/70 text-[11px] font-semibold text-[var(--text-muted)]">
                                {activeColumns.map((col) => {
                                    const alignClass =
                                        col.align === 'right'
                                            ? 'text-right'
                                            : col.align === 'center'
                                              ? 'text-center'
                                              : 'text-left';
                                    const isSorted = sortCol === col.id;
                                    return (
                                        <th
                                            key={col.id}
                                            data-testid={`child-col-header-${col.id}`}
                                            className={`whitespace-nowrap px-2.5 py-1.5 font-semibold ${alignClass} ${
                                                col.id === 'issue_type' ? 'w-8 px-2' : ''
                                            } ${col.id === 'summary' ? 'w-full' : ''}`}
                                        >
                                            {col.id === 'issue_type' ? (
                                                <span className="sr-only">{t(col.labelKey)}</span>
                                            ) : col.sortable ? (
                                                <button
                                                    type="button"
                                                    onClick={() => handleHeaderClick(col)}
                                                    className={`inline-flex cursor-pointer items-center gap-1 hover:text-[var(--text-primary)] ${
                                                        col.align === 'right' ? 'flex-row-reverse' : ''
                                                    }`}
                                                >
                                                    <span>{t(col.labelKey)}</span>
                                                    {isSorted &&
                                                        (sortDir === 'asc' ? (
                                                            <ArrowUp className="size-3 text-[var(--accent-fg)]" />
                                                        ) : (
                                                            <ArrowDown className="size-3 text-[var(--accent-fg)]" />
                                                        ))}
                                                </button>
                                            ) : (
                                                t(col.labelKey)
                                            )}
                                        </th>
                                    );
                                })}
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-[var(--border-subtle)]">
                            {visibleRows.map((child) => (
                                <tr
                                    key={child.id}
                                    data-testid={`child-issue-row-${child.id}`}
                                    className="transition-colors hover:bg-[var(--bg-surface)]/70"
                                >
                                    {activeColumns.map((col) => {
                                        const alignClass =
                                            col.align === 'right'
                                                ? 'text-right'
                                                : col.align === 'center'
                                                  ? 'text-center'
                                                  : 'text-left';
                                        return (
                                            <td
                                                key={col.id}
                                                className={`px-2.5 py-1.5 align-middle ${alignClass} ${
                                                    col.id === 'issue_type' ? 'px-2' : ''
                                                }`}
                                            >
                                                {renderCell(child, col)}
                                            </td>
                                        );
                                    })}
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
                {hasMore && (
                    <button
                        type="button"
                        data-testid="child-issues-show-all-btn"
                        aria-expanded={showAll}
                        onClick={onToggleShowAll}
                        className="flex w-full cursor-pointer items-center gap-1.5 border-t border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 px-3 py-2 text-left text-xs font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]"
                    >
                        <span className="underline-offset-2 hover:underline">
                            {t(
                                showAll
                                    ? isEpic
                                        ? 'issues.showLessChildIssues'
                                        : 'issues.showLessSubtasks'
                                    : isEpic
                                      ? 'issues.showMoreChildIssues'
                                      : 'issues.showMoreSubtasks',
                            )}
                        </span>
                        <span className="font-normal text-[var(--text-muted)]">
                            · {visibleRows.length} / {sortedItems.length}
                        </span>
                    </button>
                )}
            </div>
        </TooltipProvider>
    );
}
