import { Link } from '@inertiajs/react';
import {
    AlertCircle,
    Check,
    CheckCircle2,
    ListFilter,
    Search,
    UserRound,
    X,
    Pin,
    PinOff,
    Plus,
    Zap,
} from 'lucide-react';
import { SavedFiltersPicker } from '@/components/projects/SavedFiltersPicker';
import { TableGrouping } from '@/components/issues/TableGrouping';
import { PanelRight, PanelsTopLeft, Maximize2 } from 'lucide-react';
import { toast } from 'sonner';
import { DEFAULT_ISSUE_MODE, useProjectFilterPreferences, useProjectPreferences } from '@/hooks/useProjectPreferences';
import { usePublishBoardFilterSnapshot, usePublishFilters } from '@/hooks/useSharedFilters';
import {
    hasUnappliedBoardCql,
    sharedFilterCql,
    sharedFilters,
    sharedQuery,
    type BoardFilterSnapshot,
} from '@/lib/views/sharedFilters';
import { type KeyboardEvent, type ReactNode, useEffect, useId, useMemo, useRef, useState } from 'react';
import { Tooltip, TooltipTrigger, TooltipContent } from '@/components/ui/tooltip';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { UserSummary } from '@/types/auth';
import type { BoardIssueDto, BoardMetadata, BoardQuickFilterDto } from '@/types/board';
import type { CqlSuggestion } from '@/types/search';
import {
    type BlockedFilter,
    type BoardFilters,
    type BoardGroupBy,
    type DueFilter,
    EMPTY_FILTERS,
    type FlaggedFilter,
    type SubtasksFilter,
    countActiveFilters,
    hasAnyFilter,
    initials,
    toggleValue,
} from './boardView';

const GROUP_LABELS: Record<BoardGroupBy, TranslationKey> = {
    none: 'agile.board.swimlaneNone',
    assignee: 'agile.board.swimlaneAssignee',
    epic: 'agile.board.swimlaneEpic',
    priority: 'agile.board.swimlanePriority',
    stories: 'agile.board.swimlaneStories',
    issue_type: 'agile.board.swimlaneIssueType',
    labels: 'agile.board.swimlaneLabels',
    subtask: 'agile.board.swimlaneSubtask',
    team: 'agile.board.swimlaneTeam',
    project: 'agile.board.swimlaneProject',
    query: 'agile.board.swimlaneQuery',
};

const toolbarButton =
    'inline-flex h-8 items-center gap-1.5 rounded-md border px-2.5 text-[13px] font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer';
const idleButton =
    'border-[var(--border-default)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]';
const activeButton = 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]';
const NO_QUICK_FILTERS: number[] = [];

type FilterIssue = Pick<
    BoardIssueDto,
    'id' | 'key' | 'summary' | 'assignee' | 'assignee_id' | 'issue_type_id' | 'labels' | 'epic_id'
> &
    Partial<Pick<BoardIssueDto, 'team_id' | 'epic' | 'parent_id'>>;
type FilterMetadata = Pick<BoardMetadata, 'users' | 'issueTypes' | 'statuses' | 'priorities' | 'labels'> & {
    teams?: BoardMetadata['teams'];
    epics: { id: number; key: string; summary: string; color?: string }[];
};
type Scope = 'board' | 'table' | 'backlog' | 'calendar' | 'summary' | 'timeline';

const DEFAULT_QUICK_FILTERS = {
    only_my_issues: { name: 'Only My Issues', label: 'agile.board.quickOnlyMine' },
    recently_updated: { name: 'Recently Updated', label: 'agile.board.quickRecentlyUpdated' },
    blocked: { name: 'Blocked', label: 'agile.board.quickBlocked' },
} as const;

/** Every new board gets these filters under an English name; a renamed one keeps the name people gave it. */
function quickFilterLabel(
    filter: { name: string; filter_spec: Record<string, unknown> },
    t: ReturnType<typeof useTranslation>['t'],
): string {
    const preset = DEFAULT_QUICK_FILTERS[filter.filter_spec.preset as keyof typeof DEFAULT_QUICK_FILTERS];
    return preset?.name === filter.name ? t(preset.label) : filter.name;
}

export function BoardToolbar({
    projectId,
    scope = 'board',
    grouping,
    issues,
    metadata,
    filters,
    onFiltersChange,
    cqlQuery = '',
    cqlError = null,
    onApplyCql,
    groupBy,
    groupOptions,
    onGroupByChange,
    quickFilters = [],
    activeQuickFilterIds = NO_QUICK_FILTERS,
    serverSearch = '',
    hasVersionFilter = false,
    hasStandupFilter = false,
    onSavePinnedFilters,
    onToggleQuickFilter,
    onClearAll,
    currentUserId,
    trailing,
    singleLine = false,
    compactSearch = false,
    hideAssignees = false,
    hideSecondary = false,
    hideGrouping = false,
    collapseQuickFilters = false,
}: {
    projectId: number;
    scope?: Scope;
    grouping?: ReactNode;
    issues: FilterIssue[];
    metadata: FilterMetadata;
    filters: BoardFilters;
    onFiltersChange: (next: BoardFilters) => void;
    cqlQuery?: string;
    cqlError?: string | null;
    onApplyCql?: (cql: string) => void;
    groupBy?: BoardGroupBy;
    groupOptions?: BoardGroupBy[];
    onGroupByChange?: (next: BoardGroupBy) => void;
    quickFilters?: BoardQuickFilterDto[];
    activeQuickFilterIds?: number[];
    serverSearch?: string;
    hasVersionFilter?: boolean;
    hasStandupFilter?: boolean;
    onSavePinnedFilters?: (snapshot: BoardFilterSnapshot) => Promise<boolean>;
    onToggleQuickFilter?: (id: number) => void;
    onClearAll: () => void;
    currentUserId?: number | null;
    trailing?: ReactNode;
    singleLine?: boolean;
    compactSearch?: boolean;
    hideAssignees?: boolean;
    hideSecondary?: boolean;
    hideGrouping?: boolean;
    /** Lists the quick filters in one dropdown instead of a chip each. */
    collapseQuickFilters?: boolean;
}) {
    const { t } = useTranslation();

    usePublishFilters(projectId, filters);
    const boardSnapshot = useMemo(
        () =>
            scope === 'board'
                ? { filters, quickFilterIds: activeQuickFilterIds, cql: cqlQuery, search: serverSearch }
                : undefined,
        [scope, filters, activeQuickFilterIds, cqlQuery, serverSearch],
    );
    const hasAdditionalConditions =
        activeQuickFilterIds.length > 0 || Boolean(serverSearch.trim()) || hasVersionFilter || hasStandupFilter;
    const { identity } = useProjectPreferences(projectId);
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
    const hasUnassigned =
        scope === 'calendar' || issues.some((i) => i.assignee_id === null) || filters.assigneeIds.includes('none');
    const placeholder =
        scope === 'board'
            ? t('agile.board.searchPlaceholder')
            : scope === 'timeline'
              ? t('projectUi.searchTimeline')
              : scope === 'calendar'
                ? t('views.calendar.searchPlaceholder')
                : scope === 'backlog'
                  ? t('projectUi.searchBacklog')
                  : t('projectUi.searchList');
    const visibleAssignees = assignees.slice(0, 5);
    const overflowAssignees = assignees.slice(5);

    const activeCount = countActiveFilters(filters) + (cqlQuery.trim() ? 1 : 0);
    const activeQuickFilterCount = quickFilters.filter((qf) => activeQuickFilterIds.includes(qf.id)).length;
    const anyFilter = hasAnyFilter(filters) || hasAdditionalConditions;

    const toggleAssignee = (id: number | 'none') =>
        onFiltersChange({ ...filters, assigneeIds: toggleValue(filters.assigneeIds, id) });

    return (
        <div
            className={`flex items-center gap-1.5 ${singleLine ? 'min-w-0 flex-1 flex-nowrap' : 'flex-wrap'}`}
            data-testid={`${scope}-toolbar`}
        >
            {scope !== 'summary' && (
                <div
                    className={
                        singleLine
                            ? compactSearch
                                ? 'relative min-w-[96px] flex-1 max-w-[176px]'
                                : 'relative w-40 shrink-0 sm:w-44'
                            : 'relative w-48'
                    }
                >
                    <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                    <input
                        value={filters.text}
                        onChange={(e) => onFiltersChange({ ...filters, text: e.target.value })}
                        placeholder={placeholder}
                        aria-label={scope === 'table' ? t('views.table.searchPlaceholder') : placeholder}
                        data-testid={`${scope}-search-input`}
                        className="h-8 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] pr-7 pl-7 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] hover:border-[var(--border-strong)] focus:border-[var(--focus-ring)] focus:outline-none focus:ring-1 focus:ring-[var(--focus-ring)]"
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
            )}

            {!hideAssignees && (assignees.length > 0 || hasUnassigned) && (
                <fieldset
                    className={`flex items-center pl-1.5 ${singleLine ? 'shrink-0' : ''}`}
                    aria-label={t('agile.board.filterByAssignee')}
                >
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
                            label={t('agile.board.unassigned')}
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
                boardSnapshot={boardSnapshot}
                hasAdditionalConditions={hasAdditionalConditions}
                savePinnedFilters={
                    onSavePinnedFilters && boardSnapshot ? () => onSavePinnedFilters(boardSnapshot) : undefined
                }
                key={`${scope}:${projectId}`}
                projectId={projectId}
                storageKey={`compasify.${scope}.fields.${identity}`}
                scope={scope}
                issues={issues}
                metadata={metadata}
                assignees={scope === 'calendar' ? metadata.users : assignees}
                hasUnassigned={hasUnassigned}
                onToggleAssignee={toggleAssignee}
                filters={filters}
                onFiltersChange={onFiltersChange}
                cqlQuery={cqlQuery}
                cqlError={cqlError}
                onApplyCql={onApplyCql}
            >
                <button
                    type="button"
                    data-testid={`${scope}-filter-btn`}
                    className={`${toolbarButton} shrink-0 whitespace-nowrap ${activeCount > 0 ? activeButton : idleButton}`}
                >
                    <ListFilter className="h-3.5 w-3.5" />
                    {t('agile.board.filter')}
                    {activeCount > 0 && (
                        <span className="rounded-full bg-[var(--accent-primary)] px-1.5 text-[11px] leading-4 text-white">
                            {activeCount}
                        </span>
                    )}
                </button>
            </FilterPopover>
            {!hideSecondary && (
                <>
                    <SavedFiltersPicker
                        currentCql={
                            cqlQuery.trim() || sharedFilterCql(projectId, filters, hasAdditionalConditions) || undefined
                        }
                        onApplyCql={onApplyCql}
                    />
                    <IssueModePicker projectId={projectId} />
                </>
            )}

            {!hideGrouping &&
                (grouping ??
                    (groupOptions && groupBy && onGroupByChange && (
                        <TableGrouping
                            key={projectId}
                            scope="board"
                            projectId={projectId}
                            value={groupBy}
                            options={groupOptions.map((value) => ({ value, label: t(GROUP_LABELS[value]) }))}
                            onChange={(key) => onGroupByChange(key as BoardGroupBy)}
                        />
                    )))}

            {quickFilters.length > 0 && !collapseQuickFilters && (
                <div className="flex flex-wrap items-center gap-1.5" data-testid="board-quick-filters">
                    {quickFilters.map((qf) => {
                        const active = activeQuickFilterIds.includes(qf.id);
                        return (
                            <button
                                key={qf.id}
                                type="button"
                                onClick={() => onToggleQuickFilter?.(qf.id)}
                                data-testid={`quick-filter-${qf.id}`}
                                aria-pressed={active}
                                className={`inline-flex h-7 items-center gap-1 rounded-md px-2 text-[13px] font-medium transition-colors cursor-pointer ${
                                    active
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                }`}
                            >
                                {active && <Check className="h-3.5 w-3.5" />}
                                {quickFilterLabel(qf, t)}
                            </button>
                        );
                    })}
                </div>
            )}

            {quickFilters.length > 0 && collapseQuickFilters && (
                <Popover>
                    <PopoverTrigger asChild>
                        <button
                            type="button"
                            data-testid={`${scope}-quick-filters-btn`}
                            className={`${toolbarButton} shrink-0 whitespace-nowrap ${activeQuickFilterCount > 0 ? activeButton : idleButton}`}
                        >
                            <Zap className="h-3.5 w-3.5" />
                            {t('agile.board.quickFilters')}
                            {activeQuickFilterCount > 0 && (
                                <span className="rounded-full bg-[var(--accent-primary)] px-1.5 text-[11px] leading-4 text-white">
                                    {activeQuickFilterCount}
                                </span>
                            )}
                        </button>
                    </PopoverTrigger>
                    <PopoverContent align="start" className="w-60 p-1.5">
                        {quickFilters.map((qf) => (
                            <OptionRow
                                key={qf.id}
                                checked={activeQuickFilterIds.includes(qf.id)}
                                onToggle={() => onToggleQuickFilter?.(qf.id)}
                                testId={`quick-filter-${qf.id}`}
                            >
                                {quickFilterLabel(qf, t)}
                            </OptionRow>
                        ))}
                    </PopoverContent>
                </Popover>
            )}

            {anyFilter && (
                <button
                    type="button"
                    onClick={onClearAll}
                    className="h-7 shrink-0 whitespace-nowrap rounded-md px-2 text-[13px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                    data-testid={`${scope}-clear-filters`}
                >
                    {t('agile.board.clearFilters')}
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
        <Tooltip delayDuration={200}>
            <TooltipTrigger asChild>
                <button
                    type="button"
                    aria-label={label}
                    aria-pressed={active}
                    onClick={onToggle}
                    className={`-ml-1.5 rounded-full ring-2 transition-transform hover:z-10 hover:-translate-y-0.5 focus-visible:z-10 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--focus-ring)] cursor-pointer ${
                        active ? 'z-10 ring-[var(--accent-primary)]' : 'ring-[var(--bg-canvas)]'
                    }`}
                >
                    {children}
                </button>
            </TooltipTrigger>
            <TooltipContent>{label}</TooltipContent>
        </Tooltip>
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
    const labelId = useId();
    return (
        <label
            data-testid={testId}
            className="flex cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-sm hover:bg-[var(--bg-hover)]"
        >
            <Checkbox aria-labelledby={labelId} checked={checked} onCheckedChange={onToggle} />
            <span id={labelId} className="flex min-w-0 items-center gap-1.5 truncate">
                {children}
            </span>
        </label>
    );
}

function FilterSection({ title, children, empty }: { title: string; children: ReactNode; empty: boolean }) {
    const { t } = useTranslation();
    return (
        <div className="min-w-0">
            <h4 className="px-2 pb-1 text-xs font-semibold text-[var(--text-muted)]">{title}</h4>
            {empty ? (
                <p className="px-2 py-1 text-xs text-[var(--text-muted)]">{t('agile.board.noFilterOptions')}</p>
            ) : (
                <div className="max-h-48 overflow-y-auto">{children}</div>
            )}
        </div>
    );
}

type FilterMode = 'basic' | 'advanced' | 'cql';

export function IssueModePicker({ projectId, showLabel = false }: { projectId: number; showLabel?: boolean }) {
    const { t } = useTranslation();
    const { preferences, save } = useProjectPreferences(projectId);
    const [open, setOpen] = useState(false);
    const [busy, setBusy] = useState(false);
    const mode = preferences.issueMode ?? DEFAULT_ISSUE_MODE;
    const icons = { modal: PanelsTopLeft, sidebar: PanelRight, page: Maximize2 };
    const Icon = icons[mode];
    const label = `${t('projectUi.openIssue')}: ${t(`projectUi.${mode}`)}`;
    return (
        <Popover open={open} onOpenChange={setOpen}>
            <Tooltip delayDuration={200}>
                <TooltipTrigger asChild>
                    <PopoverTrigger asChild>
                        <Button
                            variant="outline"
                            size={showLabel ? 'sm' : 'icon'}
                            className={showLabel ? 'h-8 shrink-0 gap-1.5 whitespace-nowrap text-xs' : 'size-8 shrink-0'}
                            aria-label={label}
                        >
                            <Icon className="size-4" />
                            {showLabel && <span>{t(`projectUi.${mode}`)}</span>}
                        </Button>
                    </PopoverTrigger>
                </TooltipTrigger>
                <TooltipContent>{label}</TooltipContent>
            </Tooltip>
            <PopoverContent align="start" className="w-56 p-1.5">
                <p className="p-2 text-xs font-medium">{t('projectUi.openIssue')}</p>
                {(['modal', 'sidebar', 'page'] as const).map((key) => {
                    const ItemIcon = icons[key];
                    return (
                        <Button
                            key={key}
                            variant="ghost"
                            size="sm"
                            disabled={busy}
                            aria-pressed={mode === key}
                            className="w-full justify-start aria-pressed:bg-[var(--accent-subtle)]"
                            onClick={async () => {
                                setBusy(true);
                                if (mode === key || (await save({ issueMode: key }))) setOpen(false);
                                setBusy(false);
                            }}
                        >
                            <ItemIcon />
                            {t(`projectUi.${key}`)}
                            {mode === key && <Check className="ml-auto" />}
                        </Button>
                    );
                })}
            </PopoverContent>
        </Popover>
    );
}

function FilterPopover({
    boardSnapshot,
    hasAdditionalConditions,
    savePinnedFilters,
    projectId,
    storageKey,
    scope,
    issues,
    metadata,
    assignees,
    hasUnassigned,
    onToggleAssignee,
    filters,
    onFiltersChange,
    cqlQuery,
    cqlError,
    onApplyCql,
    children,
}: {
    boardSnapshot?: BoardFilterSnapshot;
    hasAdditionalConditions: boolean;
    savePinnedFilters?: () => Promise<boolean>;
    scope: Scope;
    storageKey: string;
    projectId: number;
    issues: FilterIssue[];
    metadata: FilterMetadata;
    assignees: UserSummary[];
    hasUnassigned: boolean;
    onToggleAssignee: (id: number | 'none') => void;
    filters: BoardFilters;
    onFiltersChange: (next: BoardFilters) => void;
    cqlQuery: string;
    cqlError: string | null;
    onApplyCql?: (cql: string) => void;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    const { saveFilters } = useProjectFilterPreferences(projectId);
    const [saving, setSaving] = useState(false);
    async function copyLink() {
        const url = new URL(window.location.href);
        const query = new URLSearchParams(sharedQuery(filters));
        if (scope === 'calendar')
            for (const key of ['date', 'view']) {
                const value = url.searchParams.get(key);
                if (value) query.set(key, value);
            }
        url.search = query.toString();
        url.hash = '';
        try {
            await navigator.clipboard.writeText(url.href);
            toast.success(t('common.copied'));
        } catch {
            toast.error(t('projectUi.copyFailed'));
        }
    }
    const [selectedMode, setMode] = useState<FilterMode>();
    const mode = selectedMode ?? (cqlQuery.trim() ? 'cql' : 'basic');
    const [field, setField] = useState('assigneeIds');
    const [fieldQuery, setFieldQuery] = useState('');
    const [unpinned, setUnpinned] = useState<string[]>(() => {
        try {
            const saved: unknown = JSON.parse(localStorage.getItem(storageKey) ?? '[]');
            if (Array.isArray(saved)) return saved.filter((key) => typeof key === 'string');
        } catch {
            /* Use default fields. */
        }
        return [];
    });
    const pinField = (key: string) => {
        const next = toggleValue(unpinned, key);
        setUnpinned(next);
        try {
            localStorage.setItem(storageKey, JSON.stringify(next));
        } catch {
            /* Keep changes for this session. */
        }
    };
    const fields = [
        ['assigneeIds', 'agile.board.filterAssignee'],
        ['statusIds', 'agile.board.filterStatus'],
        ['typeIds', 'agile.board.filterWorkType'],
        ['priorityIds', 'agile.board.filterPriority'],
        ['labelIds', 'agile.board.filterLabels'],
        ['epicIds', 'agile.board.filterEpic'],
        ['parentIds', 'projectUi.parent'],
    ] as const;
    const available = fields.filter(([key]) => key !== 'parentIds' || scope !== 'calendar');
    const shown = available.filter(([key]) => !unpinned.includes(key) || filters[key].length || key === field);
    const hidden = available.filter(([key]) => !shown.some(([other]) => key === other));
    const parents = useMemo(() => {
        const lookup = new Map(issues.map((issue) => [issue.id, issue]));
        return [
            ...new Set(issues.map((issue) => issue.parent_id).filter((id): id is number => typeof id === 'number')),
        ].map((id) => {
            const issue = lookup.get(id);
            return { id, label: issue ? `${issue.key} · ${issue.summary}` : `#${id}` };
        });
    }, [issues]);
    const term = fieldQuery.trim().toLowerCase();
    const match = (label: string) => label.toLowerCase().includes(term);
    const [cqlEdit, setCqlEdit] = useState<string>();
    const draftCql = cqlEdit ?? cqlQuery;
    const setDraftCql = setCqlEdit;
    const [suggestions, setSuggestions] = useState<CqlSuggestion[]>([]);
    const [showSuggestions, setShowSuggestions] = useState(false);
    const [activeIdx, setActiveIdx] = useState(0);
    const [liveError, setLiveError] = useState<string | null>(cqlError);
    const [isValid, setIsValid] = useState<boolean>(!cqlError);
    const hasUnappliedCql = hasUnappliedBoardCql(draftCql, cqlQuery, Boolean(cqlError));
    const published = useMemo(
        () => boardSnapshot && { ...boardSnapshot, hasUnappliedCql },
        [boardSnapshot, hasUnappliedCql],
    );
    usePublishBoardFilterSnapshot(published);
    const namedFilterCql =
        mode === 'cql' && isValid && !hasAdditionalConditions && !hasAnyFilter(filters)
            ? draftCql.trim()
            : mode === 'basic'
              ? sharedFilterCql(projectId, filters, hasAdditionalConditions || Boolean(cqlQuery.trim()))
              : null;
    const cqlInputRef = useRef<HTMLInputElement | null>(null);

    useEffect(() => {
        setCqlEdit((edit) => (edit?.trim() === cqlQuery.trim() ? undefined : edit));
    }, [cqlQuery]);

    useEffect(() => {
        setLiveError(cqlError);
        setIsValid(!cqlError);
    }, [cqlError]);

    useEffect(() => {
        if (mode !== 'cql') return;
        const timer = setTimeout(async () => {
            const cursor = cqlInputRef.current?.selectionStart ?? draftCql.length;
            try {
                const params = new URLSearchParams({
                    q: draftCql,
                    cursor: String(cursor),
                    validate: '1',
                });
                const res = await fetch(`/cql/autocomplete?${params.toString()}`, {
                    headers: { Accept: 'application/json' },
                });
                if (!res.ok) return;
                const data = (await res.json()) as {
                    suggestions: CqlSuggestion[];
                    validation?: { valid: boolean; error: string | null };
                };
                setSuggestions(data.suggestions ?? []);
                setActiveIdx(0);
                if (data.validation) {
                    setIsValid(data.validation.valid);
                    setLiveError(data.validation.error ?? null);
                } else if (!draftCql.trim()) {
                    setIsValid(true);
                    setLiveError(null);
                }
            } catch {
                // Ignore transient errors while typing
            }
        }, 120);
        return () => clearTimeout(timer);
    }, [draftCql, mode]);

    const applySuggestion = (s: CqlSuggestion) => {
        const el = cqlInputRef.current;
        const cursor = el?.selectionStart ?? draftCql.length;
        const before = draftCql.slice(0, cursor);
        const after = draftCql.slice(cursor);
        const wordMatch = before.match(/[A-Za-z0-9_.[\]"]+$/);
        const prefixStart = wordMatch ? cursor - wordMatch[0].length : cursor;
        const needsSpace =
            prefixStart > 0 && !/\s$/.test(draftCql.slice(0, prefixStart)) && !s.insert_text.startsWith('(');
        const inserted =
            (needsSpace ? ' ' : '') + s.insert_text + (s.kind === 'operator' || s.kind === 'keyword' ? ' ' : '');
        const nextVal = draftCql.slice(0, prefixStart) + inserted + after.replace(/^\s*/, '');
        setDraftCql(nextVal);
        setShowSuggestions(false);
        requestAnimationFrame(() => {
            if (el) {
                const pos = prefixStart + inserted.length;
                el.focus();
                el.setSelectionRange(pos, pos);
            }
        });
    };

    const handleCqlKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
        if (showSuggestions && suggestions.length > 0) {
            if (e.key === 'ArrowDown') {
                e.preventDefault();
                setActiveIdx((i) => (i + 1) % suggestions.length);
                return;
            }
            if (e.key === 'ArrowUp') {
                e.preventDefault();
                setActiveIdx((i) => (i - 1 + suggestions.length) % suggestions.length);
                return;
            }
            if (e.key === 'Tab' && suggestions[activeIdx]) {
                e.preventDefault();
                applySuggestion(suggestions[activeIdx]);
                return;
            }
            if (e.key === 'Escape') {
                setShowSuggestions(false);
                return;
            }
        }
        if (e.key === 'Enter') {
            e.preventDefault();
            setShowSuggestions(false);
            onApplyCql?.(draftCql.trim());
        }
    };

    const types = useMemo(() => {
        if (scope === 'calendar') return metadata.issueTypes;
        const ids = new Set(issues.map((i) => i.issue_type_id));
        return metadata.issueTypes.filter((it) => ids.has(it.id));
    }, [issues, metadata.issueTypes, scope]);
    const labels = useMemo(() => {
        const seen = new Map<number, string>();
        if (scope === 'calendar') for (const label of metadata.labels) seen.set(label.id, label.name);
        for (const iss of issues) for (const l of iss.labels) seen.set(l.id, l.name);
        return [...seen.entries()].sort((a, b) => a[1].localeCompare(b[1]));
    }, [issues, scope, metadata.labels]);
    const epics = useMemo(() => {
        const seen = new Map<number, { key: string; summary: string; color?: string }>();
        const ids = new Set(issues.map((i) => i.epic_id));
        for (const epic of metadata.epics) if (scope === 'calendar' || ids.has(epic.id)) seen.set(epic.id, epic);
        for (const iss of issues) if (iss.epic) seen.set(iss.epic.id, iss.epic);
        return [...seen.entries()];
    }, [issues, metadata.epics, scope]);
    const hasNoEpic = scope === 'calendar' || issues.some((i) => i.epic_id === null);
    const hasNoTeam = issues.some((i) => i.team_id === null) || filters.teamIds.includes('none');
    const canClear = countActiveFilters(filters) > 0 || Boolean(cqlQuery.trim());

    return (
        <Popover
            onOpenChange={(open) => {
                if (!open) {
                    setFieldQuery('');
                    setField(
                        available.find(([key]) => filters[key].length || !unpinned.includes(key))?.[0] ?? 'assigneeIds',
                    );
                }
            }}
        >
            <PopoverTrigger asChild>{children}</PopoverTrigger>
            <PopoverContent
                align="start"
                collisionPadding={8}
                className="flex max-h-[var(--radix-popover-content-available-height)] w-[min(38rem,calc(100vw-1rem))] flex-col p-0"
                data-testid={`${scope}-filter-popover`}
                aria-label={t('agile.board.filter')}
            >
                {scope !== 'calendar' && (
                    <div className="flex items-center justify-between border-b border-[var(--border-default)] px-3 py-2">
                        <div className="inline-flex rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-0.5">
                            {(
                                [
                                    ['basic', 'agile.board.filterModeBasic'],
                                    ['advanced', 'agile.board.filterModeAdvanced'],
                                    ['cql', 'agile.board.filterModeCql'],
                                ] as [FilterMode, TranslationKey][]
                            )
                                .filter(([m]) => m !== 'cql' || onApplyCql)
                                .map(([m, labelKey]) => (
                                    <button
                                        key={m}
                                        type="button"
                                        aria-pressed={mode === m}
                                        data-testid={`${scope}-filter-mode-${m}`}
                                        onClick={() => setMode(m)}
                                        className={`rounded px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer ${
                                            mode === m
                                                ? 'bg-[var(--bg-canvas)] text-[var(--text-primary)] shadow-xs'
                                                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                                        }`}
                                    >
                                        {t(labelKey)}
                                    </button>
                                ))}
                        </div>
                    </div>
                )}

                {mode === 'basic' && (
                    <div className="grid min-h-0 grid-cols-[minmax(8rem,35%)_1fr] overflow-y-auto overscroll-contain">
                        <div className="border-r border-[var(--border-default)] py-2">
                            {shown.map(([key, label]) => (
                                <button
                                    type="button"
                                    key={key}
                                    aria-pressed={field === key}
                                    onClick={() => {
                                        setField(key);
                                        setFieldQuery('');
                                    }}
                                    className="flex w-full items-center justify-between border-l-2 border-transparent px-3 py-2 text-left text-sm hover:bg-[var(--bg-hover)] aria-pressed:border-[var(--accent-primary)] aria-pressed:bg-[var(--accent-subtle)] aria-pressed:text-[var(--accent-fg)]"
                                >
                                    {t(label)}
                                    {filters[key].length > 0 && <span className="text-xs">{filters[key].length}</span>}
                                </button>
                            ))}
                            {hidden.length > 0 && (
                                <Popover>
                                    <PopoverTrigger asChild>
                                        <Button variant="ghost" size="sm" className="mx-1">
                                            <Plus />
                                            {t('projectUi.addField')}
                                        </Button>
                                    </PopoverTrigger>
                                    <PopoverContent className="grid w-48 gap-1 p-1">
                                        {hidden.map(([key, label]) => (
                                            <Button
                                                key={key}
                                                variant="ghost"
                                                size="sm"
                                                onClick={() => {
                                                    pinField(key);
                                                    setField(key);
                                                    setFieldQuery('');
                                                }}
                                            >
                                                {t(label)}
                                            </Button>
                                        ))}
                                    </PopoverContent>
                                </Popover>
                            )}
                        </div>
                        <div className="min-w-0 p-3">
                            <div className="mb-2 flex items-center gap-1">
                                <Input
                                    type="search"
                                    className="h-8 text-xs"
                                    value={fieldQuery}
                                    aria-label={t('common.search')}
                                    placeholder={t('common.search')}
                                    onChange={(e) => setFieldQuery(e.target.value)}
                                />
                                <Tooltip delayDuration={200}>
                                    <TooltipTrigger asChild>
                                        <Button
                                            variant="ghost"
                                            size="icon"
                                            className="size-8 shrink-0"
                                            aria-label={t(
                                                unpinned.includes(field) ? 'projectUi.pin' : 'projectUi.unpin',
                                            )}
                                            onClick={() => pinField(field)}
                                        >
                                            {unpinned.includes(field) ? <PinOff /> : <Pin />}
                                        </Button>
                                    </TooltipTrigger>
                                    <TooltipContent>
                                        {t(unpinned.includes(field) ? 'projectUi.pin' : 'projectUi.unpin')}
                                    </TooltipContent>
                                </Tooltip>
                            </div>
                            {field === 'parentIds' && (
                                <FilterSection title={t('projectUi.parent')} empty={false}>
                                    {[...parents, { id: 'none' as const, label: t('projectUi.noParent') }]
                                        .filter((p) => match(p.label))
                                        .map((p) => (
                                            <OptionRow
                                                key={p.id}
                                                checked={filters.parentIds.includes(p.id)}
                                                onToggle={() =>
                                                    onFiltersChange({
                                                        ...filters,
                                                        parentIds: toggleValue(filters.parentIds, p.id),
                                                    })
                                                }
                                            >
                                                {p.label}
                                            </OptionRow>
                                        ))}
                                </FilterSection>
                            )}
                            {field === 'assigneeIds' && (
                                <FilterSection
                                    title={t('agile.board.filterAssignee')}
                                    empty={assignees.length === 0 && !hasUnassigned}
                                >
                                    {assignees
                                        .filter((u) => match(u.name))
                                        .map((u) => (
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
                                    {hasUnassigned && match(t('agile.board.unassigned')) && (
                                        <OptionRow
                                            checked={filters.assigneeIds.includes('none')}
                                            onToggle={() => onToggleAssignee('none')}
                                            testId="board-filter-assignee-none"
                                        >
                                            <UserRound className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                            <span className="truncate text-[var(--text-secondary)]">
                                                {t('agile.board.unassigned')}
                                            </span>
                                        </OptionRow>
                                    )}
                                </FilterSection>
                            )}
                            {field === 'statusIds' && (
                                <FilterSection
                                    title={t('agile.board.filterStatus')}
                                    empty={metadata.statuses.length === 0}
                                >
                                    {metadata.statuses
                                        .filter((st) => match(st.name))
                                        .map((st) => (
                                            <OptionRow
                                                key={st.id}
                                                checked={filters.statusIds.includes(st.id)}
                                                onToggle={() =>
                                                    onFiltersChange({
                                                        ...filters,
                                                        statusIds: toggleValue(filters.statusIds, st.id),
                                                    })
                                                }
                                            >
                                                <StatusBadge
                                                    name={st.name}
                                                    category={st.category}
                                                    className="text-[10px]"
                                                />
                                            </OptionRow>
                                        ))}
                                </FilterSection>
                            )}
                            {field === 'typeIds' && (
                                <FilterSection title={t('agile.board.filterWorkType')} empty={types.length === 0}>
                                    {types
                                        .filter((it) => match(it.name))
                                        .map((it) => (
                                            <OptionRow
                                                key={it.id}
                                                checked={filters.typeIds.includes(it.id)}
                                                onToggle={() =>
                                                    onFiltersChange({
                                                        ...filters,
                                                        typeIds: toggleValue(filters.typeIds, it.id),
                                                    })
                                                }
                                            >
                                                <IssueTypeIcon
                                                    slug={it.slug}
                                                    icon={it.icon}
                                                    color={it.color}
                                                    size={14}
                                                />
                                                <span className="truncate">{it.name}</span>
                                            </OptionRow>
                                        ))}
                                </FilterSection>
                            )}
                            {field === 'priorityIds' && (
                                <FilterSection
                                    title={t('agile.board.filterPriority')}
                                    empty={metadata.priorities.length === 0}
                                >
                                    {metadata.priorities
                                        .filter((p) => match(p.name))
                                        .map((p) => (
                                            <OptionRow
                                                key={p.id}
                                                checked={filters.priorityIds.includes(p.id)}
                                                onToggle={() =>
                                                    onFiltersChange({
                                                        ...filters,
                                                        priorityIds: toggleValue(filters.priorityIds, p.id),
                                                    })
                                                }
                                            >
                                                <PriorityIcon slug={p.slug} color={p.color} size={14} />
                                                <span className="truncate">{p.name}</span>
                                            </OptionRow>
                                        ))}
                                </FilterSection>
                            )}
                            {field === 'labelIds' && (
                                <FilterSection title={t('agile.board.filterLabels')} empty={labels.length === 0}>
                                    {labels
                                        .filter(([, name]) => match(name))
                                        .map(([id, name]) => (
                                            <OptionRow
                                                key={id}
                                                checked={filters.labelIds.includes(id)}
                                                onToggle={() =>
                                                    onFiltersChange({
                                                        ...filters,
                                                        labelIds: toggleValue(filters.labelIds, id),
                                                    })
                                                }
                                            >
                                                <span className="truncate">{name}</span>
                                            </OptionRow>
                                        ))}
                                </FilterSection>
                            )}
                            {field === 'epicIds' && (
                                <FilterSection
                                    title={t('agile.board.filterEpic')}
                                    empty={epics.length === 0 && !hasNoEpic}
                                >
                                    {epics
                                        .filter(([, epic]) => match(`${epic.key} ${epic.summary}`))
                                        .map(([id, epic]) => (
                                            <OptionRow
                                                key={id}
                                                checked={filters.epicIds.includes(id)}
                                                onToggle={() =>
                                                    onFiltersChange({
                                                        ...filters,
                                                        epicIds: toggleValue(filters.epicIds, id),
                                                    })
                                                }
                                            >
                                                <span
                                                    className="h-2.5 w-2.5 shrink-0 rounded-sm"
                                                    style={{ backgroundColor: epic.color ?? 'var(--accent-fg)' }}
                                                />
                                                <span className="truncate" title={`${epic.key} · ${epic.summary}`}>
                                                    {epic.summary}
                                                </span>
                                            </OptionRow>
                                        ))}
                                    {hasNoEpic && match(t('agile.board.noEpicLane')) && (
                                        <OptionRow
                                            checked={filters.epicIds.includes('none')}
                                            onToggle={() =>
                                                onFiltersChange({
                                                    ...filters,
                                                    epicIds: toggleValue(filters.epicIds, 'none'),
                                                })
                                            }
                                        >
                                            <span className="truncate text-[var(--text-secondary)]">
                                                {t('agile.board.noEpicLane')}
                                            </span>
                                        </OptionRow>
                                    )}
                                </FilterSection>
                            )}
                        </div>
                    </div>
                )}

                {mode === 'advanced' && (
                    <div className="grid min-h-0 gap-4 overflow-y-auto overscroll-contain p-3 md:grid-cols-2">
                        {metadata.teams && (
                            <FilterSection
                                title={t('agile.board.filterTeam')}
                                empty={metadata.teams.length === 0 && !hasNoTeam}
                            >
                                {metadata.teams.map((tm) => (
                                    <OptionRow
                                        key={tm.id}
                                        checked={filters.teamIds.includes(tm.id)}
                                        onToggle={() =>
                                            onFiltersChange({
                                                ...filters,
                                                teamIds: toggleValue(filters.teamIds, tm.id),
                                            })
                                        }
                                    >
                                        <span
                                            className="h-2.5 w-2.5 shrink-0 rounded-full"
                                            style={{ backgroundColor: tm.avatar_color || '#0C66E4' }}
                                        />
                                        <span className="truncate">{tm.name}</span>
                                    </OptionRow>
                                ))}
                                {hasNoTeam && (
                                    <OptionRow
                                        checked={filters.teamIds.includes('none')}
                                        onToggle={() =>
                                            onFiltersChange({
                                                ...filters,
                                                teamIds: toggleValue(filters.teamIds, 'none'),
                                            })
                                        }
                                    >
                                        <span className="truncate text-[var(--text-secondary)]">
                                            {t('agile.board.noTeamLane')}
                                        </span>
                                    </OptionRow>
                                )}
                            </FilterSection>
                        )}

                        {scope !== 'calendar' && (
                            <div className="space-y-2.5">
                                <div className="space-y-1">
                                    <Label className="text-xs text-[var(--text-muted)]">
                                        {t('agile.board.filterFlagged')}
                                    </Label>
                                    <Select
                                        value={filters.flagged}
                                        onValueChange={(v) =>
                                            onFiltersChange({ ...filters, flagged: v as FlaggedFilter })
                                        }
                                    >
                                        <SelectTrigger className="h-8 text-xs" data-testid="board-filter-flagged">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="any">{t('agile.board.filterFlaggedAny')}</SelectItem>
                                            <SelectItem value="flagged">
                                                {t('agile.board.filterFlaggedOnly')}
                                            </SelectItem>
                                            <SelectItem value="unflagged">
                                                {t('agile.board.filterFlaggedUnflagged')}
                                            </SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>

                                {(scope === 'board' || scope === 'backlog') && (
                                    <div className="space-y-1">
                                        <Label className="text-xs text-[var(--text-muted)]">
                                            {t('agile.board.filterBlocked')}
                                        </Label>
                                        <Select
                                            value={filters.blocked}
                                            onValueChange={(v) =>
                                                onFiltersChange({ ...filters, blocked: v as BlockedFilter })
                                            }
                                        >
                                            <SelectTrigger className="h-8 text-xs" data-testid="board-filter-blocked">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="any">{t('agile.board.filterBlockedAny')}</SelectItem>
                                                <SelectItem value="blocked">
                                                    {t('agile.board.filterBlockedOnly')}
                                                </SelectItem>
                                                <SelectItem value="unblocked">
                                                    {t('agile.board.filterBlockedUnblocked')}
                                                </SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </div>
                                )}

                                <div className="space-y-1">
                                    <Label className="text-xs text-[var(--text-muted)]">
                                        {t('agile.board.filterSubtasks')}
                                    </Label>
                                    <Select
                                        value={filters.subtasks}
                                        onValueChange={(v) =>
                                            onFiltersChange({ ...filters, subtasks: v as SubtasksFilter })
                                        }
                                    >
                                        <SelectTrigger className="h-8 text-xs" data-testid="board-filter-subtasks">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="any">{t('agile.board.filterSubtasksAny')}</SelectItem>
                                            <SelectItem value="has_subtasks">
                                                {t('agile.board.filterSubtasksHas')}
                                            </SelectItem>
                                            <SelectItem value="is_subtask">
                                                {t('agile.board.filterSubtasksIs')}
                                            </SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label className="text-xs text-[var(--text-muted)]">
                                        {t('agile.board.filterDue')}
                                    </Label>
                                    <Select
                                        value={filters.due}
                                        onValueChange={(v) => onFiltersChange({ ...filters, due: v as DueFilter })}
                                    >
                                        <SelectTrigger className="h-8 text-xs" data-testid="board-filter-due">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="any">{t('agile.board.filterDueAny')}</SelectItem>
                                            <SelectItem value="overdue">{t('agile.board.filterDueOverdue')}</SelectItem>
                                            <SelectItem value="due_soon">{t('agile.board.filterDueSoon')}</SelectItem>
                                            <SelectItem value="no_due_date">
                                                {t('agile.board.filterDueNone')}
                                            </SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>
                        )}
                    </div>
                )}

                {mode === 'cql' && (
                    <div className="space-y-2.5 p-3">
                        <div className="relative">
                            <div className="flex items-center gap-2">
                                <div className="relative flex-1">
                                    <Input
                                        ref={cqlInputRef}
                                        value={draftCql}
                                        onFocus={() => setShowSuggestions(true)}
                                        onBlur={() => setTimeout(() => setShowSuggestions(false), 160)}
                                        onChange={(e) => {
                                            setDraftCql(e.target.value);
                                            setShowSuggestions(true);
                                        }}
                                        onKeyDown={handleCqlKeyDown}
                                        placeholder={t('agile.board.cqlPlaceholder')}
                                        spellCheck={false}
                                        autoComplete="off"
                                        data-testid="board-filter-cql-input"
                                        className="h-8 pr-8 font-mono text-xs"
                                    />
                                    {draftCql.trim() && (
                                        <span
                                            title={
                                                isValid
                                                    ? t('agile.board.cqlValid')
                                                    : (liveError ?? t('agile.board.cqlInvalid'))
                                            }
                                            className={`absolute top-1/2 right-2.5 -translate-y-1/2 ${
                                                isValid ? 'text-emerald-500' : 'text-[var(--danger-fg)]'
                                            }`}
                                        >
                                            {isValid ? (
                                                <CheckCircle2 className="h-3.5 w-3.5" />
                                            ) : (
                                                <AlertCircle className="h-3.5 w-3.5" />
                                            )}
                                        </span>
                                    )}
                                </div>
                                <Button
                                    type="button"
                                    size="sm"
                                    className="h-8 text-xs"
                                    data-testid="board-filter-cql-apply"
                                    onClick={() => onApplyCql?.(draftCql.trim())}
                                >
                                    {t('agile.board.cqlApply')}
                                </Button>
                                {(draftCql.trim() || cqlQuery.trim()) && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="h-8 text-xs"
                                        data-testid="board-filter-cql-clear"
                                        onClick={() => {
                                            setDraftCql('');
                                            onApplyCql?.('');
                                        }}
                                    >
                                        {t('agile.board.cqlClear')}
                                    </Button>
                                )}
                            </div>

                            {showSuggestions && suggestions.length > 0 && (
                                <div className="absolute left-0 right-0 top-full z-50 mt-1 max-h-48 overflow-y-auto rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-1 shadow-lg">
                                    {suggestions.slice(0, 10).map((s, idx) => (
                                        <button
                                            key={`${s.kind}-${s.label}-${idx}`}
                                            type="button"
                                            onMouseDown={(e) => {
                                                e.preventDefault();
                                                applySuggestion(s);
                                            }}
                                            className={`flex w-full items-center justify-between rounded px-2 py-1 text-left text-xs ${
                                                idx === activeIdx
                                                    ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                                            }`}
                                        >
                                            <span className="font-mono font-medium">{s.label}</span>
                                            <span className="ml-2 text-[10px] uppercase text-[var(--text-muted)]">
                                                {s.kind}
                                            </span>
                                        </button>
                                    ))}
                                </div>
                            )}
                        </div>

                        {(cqlError || (!isValid && liveError)) && (
                            <p
                                className="flex items-center gap-1.5 text-xs text-[var(--danger-fg)]"
                                data-testid="board-filter-cql-error"
                            >
                                <AlertCircle className="h-3.5 w-3.5 shrink-0" />
                                <span>{cqlError || liveError}</span>
                            </p>
                        )}
                    </div>
                )}

                <div className="flex shrink-0 flex-wrap items-center gap-1 border-t border-[var(--border-default)] px-3 py-2">
                    {mode === 'basic' && (
                        <>
                            <p className="basis-full px-1 text-xs text-[var(--text-muted)]">
                                {t('projectUi.sharedHint')}
                            </p>
                            <Button size="sm" variant="ghost" onClick={() => void copyLink()}>
                                {t('projectUi.copyShared')}
                            </Button>
                        </>
                    )}
                    {(mode === 'basic' || savePinnedFilters) && (
                        <Button
                            size="sm"
                            variant="outline"
                            disabled={saving || Boolean(savePinnedFilters && hasUnappliedCql)}
                            onClick={async () => {
                                setSaving(true);
                                const saved = await (savePinnedFilters
                                    ? savePinnedFilters()
                                    : saveFilters(sharedFilters(filters)));
                                if (saved) toast.success(t('projectUi.preferencesSaved'));
                                setSaving(false);
                            }}
                        >
                            {t(savePinnedFilters ? 'projectUi.savePinnedFilters' : 'projectUi.saveShared')}
                        </Button>
                    )}
                    {savePinnedFilters && hasUnappliedCql && (
                        <p className="basis-full px-1 text-xs text-[var(--text-muted)]">
                            {t('projectUi.applyCqlBeforePin')}
                        </p>
                    )}
                    {namedFilterCql ? (
                        <>
                            {scope === 'board' && (
                                <p className="basis-full px-1 text-xs text-[var(--text-muted)]">
                                    {t(
                                        mode === 'cql'
                                            ? 'projectUi.namedQueryScope'
                                            : 'projectUi.namedFilterProjectScope',
                                    )}
                                </p>
                            )}
                            <Button asChild size="sm" variant="outline">
                                <Link href={`/filters?${new URLSearchParams({ new: '1', cql: namedFilterCql })}`}>
                                    {t('search.navigator.saveFilter')}
                                </Link>
                            </Button>
                        </>
                    ) : (
                        <p className="basis-full px-1 text-xs text-[var(--text-muted)]">
                            {t('projectUi.namedFilterUnsupported')}
                        </p>
                    )}
                    <Button asChild size="sm" variant="ghost">
                        <Link href="/filters">{t('search.filters.title')}</Link>
                    </Button>
                    <button
                        type="button"
                        disabled={!canClear}
                        onClick={() => {
                            onFiltersChange({ ...EMPTY_FILTERS, text: filters.text });
                            if (cqlQuery.trim()) {
                                setDraftCql('');
                                onApplyCql?.('');
                            }
                        }}
                        className="ml-auto rounded px-2 py-1 text-sm font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
                    >
                        {t('agile.board.clearFilters')}
                    </button>
                </div>
            </PopoverContent>
        </Popover>
    );
}
