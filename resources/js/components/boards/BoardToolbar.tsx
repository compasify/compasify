import { Check, Layers, ListFilter, Search, UserRound, X } from 'lucide-react';
import { type ReactNode, useMemo } from 'react';
import { IssueTypeIcon, PriorityIcon } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Checkbox } from '@/components/ui/checkbox';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuLabel,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { BoardIssueDto, BoardMetadata, BoardQuickFilterDto } from '@/types/board';
import type { UserSummary } from '@/types/auth';
import {
    type BoardFilters,
    type BoardGroupBy,
    countActiveFilters,
    hasAnyFilter,
    initials,
    toggleValue,
} from './boardView';

const GROUP_LABELS: Record<BoardGroupBy, TranslationKey> = {
    none: 'm2.board.swimlaneNone',
    assignee: 'm2.board.swimlaneAssignee',
    epic: 'm2.board.swimlaneEpic',
    priority: 'm2.board.swimlanePriority',
    stories: 'm2.board.swimlaneStories',
    issue_type: 'm2.board.swimlaneIssueType',
    query: 'm2.board.swimlaneQuery',
};

const toolbarButton =
    'inline-flex h-7 items-center gap-1 rounded-md border px-2 text-[13px] font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer';
const idleButton =
    'border-[var(--border-default)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]';
const activeButton = 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]';

export function BoardToolbar({
    issues,
    metadata,
    filters,
    onFiltersChange,
    groupBy,
    groupOptions,
    onGroupByChange,
    quickFilters,
    activeQuickFilterIds,
    onToggleQuickFilter,
    onClearAll,
    currentUserId,
    trailing,
}: {
    issues: BoardIssueDto[];
    metadata: BoardMetadata;
    filters: BoardFilters;
    onFiltersChange: (next: BoardFilters) => void;
    groupBy: BoardGroupBy;
    groupOptions: BoardGroupBy[];
    onGroupByChange: (next: BoardGroupBy) => void;
    quickFilters: BoardQuickFilterDto[];
    activeQuickFilterIds: number[];
    onToggleQuickFilter: (id: number) => void;
    onClearAll: () => void;
    currentUserId: number | null;
    trailing?: ReactNode;
}) {
    const { t } = useTranslation();

    const assignees = useMemo(() => {
        const seen = new Map<number, UserSummary>();
        for (const iss of issues) {
            if (iss.assignee) seen.set(iss.assignee.id, iss.assignee);
        }
        // Keep selected people listed after their last work item leaves the board so they can be deselected.
        for (const id of filters.assigneeIds) {
            if (id === 'none' || seen.has(id)) continue;
            const user = metadata.users.find((u) => u.id === id);
            if (user) seen.set(user.id, user);
        }
        return [...seen.values()].sort((a, b) => {
            if (a.id === currentUserId) return -1;
            if (b.id === currentUserId) return 1;
            return a.name.localeCompare(b.name);
        });
    }, [issues, metadata.users, filters.assigneeIds, currentUserId]);
    const hasUnassigned = issues.some((i) => i.assignee_id === null) || filters.assigneeIds.includes('none');
    const visibleAssignees = assignees.slice(0, 5);
    const overflowAssignees = assignees.slice(5);

    const activeCount = countActiveFilters(filters);
    const anyFilter = hasAnyFilter(filters) || activeQuickFilterIds.length > 0;

    const toggleAssignee = (id: number | 'none') =>
        onFiltersChange({ ...filters, assigneeIds: toggleValue(filters.assigneeIds, id) });

    return (
        <div className="flex flex-wrap items-center gap-1.5" data-testid="board-toolbar">
            <div className="relative w-48">
                <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                <input
                    value={filters.text}
                    onChange={(e) => onFiltersChange({ ...filters, text: e.target.value })}
                    placeholder={t('m2.board.searchPlaceholder')}
                    aria-label={t('m2.board.searchPlaceholder')}
                    data-testid="board-search-input"
                    className="h-7 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] pr-7 pl-7 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] hover:border-[var(--border-strong)] focus:border-[var(--focus-ring)] focus:outline-none focus:ring-1 focus:ring-[var(--focus-ring)]"
                />
                {filters.text && (
                    <button
                        type="button"
                        aria-label={t('common.close')}
                        onClick={() => onFiltersChange({ ...filters, text: '' })}
                        className="absolute top-1/2 right-1.5 flex h-5 w-5 -translate-y-1/2 items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer"
                    >
                        <X className="h-3 w-3" />
                    </button>
                )}
            </div>

            {(assignees.length > 0 || hasUnassigned) && (
                <fieldset className="flex items-center pl-1.5" aria-label={t('m2.board.filterByAssignee')}>
                    {visibleAssignees.map((u) => (
                        <AssigneeToggle
                            key={u.id}
                            label={u.name}
                            active={filters.assigneeIds.includes(u.id)}
                            onToggle={() => toggleAssignee(u.id)}
                        >
                            <Avatar className="h-7 w-7">
                                {u.avatar_url && <AvatarImage src={u.avatar_url} alt={u.name} />}
                                <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] text-white">
                                    {initials(u.name)}
                                </AvatarFallback>
                            </Avatar>
                        </AssigneeToggle>
                    ))}
                    {overflowAssignees.length > 0 && (
                        <Popover>
                            <PopoverTrigger asChild>
                                <button
                                    type="button"
                                    className="-ml-1.5 flex h-7 w-7 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[11px] font-semibold text-[var(--text-secondary)] ring-2 ring-[var(--bg-canvas)] hover:bg-[var(--bg-hover)] focus-visible:z-10 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--focus-ring)] cursor-pointer"
                                >
                                    +{overflowAssignees.length}
                                </button>
                            </PopoverTrigger>
                            <PopoverContent align="start" className="w-60 p-1.5">
                                {overflowAssignees.map((u) => (
                                    <OptionRow
                                        key={u.id}
                                        checked={filters.assigneeIds.includes(u.id)}
                                        onToggle={() => toggleAssignee(u.id)}
                                    >
                                        {u.name}
                                    </OptionRow>
                                ))}
                            </PopoverContent>
                        </Popover>
                    )}
                    {hasUnassigned && (
                        <AssigneeToggle
                            label={t('m2.board.unassigned')}
                            active={filters.assigneeIds.includes('none')}
                            onToggle={() => toggleAssignee('none')}
                        >
                            <span className="flex h-7 w-7 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                                <UserRound className="h-3.5 w-3.5" />
                            </span>
                        </AssigneeToggle>
                    )}
                </fieldset>
            )}

            <FilterPopover
                issues={issues}
                metadata={metadata}
                assignees={assignees}
                hasUnassigned={hasUnassigned}
                onToggleAssignee={toggleAssignee}
                filters={filters}
                onFiltersChange={onFiltersChange}
            >
                <button
                    type="button"
                    data-testid="board-filter-btn"
                    className={`${toolbarButton} ${activeCount > 0 ? activeButton : idleButton}`}
                >
                    <ListFilter className="h-3.5 w-3.5" />
                    {t('m2.board.filter')}
                    {activeCount > 0 && (
                        <span className="rounded-full bg-[var(--accent-primary)] px-1.5 text-[11px] leading-4 text-white">
                            {activeCount}
                        </span>
                    )}
                </button>
            </FilterPopover>

            <DropdownMenu>
                <DropdownMenuTrigger asChild>
                    <button
                        type="button"
                        data-testid="board-group-btn"
                        className={`${toolbarButton} ${groupBy !== 'none' ? activeButton : idleButton}`}
                    >
                        <Layers className="h-3.5 w-3.5" />
                        {groupBy === 'none'
                            ? t('m2.board.group')
                            : `${t('m2.board.group')}: ${t(GROUP_LABELS[groupBy])}`}
                    </button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start" className="w-52">
                    <DropdownMenuLabel>{t('m2.board.groupBy')}</DropdownMenuLabel>
                    <DropdownMenuRadioGroup value={groupBy} onValueChange={(v) => onGroupByChange(v as BoardGroupBy)}>
                        {groupOptions.map((opt) => (
                            <DropdownMenuRadioItem key={opt} value={opt} data-testid={`board-group-${opt}`}>
                                {t(GROUP_LABELS[opt])}
                            </DropdownMenuRadioItem>
                        ))}
                    </DropdownMenuRadioGroup>
                </DropdownMenuContent>
            </DropdownMenu>

            {quickFilters.length > 0 && (
                <div className="flex flex-wrap items-center gap-1.5" data-testid="board-quick-filters">
                    {quickFilters.map((qf) => {
                        const active = activeQuickFilterIds.includes(qf.id);
                        return (
                            <button
                                key={qf.id}
                                type="button"
                                onClick={() => onToggleQuickFilter(qf.id)}
                                data-testid={`quick-filter-${qf.id}`}
                                aria-pressed={active}
                                className={`inline-flex h-7 items-center gap-1 rounded-md px-2 text-[13px] font-medium transition-colors cursor-pointer ${
                                    active
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                }`}
                            >
                                {active && <Check className="h-3.5 w-3.5" />}
                                {qf.name}
                            </button>
                        );
                    })}
                </div>
            )}

            {anyFilter && (
                <button
                    type="button"
                    onClick={onClearAll}
                    className="h-7 rounded-md px-2 text-[13px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                    data-testid="board-clear-filters"
                >
                    {t('m2.board.clearFilters')}
                </button>
            )}

            {trailing && (
                <div className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-1.5">{trailing}</div>
            )}
        </div>
    );
}

function AssigneeToggle({
    label,
    active,
    onToggle,
    children,
}: {
    label: string;
    active: boolean;
    onToggle: () => void;
    children: ReactNode;
}) {
    return (
        <button
            type="button"
            title={label}
            aria-label={label}
            aria-pressed={active}
            onClick={onToggle}
            className={`-ml-1.5 rounded-full ring-2 transition-transform hover:z-10 hover:-translate-y-0.5 focus-visible:z-10 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--focus-ring)] cursor-pointer ${
                active ? 'z-10 ring-[var(--accent-primary)]' : 'ring-[var(--bg-canvas)]'
            }`}
        >
            {children}
        </button>
    );
}

function OptionRow({
    checked,
    onToggle,
    testId,
    children,
}: {
    checked: boolean;
    onToggle: () => void;
    testId?: string;
    children: ReactNode;
}) {
    return (
        <label
            data-testid={testId}
            className="flex cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-sm hover:bg-[var(--bg-hover)]"
        >
            <Checkbox checked={checked} onCheckedChange={onToggle} />
            <span className="flex min-w-0 items-center gap-1.5 truncate">{children}</span>
        </label>
    );
}

function FilterSection({ title, children, empty }: { title: string; children: ReactNode; empty: boolean }) {
    const { t } = useTranslation();
    return (
        <div className="min-w-0">
            <h4 className="px-2 pb-1 text-xs font-semibold text-[var(--text-muted)]">{title}</h4>
            {empty ? (
                <p className="px-2 py-1 text-xs text-[var(--text-muted)]">{t('m2.board.noFilterOptions')}</p>
            ) : (
                <div className="max-h-48 overflow-y-auto">{children}</div>
            )}
        </div>
    );
}

function FilterPopover({
    issues,
    metadata,
    assignees,
    hasUnassigned,
    onToggleAssignee,
    filters,
    onFiltersChange,
    children,
}: {
    issues: BoardIssueDto[];
    metadata: BoardMetadata;
    assignees: UserSummary[];
    hasUnassigned: boolean;
    onToggleAssignee: (id: number | 'none') => void;
    filters: BoardFilters;
    onFiltersChange: (next: BoardFilters) => void;
    children: ReactNode;
}) {
    const { t } = useTranslation();

    const types = useMemo(() => {
        const ids = new Set(issues.map((i) => i.issue_type_id));
        return metadata.issueTypes.filter((it) => ids.has(it.id));
    }, [issues, metadata.issueTypes]);
    const labels = useMemo(() => {
        const seen = new Map<number, string>();
        for (const iss of issues) for (const l of iss.labels) seen.set(l.id, l.name);
        return [...seen.entries()].sort((a, b) => a[1].localeCompare(b[1]));
    }, [issues]);
    const epics = useMemo(() => {
        const seen = new Map<number, { key: string; summary: string; color: string }>();
        for (const iss of issues) if (iss.epic) seen.set(iss.epic.id, iss.epic);
        return [...seen.entries()];
    }, [issues]);
    const hasNoEpic = issues.some((i) => i.epic_id === null);

    return (
        <Popover>
            <PopoverTrigger asChild>{children}</PopoverTrigger>
            <PopoverContent
                align="start"
                collisionPadding={8}
                className="flex max-h-[var(--radix-popover-content-available-height)] w-[min(50rem,calc(100vw-1rem))] flex-col p-0"
                data-testid="board-filter-popover"
            >
                <div className="grid min-h-0 grid-cols-2 gap-x-3 gap-y-4 overflow-y-auto overscroll-contain p-3 md:grid-cols-5">
                    <FilterSection
                        title={t('m2.board.filterAssignee')}
                        empty={assignees.length === 0 && !hasUnassigned}
                    >
                        {assignees.map((u) => (
                            <OptionRow
                                key={u.id}
                                checked={filters.assigneeIds.includes(u.id)}
                                onToggle={() => onToggleAssignee(u.id)}
                                testId={`board-filter-assignee-${u.id}`}
                            >
                                <Avatar className="h-4 w-4">
                                    {u.avatar_url && <AvatarImage src={u.avatar_url} alt="" />}
                                    <AvatarFallback className="bg-[var(--accent-primary)] text-[7px] text-white">
                                        {initials(u.name)}
                                    </AvatarFallback>
                                </Avatar>
                                <span className="truncate">{u.name}</span>
                            </OptionRow>
                        ))}
                        {hasUnassigned && (
                            <OptionRow
                                checked={filters.assigneeIds.includes('none')}
                                onToggle={() => onToggleAssignee('none')}
                                testId="board-filter-assignee-none"
                            >
                                <UserRound className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                <span className="truncate text-[var(--text-secondary)]">
                                    {t('m2.board.unassigned')}
                                </span>
                            </OptionRow>
                        )}
                    </FilterSection>
                    <FilterSection title={t('m2.board.filterWorkType')} empty={types.length === 0}>
                        {types.map((it) => (
                            <OptionRow
                                key={it.id}
                                checked={filters.typeIds.includes(it.id)}
                                onToggle={() =>
                                    onFiltersChange({ ...filters, typeIds: toggleValue(filters.typeIds, it.id) })
                                }
                            >
                                <IssueTypeIcon slug={it.slug} icon={it.icon} color={it.color} size={14} />
                                <span className="truncate">{it.name}</span>
                            </OptionRow>
                        ))}
                    </FilterSection>
                    <FilterSection title={t('m2.board.filterPriority')} empty={metadata.priorities.length === 0}>
                        {metadata.priorities.map((p) => (
                            <OptionRow
                                key={p.id}
                                checked={filters.priorityIds.includes(p.id)}
                                onToggle={() =>
                                    onFiltersChange({ ...filters, priorityIds: toggleValue(filters.priorityIds, p.id) })
                                }
                            >
                                <PriorityIcon slug={p.slug} color={p.color} size={14} />
                                <span className="truncate">{p.name}</span>
                            </OptionRow>
                        ))}
                    </FilterSection>
                    <FilterSection title={t('m2.board.filterLabels')} empty={labels.length === 0}>
                        {labels.map(([id, name]) => (
                            <OptionRow
                                key={id}
                                checked={filters.labelIds.includes(id)}
                                onToggle={() =>
                                    onFiltersChange({ ...filters, labelIds: toggleValue(filters.labelIds, id) })
                                }
                            >
                                <span className="truncate">{name}</span>
                            </OptionRow>
                        ))}
                    </FilterSection>
                    <FilterSection title={t('m2.board.filterEpic')} empty={epics.length === 0 && !hasNoEpic}>
                        {epics.map(([id, epic]) => (
                            <OptionRow
                                key={id}
                                checked={filters.epicIds.includes(id)}
                                onToggle={() =>
                                    onFiltersChange({ ...filters, epicIds: toggleValue(filters.epicIds, id) })
                                }
                            >
                                <span
                                    className="h-2.5 w-2.5 shrink-0 rounded-sm"
                                    style={{ backgroundColor: epic.color }}
                                />
                                <span className="truncate" title={`${epic.key} · ${epic.summary}`}>
                                    {epic.summary}
                                </span>
                            </OptionRow>
                        ))}
                        {hasNoEpic && (
                            <OptionRow
                                checked={filters.epicIds.includes('none')}
                                onToggle={() =>
                                    onFiltersChange({ ...filters, epicIds: toggleValue(filters.epicIds, 'none') })
                                }
                            >
                                <span className="truncate text-[var(--text-secondary)]">
                                    {t('m2.board.noEpicLane')}
                                </span>
                            </OptionRow>
                        )}
                    </FilterSection>
                </div>
                <div className="flex shrink-0 justify-end border-t border-[var(--border-default)] px-3 py-2">
                    <button
                        type="button"
                        disabled={countActiveFilters(filters) === 0}
                        onClick={() =>
                            onFiltersChange({
                                ...filters,
                                assigneeIds: [],
                                typeIds: [],
                                priorityIds: [],
                                labelIds: [],
                                epicIds: [],
                            })
                        }
                        className="rounded px-2 py-1 text-sm font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
                    >
                        {t('m2.board.clearFilters')}
                    </button>
                </div>
            </PopoverContent>
        </Popover>
    );
}
