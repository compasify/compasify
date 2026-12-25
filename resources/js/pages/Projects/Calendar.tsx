import {
    DndContext,
    type DragEndEvent,
    DragOverlay,
    type DragStartEvent,
    PointerSensor,
    pointerWithin,
    useDraggable,
    useDroppable,
    useSensor,
    useSensors,
} from '@dnd-kit/core';
import { Head, Link, router, usePage } from '@inertiajs/react';
import {
    Calendar as CalendarIcon,
    CalendarSync,
    ChevronLeft,
    ChevronRight,
    Clock,
    GripVertical,
    Inbox,
    Plus,
    Rocket,
    X,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { type BoardFilters, EMPTY_FILTERS, hasAnyFilter } from '@/components/boards/boardView';
import { BoardToolbar } from '@/components/boards/BoardToolbar';
import { ToolbarToggle } from '@/components/boards/ToolbarToggle';
import { CalendarDayMenu, type CalendarDayMenuTarget } from '@/components/calendar/CalendarDayMenu';
import { CalendarMonthPicker } from '@/components/calendar/CalendarMonthPicker';
import { CalendarSyncDialog } from '@/components/calendar/CalendarSyncDialog';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { openIssuePreview } from '@/components/issues/ProjectIssuePreview';
import { useIssueActionMenu } from '@/components/issues/useIssueActionMenu';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { ViewSettingsPanel } from '@/components/projects/ViewSettingsPanel';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import {
    useProjectPreferences,
    useProjectViewPreferences,
    type ProjectViewSettings,
} from '@/hooks/useProjectPreferences';
import { useTranslation } from '@/i18n';
import { openIssueCreate } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import { childIssueTypeId, issueTypesForProject } from '@/lib/project-issue-types';
import {
    buildCalendarGrid,
    type CalendarDayCell,
    computeDroppedIssueDates,
    type DateRange,
    resizeIssueDates,
    addDays,
    filtersToQueryParams,
    fitWeekLanes,
    formatIsoDateUtc,
    getReleaseMilestoneDate,
    hasCalendarFilterInQuery,
    isWeekendOnly,
    layoutWeekSegments,
    mapSprintRange,
    matchesCalendarFilters,
    navigateAnchorDate,
    normalizeIssueDateRange,
    packWeekLanes,
    parseIsoDateUtc,
    queryParamsToFilters,
    type WeekSpanSegment,
} from '@/lib/views/calendarUtils';
import type { SharedPageProps } from '@/types/auth';
import type {
    CalendarIssueDto,
    CalendarReleaseDto,
    CalendarSprintDto,
    CalendarViewMode,
    ProjectCalendarPageProps,
} from '@/types/views';
import { getInitials } from '@/lib/utils';

function extractErrorMessage(body: unknown, fallback: string): string {
    if (body && typeof body === 'object') {
        const record = body as Record<string, unknown>;
        if (typeof record.message === 'string' && record.message.trim()) return record.message;
        if (typeof record.error === 'string' && record.error.trim()) return record.error;
        if (record.errors && typeof record.errors === 'object') {
            const first = Object.values(record.errors as Record<string, unknown>)[0];
            if (Array.isArray(first) && typeof first[0] === 'string') return first[0];
            if (typeof first === 'string') return first;
        }
    }
    return fallback;
}

function DayDropBackdrop({
    day,
    selected,
    dayOff,
    createLabel,
    onCreate,
}: {
    day: CalendarDayCell;
    selected: boolean;
    dayOff: boolean;
    createLabel: string;
    /** Left out for people who cannot create issues here. */
    onCreate?: () => void;
}) {
    const { setNodeRef, isOver } = useDroppable({
        id: `day-${day.date}`,
        data: { date: day.date },
    });

    return (
        <div
            ref={setNodeRef}
            data-calendar-date={day.date}
            data-testid={`calendar-day-${day.date}`}
            className={`group/day relative border-r border-[var(--border-subtle)] last:border-r-0 transition-colors ${
                isOver || selected
                    ? 'bg-[var(--accent-subtle)]/70 ring-1 ring-inset ring-[var(--accent-primary)]'
                    : dayOff
                      ? 'bg-[var(--warning-bg)] hover:bg-[color-mix(in_srgb,var(--warning-fg)_12%,var(--warning-bg))]'
                      : day.isToday
                        ? 'bg-[var(--accent-subtle)]/25 hover:bg-[var(--accent-subtle)]/70'
                        : day.inCurrentMonth
                          ? day.isWeekend
                              ? 'bg-[var(--bg-surface)]/45 hover:bg-[var(--bg-hover)]/60'
                              : 'bg-[var(--bg-canvas)] hover:bg-[var(--bg-hover)]/60'
                          : 'bg-[var(--bg-subtle)]/55 hover:bg-[var(--bg-hover)]/80'
            }`}
        >
            {onCreate && (
                <button
                    type="button"
                    onPointerDown={(event) => event.stopPropagation()}
                    onClick={onCreate}
                    aria-label={createLabel}
                    title={createLabel}
                    data-testid={`calendar-quick-create-${day.date}`}
                    className="absolute top-1 right-1.5 flex h-5 w-5 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] opacity-0 transition-opacity group-hover/day:opacity-100 hover:bg-[var(--bg-canvas)] hover:text-[var(--text-primary)] focus-visible:opacity-100 focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                >
                    <Plus className="h-3.5 w-3.5" />
                </button>
            )}
        </div>
    );
}

type OpenIssueMenu = (event: React.MouseEvent<HTMLElement>, issue: CalendarIssueDto) => void;
type ResizeHandler = (issue: CalendarIssueDto, edge: 'start' | 'end', date: string) => void;
type CalendarColor = NonNullable<ProjectViewSettings['calendarColor']>;

function ResizeHandle({
    issue,
    edge,
    onResize,
    weekends,
}: {
    issue: CalendarIssueDto;
    edge: 'start' | 'end';
    onResize: ResizeHandler;
    weekends: boolean;
}) {
    const { t } = useTranslation();
    const { attributes, listeners, setNodeRef } = useDraggable({
        id: `resize-${edge}-${issue.id}`,
        data: { issue, edge },
    });
    const date = (edge === 'start' ? issue.start_date : issue.due_date) ?? issue.start_date ?? issue.due_date;
    const label = `${t(edge === 'start' ? 'projectUi.resizeStart' : 'projectUi.resizeEnd')} · ${issue.key} · ${date}`;
    return (
        <Tooltip delayDuration={200}>
            <TooltipTrigger asChild>
                <button
                    ref={setNodeRef}
                    type="button"
                    {...attributes}
                    {...listeners}
                    aria-label={label}
                    className={`absolute inset-y-0 z-10 w-1.5 touch-none cursor-ew-resize rounded-sm bg-[var(--accent-primary)] opacity-0 group-hover/bar:opacity-60 focus-visible:opacity-100 ${edge === 'start' ? 'left-0' : 'right-0'}`}
                    onKeyDown={(event) => {
                        if (!date || !['ArrowLeft', 'ArrowRight'].includes(event.key)) return;
                        event.preventDefault();
                        event.stopPropagation();
                        const step = event.key === 'ArrowLeft' ? -1 : 1;
                        let target = addDays(date, step);
                        while (!weekends && [0, 6].includes(parseIsoDateUtc(target).getUTCDay()))
                            target = addDays(target, step);
                        onResize(issue, edge, target);
                    }}
                />
            </TooltipTrigger>
            <TooltipContent>
                {label}
                <br />
                {t('projectUi.resizeHint')}
            </TooltipContent>
        </Tooltip>
    );
}

function DraggableCalendarIssueBar({
    onResize,
    weekends,
    segment,
    sourceDate,
    showKey,
    issue,
    canEdit,
    startsBeforeWeek,
    endsAfterWeek,
    colorBy,
    overdue,
    onOpenMenu,
}: {
    issue: CalendarIssueDto;
    canEdit: boolean;
    startsBeforeWeek: boolean;
    showKey: boolean;
    endsAfterWeek: boolean;
    onResize: ResizeHandler;
    weekends: boolean;
    segment: number;
    sourceDate: string;
    colorBy: CalendarColor;
    overdue: boolean;
    onOpenMenu: OpenIssueMenu;
}) {
    const { t } = useTranslation();
    const { listeners, setNodeRef, isDragging } = useDraggable({
        id: `cal-issue-${issue.id}-${segment}`,
        data: { issue, sourceDate },
        disabled: !canEdit,
    });

    const color =
        colorBy === 'priority' ? issue.priority.color : colorBy === 'type' ? issue.issue_type.color : undefined;
    const style = {
        boxShadow: color ? `inset 3px 0 ${color}` : undefined,
    };

    const statusTint =
        colorBy !== 'status' && color
            ? 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
            : issue.status.category === 'done'
              ? 'border-[var(--status-done-fg)]/30 bg-[var(--status-done-bg)] text-[var(--status-done-fg)] hover:bg-[color-mix(in_srgb,var(--status-done-fg)_15%,var(--status-done-bg))]'
              : issue.status.category === 'in_progress'
                ? 'border-[var(--status-in-progress-fg)]/30 bg-[var(--status-in-progress-bg)] text-[var(--status-in-progress-fg)] hover:bg-[color-mix(in_srgb,var(--status-in-progress-fg)_15%,var(--status-in-progress-bg))]'
                : 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]';

    return (
        <div
            ref={setNodeRef}
            style={style}
            {...listeners}
            onContextMenu={(event) => onOpenMenu(event, issue)}
            data-issue-menu-row=""
            data-testid={`calendar-issue-${issue.key}`}
            className={`group/bar relative pointer-events-auto flex h-[22px] items-center data-[menu-open]:border-[var(--accent-primary)] ${canEdit ? 'cursor-grab touch-none' : ''} gap-1.5 border px-1.5 text-[11px] font-medium shadow-2xs transition ${statusTint} ${
                startsBeforeWeek ? 'rounded-l-none border-l-0' : 'rounded-l-md'
            } ${endsAfterWeek ? 'rounded-r-none border-r-0' : 'rounded-r-md'} ${
                isDragging ? 'opacity-40' : 'hover:border-[var(--accent-primary)]'
            }`}
        >
            {canEdit && !startsBeforeWeek && (
                <ResizeHandle edge="start" issue={issue} onResize={onResize} weekends={weekends} />
            )}
            {canEdit && !endsAfterWeek && (
                <ResizeHandle edge="end" issue={issue} onResize={onResize} weekends={weekends} />
            )}
            <IssueTypeIcon
                slug={issue.issue_type.slug}
                icon={issue.issue_type.icon}
                color={issue.issue_type.color}
                size={12}
            />
            <PriorityIcon slug={issue.priority.slug} color={issue.priority.color} size={11} />
            <Link
                href={`/browse/${issue.key}`}
                data-issue-preview={issue.id}
                draggable={false}
                className="min-w-0 flex-1 truncate hover:underline"
                title={`${issue.key}: ${issue.summary}`}
            >
                {showKey && <span className="mr-1">{issue.key}</span>}
                <span>{issue.summary}</span>
            </Link>
            {overdue && (
                <Clock className="size-3 shrink-0 text-[var(--danger-fg)]" aria-label={t('agile.board.overdue')} />
            )}
            {issue.assignee && (
                <Avatar className="h-4 w-4 shrink-0">
                    {issue.assignee.avatar_url && (
                        <AvatarImage src={issue.assignee.avatar_url} alt={issue.assignee.name} />
                    )}
                    <AvatarFallback className="bg-[var(--accent-primary)] text-[8px] text-white">
                        {getInitials(issue.assignee.name)}
                    </AvatarFallback>
                </Avatar>
            )}
        </div>
    );
}

function UnscheduledDraggableItem({
    issue,
    canEdit,
    onOpenMenu,
}: {
    issue: CalendarIssueDto;
    canEdit: boolean;
    onOpenMenu: OpenIssueMenu;
}) {
    const { listeners, setNodeRef, isDragging } = useDraggable({
        id: `unscheduled-issue-${issue.id}`,
        data: { issue },
        disabled: !canEdit,
    });

    return (
        <div
            ref={setNodeRef}
            {...listeners}
            onContextMenu={(event) => onOpenMenu(event, issue)}
            data-issue-menu-row=""
            data-testid={`unscheduled-issue-${issue.key}`}
            className={`rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] p-2.5 text-xs shadow-2xs transition-colors select-none data-[menu-open]:border-[var(--accent-primary)] ${
                canEdit ? 'cursor-grab' : ''
            } ${isDragging ? 'opacity-40' : 'hover:border-[var(--accent-primary)] hover:bg-[var(--bg-hover)]'}`}
        >
            <div className="flex items-start gap-2">
                {canEdit && (
                    <span className="mt-0.5 shrink-0 touch-none text-[var(--text-muted)]" aria-hidden="true">
                        <GripVertical className="h-3.5 w-3.5" />
                    </span>
                )}
                <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex items-center gap-1.5">
                        <IssueTypeIcon
                            slug={issue.issue_type.slug}
                            icon={issue.issue_type.icon}
                            color={issue.issue_type.color}
                            size={13}
                        />
                        <Link
                            href={`/browse/${issue.key}`}
                            data-issue-preview={issue.id}
                            draggable={false}
                            className="font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                        >
                            {issue.key}
                        </Link>
                        <PriorityIcon slug={issue.priority.slug} color={issue.priority.color} size={12} />
                    </div>
                    <p className="line-clamp-2 font-medium text-[var(--text-primary)]">{issue.summary}</p>
                    <div className="flex items-center justify-between gap-2 pt-0.5">
                        <StatusBadge
                            name={issue.status.name}
                            category={issue.status.category}
                            className="text-[10px]"
                        />
                        {issue.assignee && (
                            <span className="truncate text-[11px] text-[var(--text-muted)]">{issue.assignee.name}</span>
                        )}
                    </div>
                </div>
            </div>
        </div>
    );
}

/** Takes issues dragged off the calendar, which clears their dates. */
function UnscheduledDrawer({ children }: { children: React.ReactNode }) {
    const { setNodeRef, isOver } = useDroppable({ id: 'unscheduled', data: { unschedule: true } });
    return (
        <aside
            ref={setNodeRef}
            data-testid="calendar-unscheduled-drawer"
            className={`flex min-h-0 w-72 shrink-0 flex-col rounded-xl border bg-[var(--bg-surface)] p-3 shadow-sm ${
                isOver ? 'border-[var(--accent-primary)]' : 'border-[var(--border-default)]'
            }`}
        >
            {children}
        </aside>
    );
}

type CalendarEntry =
    | { kind: 'release'; release: CalendarReleaseDto }
    | { kind: 'sprint'; sprint: CalendarSprintDto }
    | { kind: 'issue'; issue: CalendarIssueDto };

function entryRange(entry: CalendarEntry): DateRange | null {
    if (entry.kind === 'issue') return normalizeIssueDateRange(entry.issue);
    if (entry.kind === 'sprint') return mapSprintRange(entry.sprint);
    const date = getReleaseMilestoneDate(entry.release);
    return date ? { start: date, end: date } : null;
}

function entryKey(entry: CalendarEntry): string {
    if (entry.kind === 'issue') return `issue-${entry.issue.id}`;
    return entry.kind === 'sprint' ? `sprint-${entry.sprint.id}` : `release-${entry.release.id}`;
}

// Pixel heights of a month row: the day number, and one bar with the gap under it.
const DAY_HEADER = 28;
const LANE = 24;
const MIN_WEEK_ROW = DAY_HEADER + LANE * 2;
const UNSCHEDULED = { start_date: null, due_date: null };

export default function ProjectCalendar(props: ProjectCalendarPageProps) {
    const { scope } = useProjectViewPreferences(props.project.id, 'calendar');
    return <CalendarView key={`${props.project.id}:${scope}`} {...props} />;
}

function CalendarView({
    project,
    view: initialView,
    anchorDate: initialAnchorDate,
    issues: initialIssues,
    sprints,
    releases,
    metadata,
    permissions,
}: ProjectCalendarPageProps) {
    const { t, locale } = useTranslation();
    const [issues, setIssues] = useState<CalendarIssueDto[]>(initialIssues);
    const [viewMode, setViewMode] = useState<CalendarViewMode>(initialView);
    const [anchorDate, setAnchorDate] = useState<string>(initialAnchorDate);
    const [todayDate, setTodayDate] = useState<string>(initialAnchorDate);
    const { pin, scope, unavailable, preferences, settings, save } = useProjectViewPreferences(project.id, 'calendar');
    const pinnedId = unavailable ? scope : pin?.id;
    const { save: saveProjectPreferences } = useProjectPreferences(project.id);
    const [display, setDisplay] = useState<
        Pick<ProjectViewSettings, 'weekends' | 'showKey' | 'showSprints' | 'showReleases' | 'calendarColor'>
    >({});
    const {
        weekends = false,
        showKey = true,
        showSprints = true,
        showReleases = true,
        calendarColor = 'status',
    } = { ...(pin ? {} : preferences), ...settings, ...display };
    const pendingDisplay = useRef(new Map<keyof typeof display, Promise<boolean>>());
    async function changeDisplay<K extends keyof typeof display>(key: K, value: (typeof display)[K]) {
        const patch = { [key]: value };
        setDisplay((current) => ({ ...current, ...patch }));
        const pending = save(patch);
        pendingDisplay.current.set(key, pending);
        await pending;
        if (pendingDisplay.current.get(key) !== pending) return;
        pendingDisplay.current.delete(key);
        setDisplay((current) => {
            const next = { ...current };
            delete next[key];
            return next;
        });
    }
    const currentUserId = usePage<SharedPageProps>().props.auth?.user?.id ?? null;
    const [dayMenu, setDayMenu] = useState<CalendarDayMenuTarget | null>(null);
    const [dayListDate, setDayListDate] = useState<string | null>(null);
    const columns = weekends ? 'grid-cols-7' : 'grid-cols-5';
    const [unscheduledOpen, setUnscheduledOpen] = useState(false);
    const [activeDragIssue, setActiveDragIssue] = useState<CalendarIssueDto | null>(null);
    const [filters, setFilters] = useState<BoardFilters>(EMPTY_FILTERS);
    const [filtersHydrated, setFiltersHydrated] = useState(false);
    const [dayOffDate, setDayOffDate] = useState('');
    const [savingDaysOff, setSavingDaysOff] = useState(false);
    const daysOff = preferences.daysOff ?? [];
    async function saveDaysOff(next: string[]) {
        setSavingDaysOff(true);
        if (await saveProjectPreferences({ daysOff: next })) setDayOffDate('');
        setSavingDaysOff(false);
    }

    const rangeStart = useRef<{ pointerId: number; date: string } | null>(null);
    const [selectedRange, setSelectedRange] = useState<{ start: string; end: string } | null>(null);
    function rangeTarget(event: React.PointerEvent) {
        return document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>('[data-calendar-date]')
            ?.dataset.calendarDate;
    }
    function clearRange() {
        rangeStart.current = null;
        setSelectedRange(null);
    }

    const creatableTypes = useMemo(() => metadata.issueTypes.filter((it) => !it.is_subtask), [metadata.issueTypes]);
    const defaultTypeId = useMemo(() => {
        const preferred =
            creatableTypes.find((it) => it.slug === 'task') ??
            creatableTypes.find((it) => it.slug === 'story') ??
            creatableTypes[0];
        return preferred ? String(preferred.id) : '';
    }, [creatableTypes]);
    const defaultPriorityId = useMemo(() => {
        const def = metadata.priorities.find((p) => p.is_default) ?? metadata.priorities[0];
        return def ? String(def.id) : '';
    }, [metadata.priorities]);

    const [quickCreateDate, setQuickCreateDate] = useState<string | null>(null);
    const [quickSummary, setQuickSummary] = useState('');
    const [quickTypeId, setQuickTypeId] = useState(defaultTypeId);
    const [quickPriorityId, setQuickPriorityId] = useState(defaultPriorityId);
    const [quickAssigneeId, setQuickAssigneeId] = useState('unassigned');
    const [quickStartDate, setQuickStartDate] = useState('');
    const [quickDueDate, setQuickDueDate] = useState('');
    const [quickSubmitting, setQuickSubmitting] = useState(false);
    const filterReloadTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

    useEffect(() => {
        return () => {
            if (filterReloadTimerRef.current !== null) {
                clearTimeout(filterReloadTimerRef.current);
                filterReloadTimerRef.current = null;
            }
        };
    }, []);

    useEffect(() => {
        setIssues(initialIssues);
    }, [initialIssues]);

    useEffect(() => {
        setViewMode(initialView);
    }, [initialView]);

    useEffect(() => {
        setAnchorDate(initialAnchorDate);
    }, [initialAnchorDate]);

    useEffect(() => {
        if (typeof window === 'undefined') return;
        setTodayDate(formatIsoDateUtc(new Date()));
    }, []);

    const syncUrlWithState = useCallback((nextView: CalendarViewMode, nextDate: string, nextFilters: BoardFilters) => {
        if (typeof window === 'undefined') return;
        const url = new URL(window.location.href);
        url.searchParams.set('view', nextView);
        url.searchParams.set('date', nextDate);
        url.searchParams.set('shared', '1');
        for (const key of ['q', 'assignee', 'type', 'priority', 'label', 'epic', 'status']) {
            url.searchParams.delete(key);
        }
        const qp = filtersToQueryParams(nextFilters);
        for (const [k, v] of Object.entries(qp)) {
            url.searchParams.set(k, v);
        }
        window.history.replaceState(window.history.state, '', url.toString());
    }, []);

    useEffect(() => {
        if (typeof window === 'undefined') return;
        if (
            hasCalendarFilterInQuery(window.location.search) ||
            new URLSearchParams(window.location.search).has('shared')
        ) {
            const fromQuery = queryParamsToFilters(window.location.search);
            const merged: BoardFilters = { ...EMPTY_FILTERS, ...fromQuery };
            setFilters(merged);
        } else {
            const stored = settings.filters ?? preferences.filters;
            const merged: BoardFilters = { ...EMPTY_FILTERS, ...stored };
            setFilters(merged);
            if (hasAnyFilter(merged)) {
                syncUrlWithState(initialView, initialAnchorDate, merged);
            }
        }
        setFiltersHydrated(true);
    }, [project.id, initialView, initialAnchorDate, syncUrlWithState, settings.filters, preferences.filters]);

    const reloadCalendarIssues = useCallback(
        (nextView: CalendarViewMode, nextDate: string, nextFilters: BoardFilters) => {
            const params: Record<string, string> = {
                view: nextView,
                date: nextDate,
                shared: '1',
                ...(pinnedId !== undefined ? { pinned: pinnedId } : {}),
                ...filtersToQueryParams(nextFilters),
            };
            router.get(`/projects/${project.id}/calendar`, params, {
                preserveState: true,
                preserveScroll: true,
                replace: true,
                only: ['issues'],
            });
        },
        [project.id, pinnedId],
    );

    const updateFilters = (next: BoardFilters, options?: { debounce?: boolean }) => {
        setFilters(next);
        if (filtersHydrated) {
            syncUrlWithState(viewMode, anchorDate, next);
            if (filterReloadTimerRef.current !== null) {
                clearTimeout(filterReloadTimerRef.current);
                filterReloadTimerRef.current = null;
            }
            if (options?.debounce) {
                if (typeof window !== 'undefined') {
                    filterReloadTimerRef.current = setTimeout(() => {
                        filterReloadTimerRef.current = null;
                        reloadCalendarIssues(viewMode, anchorDate, next);
                    }, 250);
                }
            } else {
                reloadCalendarIssues(viewMode, anchorDate, next);
            }
        }
    };

    const navigateCalendar = (nextView: CalendarViewMode, nextDate: string) => {
        if (filterReloadTimerRef.current !== null) {
            clearTimeout(filterReloadTimerRef.current);
            filterReloadTimerRef.current = null;
        }
        setViewMode(nextView);
        setAnchorDate(nextDate);
        if (nextView !== viewMode) void save({ calendarMode: nextView });
        const params: Record<string, string> = {
            view: nextView,
            date: nextDate,
            shared: '1',
            ...(pinnedId !== undefined ? { pinned: pinnedId } : {}),
            ...filtersToQueryParams(filters),
        };
        router.get(`/projects/${project.id}/calendar`, params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    const [syncDialogOpen, setSyncDialogOpen] = useState(false);
    const filteredIssues = useMemo(
        () => issues.filter((iss) => matchesCalendarFilters(iss, filters)),
        [issues, filters],
    );

    const scheduledIssues = useMemo(
        () => filteredIssues.filter((iss) => Boolean(iss.start_date || iss.due_date)),
        [filteredIssues],
    );
    const unscheduledIssues = useMemo(
        () =>
            filteredIssues
                .filter((iss) => !iss.start_date && !iss.due_date)
                .sort((a, b) => Number(a.status.category === 'done') - Number(b.status.category === 'done')),
        [filteredIssues],
    );

    const grid = useMemo(() => {
        const full = buildCalendarGrid(viewMode, anchorDate, todayDate);
        if (weekends) return full;
        const weeks = full.weeks
            .map((week) => week.slice(0, 5))
            .filter((week) => viewMode === 'week' || week.some((day) => day.inCurrentMonth));
        return { ...full, weeks, rangeEnd: weeks[weeks.length - 1][4].date };
    }, [viewMode, anchorDate, todayDate, weekends]);

    const entries = useMemo<CalendarEntry[][]>(
        () => [
            showReleases ? releases.map((release) => ({ kind: 'release', release })) : [],
            showSprints ? sprints.map((sprint) => ({ kind: 'sprint', sprint })) : [],
            scheduledIssues.map((issue) => ({ kind: 'issue', issue })),
        ],
        [showReleases, releases, showSprints, sprints, scheduledIssues],
    );
    const weekLanes = useMemo(() => {
        const byKind = entries.map((list) => layoutWeekSegments(list, entryRange, grid.weeks));
        return grid.weeks.map((_, week) => packWeekLanes(byKind.flatMap((weeks) => weeks[week])));
    }, [entries, grid.weeks]);
    const entriesOn = (date: string) =>
        entries.flat().filter((entry) => {
            const range = entryRange(entry);
            return range !== null && range.start <= date && date <= range.end;
        });
    const hiddenWeekendCount = useMemo(() => {
        if (weekends) return 0;
        const lastDay = addDays(grid.rangeEnd, 2);
        return scheduledIssues.filter((issue) => {
            const range = normalizeIssueDateRange(issue);
            return range && isWeekendOnly(range) && range.start >= grid.rangeStart && range.end <= lastDay;
        }).length;
    }, [weekends, scheduledIssues, grid.rangeStart, grid.rangeEnd]);

    // A month shows as many bars per day as the screen has room for; a week shows them all.
    const scrollRef = useRef<HTMLDivElement>(null);
    const weekdaysRef = useRef<HTMLDivElement>(null);
    const [weeksHeight, setWeeksHeight] = useState(0);
    useEffect(() => {
        const element = scrollRef.current;
        if (!element) return;
        const observer = new ResizeObserver(() =>
            setWeeksHeight(element.clientHeight - (weekdaysRef.current?.offsetHeight ?? 0)),
        );
        observer.observe(element);
        return () => observer.disconnect();
    }, []);
    const weekRowHeight = Math.max(MIN_WEEK_ROW, weeksHeight / grid.weeks.length);
    const laneCapacity = viewMode === 'week' ? Infinity : Math.floor((weekRowHeight - DAY_HEADER) / LANE);

    const weekdayHeaders = useMemo(() => {
        const fmt = new Intl.DateTimeFormat(locale === 'vi' ? 'vi-VN' : 'en-US', {
            weekday: 'short',
            timeZone: 'UTC',
        });
        return Array.from({ length: 7 }, (_, i) => {
            // 2026-12-07 is a Monday
            const d = new Date(Date.UTC(2026, 11, 7 + i));
            return fmt.format(d);
        });
    }, [locale]);

    const headerLabel = useMemo(() => {
        const dt = parseIsoDateUtc(anchorDate);
        if (viewMode === 'week') {
            const fmt = new Intl.DateTimeFormat(locale === 'vi' ? 'vi-VN' : 'en-US', {
                month: 'short',
                day: 'numeric',
                // The current year goes without saying, and the toolbar stays on one row.
                year: grid.rangeEnd.slice(0, 4) === todayDate.slice(0, 4) ? undefined : 'numeric',
                timeZone: 'UTC',
            });
            return fmt.formatRange(parseIsoDateUtc(grid.rangeStart), parseIsoDateUtc(grid.rangeEnd));
        }
        return new Intl.DateTimeFormat(locale === 'vi' ? 'vi-VN' : 'en-US', {
            month: 'short',
            year: 'numeric',
            timeZone: 'UTC',
        }).format(dt);
    }, [anchorDate, viewMode, grid.rangeStart, grid.rangeEnd, locale, todayDate]);

    const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }));

    const dragSourceDate = useRef<string | undefined>(undefined);
    const handleDragStart = (event: DragStartEvent) => {
        const data = event.active.data.current;
        const iss = data?.issue as CalendarIssueDto | undefined;
        dragSourceDate.current = data?.sourceDate;
        const pointer = event.activatorEvent;
        if (data?.sourceDate && pointer instanceof MouseEvent) {
            const day = document
                .elementsFromPoint(pointer.clientX, pointer.clientY)
                .find(
                    (element): element is HTMLElement =>
                        element instanceof HTMLElement && Boolean(element.dataset.calendarDate),
                );
            dragSourceDate.current = day?.dataset.calendarDate ?? data.sourceDate;
        }
        if (iss) setActiveDragIssue(iss);
    };

    const updatingDates = useRef(new Set<number>());
    const handleDragEnd = (event: DragEndEvent) => {
        setActiveDragIssue(null);
        const { active, over } = event;
        if (!over || !permissions.canEdit) return;
        const dragged = active.data.current?.issue as CalendarIssueDto | undefined;
        const edge = active.data.current?.edge;
        if (dragged && over.data.current?.unschedule) {
            if (!edge) void saveDates(dragged, UNSCHEDULED);
            return;
        }
        const targetDate = over.data.current?.date as string | undefined;
        if (!dragged || !targetDate) return;

        void saveDates(
            dragged,
            edge === 'start' || edge === 'end'
                ? resizeIssueDates(dragged, edge, targetDate)
                : computeDroppedIssueDates(
                      dragged,
                      targetDate,
                      dragSourceDate.current ?? active.data.current?.sourceDate,
                  ),
        );
    };
    const saveDates = async (dragged: CalendarIssueDto, nextDates: ReturnType<typeof computeDroppedIssueDates>) => {
        if (!permissions.canEdit || updatingDates.current.has(dragged.id)) return;
        if (nextDates.start_date === dragged.start_date && nextDates.due_date === dragged.due_date) {
            return;
        }

        updatingDates.current.add(dragged.id);
        const rollback = () =>
            setIssues((current) =>
                current.map((item) =>
                    item.id === dragged.id &&
                    item.start_date === nextDates.start_date &&
                    item.due_date === nextDates.due_date
                        ? { ...item, start_date: dragged.start_date, due_date: dragged.due_date }
                        : item,
                ),
            );
        setIssues((prev) =>
            prev.map((item) =>
                item.id === dragged.id
                    ? { ...item, start_date: nextDates.start_date, due_date: nextDates.due_date }
                    : item,
            ),
        );

        try {
            const res = await fetch(`/issues/${dragged.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    ...nextDates,
                    expected_start_date: dragged.start_date,
                    expected_due_date: dragged.due_date,
                }),
            });
            if (!res.ok) {
                const body = await res.json().catch(() => null);
                rollback();
                toast.error(extractErrorMessage(body, t('views.calendar.dateUpdateFailed')));
                if (res.status === 409) router.reload({ only: ['issues'] });
                return;
            }
            const cleared = !nextDates.start_date && !nextDates.due_date;
            toast.success(
                t(cleared ? 'views.calendar.unscheduledDone' : 'views.calendar.dateUpdated', { key: dragged.key }),
            );
        } catch {
            rollback();
            toast.error(t('views.calendar.dateUpdateFailed'));
        } finally {
            updatingDates.current.delete(dragged.id);
        }
    };

    const openQuickCreateForDay = (dayDate: string, dueDate = dayDate) => {
        setQuickCreateDate(dayDate);
        setQuickSummary('');
        setQuickTypeId(defaultTypeId);
        setQuickPriorityId(defaultPriorityId);
        setQuickAssigneeId('unassigned');
        setQuickStartDate(dayDate);
        setQuickDueDate(dueDate);
    };

    const submitQuickCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!permissions.canCreate || !quickSummary.trim() || !quickTypeId || quickSubmitting) return;
        if (quickStartDate && quickDueDate && quickStartDate > quickDueDate) {
            toast.error(t('projectScheduling.dateOrder'));
            return;
        }
        setQuickSubmitting(true);
        const draft = {
            issue_type_id: Number(quickTypeId),
            summary: quickSummary.trim(),
            priority_id: quickPriorityId ? Number(quickPriorityId) : undefined,
            assignee_id: quickAssigneeId === 'unassigned' ? null : Number(quickAssigneeId),
            start_date: quickStartDate || null,
            due_date: quickDueDate || null,
        };
        try {
            const res = await fetch(`/projects/${project.id}/issues`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify(draft),
            });
            if (!res.ok) {
                const body = await res.json().catch(() => null);
                if (body?.errors?.custom_fields) {
                    setQuickCreateDate(null);
                    openIssueCreate({ ...draft, projectId: project.id, redirect_back: true });
                    return;
                }
                toast.error(extractErrorMessage(body, t('views.calendar.dateUpdateFailed')));
                return;
            }
            const created = (await res.json().catch(() => ({}))) as { key?: string };
            toast.success(t('views.calendar.created', { key: created.key ?? '' }));
            setQuickCreateDate(null);
            setQuickSummary('');
            router.reload({ only: ['issues'] });
        } catch {
            toast.error(t('views.calendar.dateUpdateFailed'));
        } finally {
            setQuickSubmitting(false);
        }
    };

    const { openMenu, menu: issueMenu } = useIssueActionMenu<CalendarIssueDto>({
        projectId: project.id,
        permissions,
        options: metadata,
        screenFields: metadata,
        currentUserId,
        childTypeFor: (issue) =>
            childIssueTypeId(
                issueTypesForProject([project], [...metadata.issueTypes, ...metadata.subtaskTypes], project.id),
                issue.issue_type,
            ),
        onChanged: () => router.reload({ only: ['issues'] }),
        onAction: (issue, action) => {
            if (action.type !== 'open' && action.type !== 'detail') return false;
            const fullUrl = `/browse/${issue.key}`;
            if (action.type === 'open' && preferences.issueMode === 'page') router.visit(fullUrl);
            else openIssuePreview({ id: issue.id, fullUrl, action: action.type === 'detail' ? action.action : null });
            return true;
        },
    });
    const openIssueMenu: OpenIssueMenu = (event, issue) => {
        const from = issue.start_date ?? issue.due_date;
        const moveTo = (date: string, source = from ?? undefined) =>
            void saveDates(issue, computeDroppedIssueDates(issue, date, source));
        const today = formatIsoDateUtc(new Date());
        openMenu(event, issue, {
            boardHref: `/projects/${project.id}/board?q=${encodeURIComponent(issue.key)}`,
            extra: permissions.canEdit && (
                <DropdownMenuSub>
                    <DropdownMenuSubTrigger data-testid="calendar-menu-reschedule">
                        {t('views.calendar.reschedule')}
                    </DropdownMenuSubTrigger>
                    <DropdownMenuSubContent>
                        <DropdownMenuItem onSelect={() => moveTo(today)}>
                            {t('views.calendar.moveToToday')}
                        </DropdownMenuItem>
                        <DropdownMenuItem onSelect={() => moveTo(addDays(today, 1))}>
                            {t('views.calendar.moveToTomorrow')}
                        </DropdownMenuItem>
                        {from && (
                            <>
                                <DropdownMenuItem onSelect={() => moveTo(addDays(from, 7))}>
                                    {t('views.calendar.moveOneWeek')}
                                </DropdownMenuItem>
                                <DropdownMenuSeparator />
                                <DropdownMenuItem
                                    data-testid="calendar-menu-unschedule"
                                    onSelect={() => void saveDates(issue, UNSCHEDULED)}
                                >
                                    {t('views.calendar.unschedule')}
                                </DropdownMenuItem>
                            </>
                        )}
                    </DropdownMenuSubContent>
                </DropdownMenuSub>
            ),
        });
    };

    const shortDate = (date: string) =>
        parseIsoDateUtc(date).toLocaleDateString(locale === 'vi' ? 'vi-VN' : 'en-US', {
            day: 'numeric',
            month: 'short',
            timeZone: 'UTC',
        });
    const dayLabel = (date: string) =>
        parseIsoDateUtc(date).toLocaleDateString(locale === 'vi' ? 'vi-VN' : 'en-US', {
            weekday: 'long',
            day: 'numeric',
            month: 'long',
            timeZone: 'UTC',
        });
    const isOverdue = (issue: CalendarIssueDto) =>
        Boolean(issue.due_date && issue.due_date.slice(0, 10) < todayDate && issue.status.category !== 'done');

    const renderEntry = (entry: CalendarEntry, segment?: WeekSpanSegment<CalendarEntry>) => {
        const before = segment?.startsBeforeWeek ?? false;
        const after = segment?.endsAfterWeek ?? false;
        if (entry.kind === 'release') {
            const label = t('views.calendar.releaseMilestone', { name: entry.release.name });
            return (
                <Link
                    href={`/projects/${project.id}/releases/${entry.release.id}`}
                    data-testid={`calendar-release-${entry.release.id}`}
                    className="pointer-events-auto flex h-[22px] items-center gap-1 rounded-md border border-[var(--warning-fg)]/35 bg-[var(--warning-bg)] px-1.5 text-[11px] font-semibold text-[var(--warning-fg)] transition-colors hover:bg-[color-mix(in_srgb,var(--warning-fg)_12%,var(--warning-bg))] hover:underline"
                    title={label}
                >
                    <Rocket className="h-3 w-3 shrink-0" />
                    <span className="truncate">{entry.release.name}</span>
                </Link>
            );
        }
        if (entry.kind === 'sprint') {
            const label = t('views.calendar.sprintBanner', { name: entry.sprint.name });
            return (
                <div
                    data-testid={`calendar-sprint-${entry.sprint.id}`}
                    className={`pointer-events-auto flex h-[22px] items-center gap-1.5 border border-[var(--accent-primary)]/30 bg-[var(--accent-subtle)] px-2 text-[11px] font-semibold text-[var(--accent-fg)] ${
                        before ? 'rounded-l-none' : 'rounded-l-md'
                    } ${after ? 'rounded-r-none' : 'rounded-r-md'}`}
                    title={label}
                >
                    <CalendarIcon className="h-3 w-3 shrink-0" />
                    <span className="truncate">{label}</span>
                </div>
            );
        }
        const { issue } = entry;
        if (!segment)
            return (
                <Link
                    href={`/browse/${issue.key}`}
                    data-issue-preview={issue.id}
                    data-issue-menu-row=""
                    onClick={() => setDayListDate(null)}
                    onContextMenu={(event) => openIssueMenu(event, issue)}
                    className="flex h-7 items-center gap-1.5 rounded-md px-1.5 text-xs hover:bg-[var(--bg-hover)] data-[menu-open]:bg-[var(--bg-hover)]"
                    title={`${issue.key}: ${issue.summary}`}
                >
                    <IssueTypeIcon
                        slug={issue.issue_type.slug}
                        icon={issue.issue_type.icon}
                        color={issue.issue_type.color}
                        size={14}
                    />
                    <span className="shrink-0 font-medium text-[var(--text-secondary)]">{issue.key}</span>
                    <span className="min-w-0 flex-1 truncate">{issue.summary}</span>
                    {isOverdue(issue) && (
                        <Clock
                            className="size-3 shrink-0 text-[var(--danger-fg)]"
                            aria-label={t('agile.board.overdue')}
                        />
                    )}
                </Link>
            );
        return (
            <DraggableCalendarIssueBar
                segment={segment.weekIndex}
                sourceDate={segment.sourceDate}
                weekends={weekends}
                onResize={(target, edge, date) => void saveDates(target, resizeIssueDates(target, edge, date))}
                onOpenMenu={openIssueMenu}
                showKey={showKey}
                colorBy={calendarColor}
                overdue={isOverdue(issue)}
                issue={issue}
                canEdit={permissions.canEdit}
                startsBeforeWeek={before}
                endsAfterWeek={after}
            />
        );
    };

    return (
        <ProjectLayout project={project} wide fitViewport tabs activeTab="calendar" calendarViewMode={viewMode}>
            <Head title={`${project.key} · ${t('views.calendar.title')}`} />

            <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto">
                {/* Top Calendar Toolbar */}
                <BoardToolbar
                    scope="calendar"
                    projectId={project.id}
                    issues={issues}
                    metadata={metadata}
                    filters={filters}
                    onFiltersChange={(next) => updateFilters(next, { debounce: next.text !== filters.text })}
                    onClearAll={() => updateFilters(EMPTY_FILTERS)}
                    trailing={
                        <>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                className="h-8"
                                data-testid="calendar-today-btn"
                                onClick={() => navigateCalendar(viewMode, todayDate || formatIsoDateUtc(new Date()))}
                            >
                                {t('views.calendar.today')}
                            </Button>
                            <div className="flex h-8 items-center gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)]">
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    className="h-7 w-7"
                                    aria-label={t('views.calendar.previous')}
                                    data-testid="calendar-prev-btn"
                                    onClick={() =>
                                        navigateCalendar(viewMode, navigateAnchorDate(viewMode, anchorDate, -1))
                                    }
                                >
                                    <ChevronLeft className="h-4 w-4" />
                                </Button>
                                <CalendarMonthPicker
                                    label={headerLabel}
                                    anchorDate={anchorDate}
                                    onSelect={(date) => navigateCalendar(viewMode, date)}
                                />
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    className="h-7 w-7"
                                    aria-label={t('views.calendar.next')}
                                    data-testid="calendar-next-btn"
                                    onClick={() =>
                                        navigateCalendar(viewMode, navigateAnchorDate(viewMode, anchorDate, 1))
                                    }
                                >
                                    <ChevronRight className="h-4 w-4" />
                                </Button>
                            </div>

                            <Select
                                value={viewMode}
                                onValueChange={(v) => navigateCalendar(v as CalendarViewMode, anchorDate)}
                            >
                                <SelectTrigger className="h-8 w-28 text-xs" aria-label={t('views.calendar.title')}>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem data-testid="calendar-view-month" value="month">
                                        {t('views.calendar.monthView')}
                                    </SelectItem>
                                    <SelectItem data-testid="calendar-view-week" value="week">
                                        {t('views.calendar.weekView')}
                                    </SelectItem>
                                </SelectContent>
                            </Select>
                            <ToolbarToggle
                                icon={Inbox}
                                label={`${t('views.calendar.unscheduled')} (${unscheduledIssues.length})`}
                                active={unscheduledOpen}
                                aria-pressed={unscheduledOpen}
                                onClick={() => setUnscheduledOpen((o) => !o)}
                                data-testid="calendar-unscheduled-btn"
                            />
                            <ToolbarToggle
                                icon={CalendarSync}
                                label={t('calendarSync.button')}
                                onClick={() => setSyncDialogOpen(true)}
                                data-testid="calendar-sync-btn"
                            />
                            <ViewSettingsPanel
                                testId="calendar-view-settings-btn"
                                onReset={() => {
                                    setDisplay({});
                                    void save({});
                                }}
                            >
                                <div className="space-y-2">
                                    <label className="flex cursor-pointer items-center justify-between">
                                        <span>{t('projectUi.weekends')}</span>
                                        <Switch
                                            aria-label={t('projectUi.weekends')}
                                            checked={weekends}
                                            onCheckedChange={(checked) => changeDisplay('weekends', checked)}
                                        />
                                    </label>
                                    <label className="flex cursor-pointer items-center justify-between">
                                        <span>{t('views.table.columnsKey')}</span>
                                        <Switch
                                            aria-label={t('views.table.columnsKey')}
                                            checked={showKey}
                                            onCheckedChange={(checked) => changeDisplay('showKey', checked)}
                                        />
                                    </label>
                                    <label className="flex cursor-pointer items-center justify-between">
                                        <span>{t('views.calendar.showSprints')}</span>
                                        <Switch
                                            checked={showSprints}
                                            aria-label={t('views.calendar.showSprints')}
                                            onCheckedChange={(checked) => changeDisplay('showSprints', checked)}
                                            data-testid="calendar-toggle-sprints"
                                        />
                                    </label>
                                    <label className="flex cursor-pointer items-center justify-between">
                                        <span>{t('views.calendar.showReleases')}</span>
                                        <Switch
                                            checked={showReleases}
                                            aria-label={t('views.calendar.showReleases')}
                                            onCheckedChange={(checked) => changeDisplay('showReleases', checked)}
                                            data-testid="calendar-toggle-releases"
                                        />
                                    </label>
                                </div>
                                <label className="grid gap-1 border-t border-[var(--border-subtle)] pt-2">
                                    <span className="font-semibold text-[var(--text-secondary)]">
                                        {t('projectScheduling.colorBy')}
                                    </span>
                                    <Select
                                        value={calendarColor}
                                        onValueChange={(value) =>
                                            changeDisplay('calendarColor', value as CalendarColor)
                                        }
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="status">{t('views.table.columnsStatus')}</SelectItem>
                                            <SelectItem value="priority">{t('views.table.columnsPriority')}</SelectItem>
                                            <SelectItem value="type">{t('views.table.columnsType')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </label>
                                <fieldset
                                    className="grid gap-1.5 border-t border-[var(--border-subtle)] pt-2"
                                    disabled={savingDaysOff}
                                >
                                    <legend className="font-semibold text-[var(--text-secondary)]">
                                        {t('projectScheduling.daysOff')}
                                    </legend>
                                    <div className="flex items-center gap-1">
                                        <Input
                                            type="date"
                                            className="h-7 min-w-0 text-xs"
                                            aria-label={t('projectScheduling.daysOff')}
                                            value={dayOffDate}
                                            onChange={(event) => setDayOffDate(event.target.value)}
                                        />
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="outline"
                                            className="size-7 shrink-0"
                                            aria-label={t('projectScheduling.addDayOff')}
                                            disabled={
                                                !dayOffDate || daysOff.length >= 100 || daysOff.includes(dayOffDate)
                                            }
                                            onClick={() => void saveDaysOff([...daysOff, dayOffDate].sort())}
                                        >
                                            <Plus className="size-3.5" />
                                        </Button>
                                    </div>
                                    <ul className="max-h-28 overflow-y-auto">
                                        {daysOff.map((date) => (
                                            <li key={date} className="flex items-center justify-between">
                                                <time dateTime={date}>{date}</time>
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    className="size-6"
                                                    aria-label={t('projectScheduling.removeDayOff', { date })}
                                                    onClick={() =>
                                                        void saveDaysOff(daysOff.filter((day) => day !== date))
                                                    }
                                                >
                                                    <X className="size-3" />
                                                </Button>
                                            </li>
                                        ))}
                                    </ul>
                                </fieldset>
                            </ViewSettingsPanel>
                        </>
                    }
                />
                {hiddenWeekendCount > 0 && (
                    <p
                        role="status"
                        data-testid="calendar-hidden-weekend"
                        className="flex shrink-0 items-center gap-2 text-xs text-[var(--text-muted)]"
                    >
                        {t('views.calendar.hiddenWeekend', { count: hiddenWeekendCount })}
                        <button
                            type="button"
                            onClick={() => changeDisplay('weekends', true)}
                            className="cursor-pointer font-medium text-[var(--accent-fg)] hover:underline"
                        >
                            {t('views.calendar.showWeekend')}
                        </button>
                    </p>
                )}

                {/* Main Calendar + Unscheduled Side Drawer */}
                <DndContext
                    sensors={sensors}
                    collisionDetection={pointerWithin}
                    onDragStart={handleDragStart}
                    onDragEnd={handleDragEnd}
                    onDragCancel={() => setActiveDragIssue(null)}
                >
                    <div className="flex min-h-0 shrink-0 grow basis-60 gap-4">
                        <div
                            ref={scrollRef}
                            data-testid="calendar-grid"
                            className="scrollbar-thin min-w-0 flex-1 overflow-auto rounded-xl border border-[var(--border-default)] bg-[var(--bg-canvas)] shadow-2xs"
                        >
                            <div className="flex min-h-full min-w-[36rem] flex-col">
                                <div
                                    ref={weekdaysRef}
                                    className={`sticky top-0 z-20 grid shrink-0 ${columns} border-b border-[var(--border-default)] bg-[var(--bg-surface)]`}
                                >
                                    {weekdayHeaders.slice(0, weekends ? 7 : 5).map((label, idx) => (
                                        <div
                                            key={idx}
                                            className="border-r border-[var(--border-subtle)] px-2 py-1.5 text-center text-xs font-medium text-[var(--text-secondary)] last:border-r-0"
                                        >
                                            {label}
                                        </div>
                                    ))}
                                </div>

                                <div
                                    style={{
                                        gridTemplateRows:
                                            viewMode === 'week'
                                                ? 'minmax(max-content, 1fr)'
                                                : `repeat(${grid.weeks.length}, minmax(${MIN_WEEK_ROW}px, 1fr))`,
                                    }}
                                    className={`grid flex-1 ${permissions.canCreate ? 'select-none' : ''}`}
                                    onContextMenu={(event) => {
                                        if (event.defaultPrevented || !(event.target instanceof Element)) return;
                                        const day = event.target.closest<HTMLElement>(
                                            '[data-calendar-date], [data-calendar-day]',
                                        );
                                        const date = day?.dataset.calendarDate ?? day?.dataset.calendarDay;
                                        if (!day || !date) return;
                                        event.preventDefault();
                                        // Opened from the keyboard there is no pointer position.
                                        const rect = day.getBoundingClientRect();
                                        const atPointer = event.clientX !== 0 || event.clientY !== 0;
                                        setDayMenu({
                                            date,
                                            x: atPointer ? event.clientX : rect.left,
                                            y: atPointer ? event.clientY : rect.bottom,
                                        });
                                    }}
                                    onPointerDown={(event) => {
                                        if (!permissions.canCreate || !event.isPrimary || event.button !== 0) return;
                                        // This click only closes the open popover.
                                        if (
                                            document.querySelector(
                                                '[data-radix-popper-content-wrapper] [role="dialog"]',
                                            )
                                        )
                                            return;
                                        const date = rangeTarget(event);
                                        if (!date) return;
                                        rangeStart.current = { pointerId: event.pointerId, date };
                                        event.currentTarget.setPointerCapture(event.pointerId);
                                    }}
                                    onPointerMove={(event) => {
                                        const origin = rangeStart.current;
                                        if (origin?.pointerId !== event.pointerId) return;
                                        const date = rangeTarget(event);
                                        if (date)
                                            setSelectedRange({
                                                start: date < origin.date ? date : origin.date,
                                                end: date > origin.date ? date : origin.date,
                                            });
                                    }}
                                    onPointerUp={(event) => {
                                        const origin = rangeStart.current;
                                        if (origin?.pointerId !== event.pointerId) return;
                                        const date = rangeTarget(event);
                                        clearRange();
                                        if (date)
                                            openQuickCreateForDay(
                                                date < origin.date ? date : origin.date,
                                                date > origin.date ? date : origin.date,
                                            );
                                    }}
                                    onLostPointerCapture={clearRange}
                                >
                                    {grid.weeks.map((weekDays, weekIdx) => {
                                        const { visible, hiddenByDay } = fitWeekLanes(
                                            weekLanes[weekIdx] ?? [],
                                            laneCapacity,
                                            weekDays.length,
                                        );
                                        return (
                                            <div
                                                key={weekDays[0]?.date ?? weekIdx}
                                                className="relative min-h-0 border-b border-[var(--border-default)] last:border-b-0"
                                            >
                                                {/* Full-height drop targets under the bars */}
                                                <div className={`absolute inset-0 grid ${columns}`}>
                                                    {weekDays.map((day) => (
                                                        <DayDropBackdrop
                                                            key={day.date}
                                                            day={day}
                                                            dayOff={daysOff.includes(day.date)}
                                                            createLabel={t('views.calendar.quickCreateOnDay', {
                                                                date: shortDate(day.date),
                                                            })}
                                                            onCreate={
                                                                permissions.canCreate
                                                                    ? () => openQuickCreateForDay(day.date)
                                                                    : undefined
                                                            }
                                                            selected={Boolean(
                                                                selectedRange &&
                                                                day.date >= selectedRange.start &&
                                                                day.date <= selectedRange.end,
                                                            )}
                                                        />
                                                    ))}
                                                </div>

                                                <div className="pointer-events-none relative z-10 flex flex-col gap-0.5">
                                                    <div className={`grid ${columns}`}>
                                                        {weekDays.map((day) => (
                                                            <div
                                                                key={day.date}
                                                                data-calendar-day={day.date}
                                                                className="flex h-[26px] min-w-0 items-end gap-1 px-1.5"
                                                            >
                                                                <span
                                                                    className={`inline-flex h-[22px] min-w-[22px] shrink-0 items-center justify-center rounded-full px-1.5 text-xs font-semibold whitespace-nowrap ${
                                                                        day.isToday
                                                                            ? 'bg-[var(--accent-primary)] text-white'
                                                                            : day.inCurrentMonth
                                                                              ? 'text-[var(--text-primary)]'
                                                                              : 'text-[var(--text-muted)]'
                                                                    }`}
                                                                >
                                                                    {day.dayOfMonth === 1
                                                                        ? parseIsoDateUtc(day.date).toLocaleDateString(
                                                                              locale,
                                                                              {
                                                                                  month: 'short',
                                                                                  day: 'numeric',
                                                                                  timeZone: 'UTC',
                                                                              },
                                                                          )
                                                                        : day.dayOfMonth}
                                                                </span>
                                                                {daysOff.includes(day.date) && (
                                                                    <span className="min-w-0 truncate pb-1 text-[10px] text-[var(--warning-fg)]">
                                                                        {t('projectScheduling.daysOff')}
                                                                    </span>
                                                                )}
                                                            </div>
                                                        ))}
                                                    </div>

                                                    {visible.map((lane, laneIdx) => (
                                                        <div key={laneIdx} className={`grid ${columns} gap-x-1 px-1`}>
                                                            {lane.map((segment) => (
                                                                <div
                                                                    key={entryKey(segment.item)}
                                                                    style={{
                                                                        gridColumn: `${segment.startCol + 1} / span ${segment.spanCols}`,
                                                                        gridRow: 1,
                                                                    }}
                                                                    className="min-w-0"
                                                                >
                                                                    {renderEntry(segment.item, segment)}
                                                                </div>
                                                            ))}
                                                            {laneIdx === visible.length - 1 &&
                                                                weekDays.map((day, dayIdx) =>
                                                                    hiddenByDay[dayIdx] === 0 ? null : (
                                                                        <Popover
                                                                            key={day.date}
                                                                            open={dayListDate === day.date}
                                                                            onOpenChange={(open) =>
                                                                                setDayListDate(open ? day.date : null)
                                                                            }
                                                                        >
                                                                            <PopoverTrigger asChild>
                                                                                <button
                                                                                    type="button"
                                                                                    style={{
                                                                                        gridColumn: dayIdx + 1,
                                                                                        gridRow: 1,
                                                                                    }}
                                                                                    data-testid={`calendar-more-${day.date}`}
                                                                                    className="pointer-events-auto h-[22px] cursor-pointer truncate rounded-md px-1.5 text-left text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                                                                                >
                                                                                    {t('views.calendar.moreItems', {
                                                                                        count: hiddenByDay[dayIdx],
                                                                                    })}
                                                                                </button>
                                                                            </PopoverTrigger>
                                                                            <PopoverContent
                                                                                align="start"
                                                                                className="w-80 p-2"
                                                                                data-testid="calendar-day-list"
                                                                            >
                                                                                <p className="px-1.5 text-xs font-semibold">
                                                                                    {dayLabel(day.date)}
                                                                                </p>
                                                                                <p className="px-1.5 pb-1.5 text-[11px] text-[var(--text-muted)]">
                                                                                    {t('views.calendar.dayItems', {
                                                                                        count: entriesOn(day.date)
                                                                                            .length,
                                                                                    })}
                                                                                </p>
                                                                                <ul className="scrollbar-thin max-h-72 space-y-0.5 overflow-y-auto">
                                                                                    {entriesOn(day.date).map(
                                                                                        (entry) => (
                                                                                            <li key={entryKey(entry)}>
                                                                                                {renderEntry(entry)}
                                                                                            </li>
                                                                                        ),
                                                                                    )}
                                                                                </ul>
                                                                            </PopoverContent>
                                                                        </Popover>
                                                                    ),
                                                                )}
                                                        </div>
                                                    ))}
                                                </div>
                                            </div>
                                        );
                                    })}
                                </div>
                            </div>
                        </div>

                        {/* Unscheduled Issues Side Drawer (non-blocking so drag-to-calendar works!) */}
                        {unscheduledOpen && (
                            <UnscheduledDrawer>
                                <div className="flex items-start justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
                                    <div>
                                        <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                                            {t('views.calendar.unscheduledTitle')}
                                        </h3>
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('views.calendar.unscheduledDesc')}
                                        </p>
                                    </div>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        className="h-7 w-7 shrink-0"
                                        aria-label={t('common.close')}
                                        onClick={() => setUnscheduledOpen(false)}
                                    >
                                        <X className="h-3.5 w-3.5" />
                                    </Button>
                                </div>

                                <div className="scrollbar-thin mt-3 min-h-0 flex-1 space-y-2 overflow-y-auto pr-0.5">
                                    {unscheduledIssues.length === 0 ? (
                                        <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                                            {t('views.calendar.noUnscheduled')}
                                        </p>
                                    ) : (
                                        unscheduledIssues.map((iss) => (
                                            <UnscheduledDraggableItem
                                                key={iss.id}
                                                issue={iss}
                                                canEdit={permissions.canEdit}
                                                onOpenMenu={openIssueMenu}
                                            />
                                        ))
                                    )}
                                </div>
                            </UnscheduledDrawer>
                        )}
                    </div>

                    <DragOverlay>
                        {activeDragIssue && (
                            <div className="flex items-center gap-1.5 rounded-md border border-[var(--accent-primary)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-xs font-medium shadow-lg">
                                <IssueTypeIcon
                                    slug={activeDragIssue.issue_type.slug}
                                    icon={activeDragIssue.issue_type.icon}
                                    color={activeDragIssue.issue_type.color}
                                    size={13}
                                />
                                <span className="font-mono font-semibold">{activeDragIssue.key}</span>
                                <span className="max-w-48 truncate">{activeDragIssue.summary}</span>
                            </div>
                        )}
                    </DragOverlay>
                </DndContext>
                {!weekLanes.flat(2).some((segment) => segment.item.kind === 'issue') && (
                    <p role="status" className="shrink-0 text-xs text-[var(--text-muted)]">
                        {t('views.calendar.noIssuesInRange')}{' '}
                        {permissions.canCreate && t('projectScheduling.selectRange')}
                    </p>
                )}
            </div>

            {issueMenu}
            {dayMenu && (
                <CalendarDayMenu
                    key={dayMenu.date}
                    target={dayMenu}
                    dateLabel={dayLabel(dayMenu.date)}
                    viewMode={viewMode}
                    dayOff={daysOff.includes(dayMenu.date)}
                    onCreate={permissions.canCreate ? () => openQuickCreateForDay(dayMenu.date) : undefined}
                    onSwitchView={(view) => navigateCalendar(view, dayMenu.date)}
                    onToggleDayOff={() =>
                        void saveDaysOff(
                            daysOff.includes(dayMenu.date)
                                ? daysOff.filter((day) => day !== dayMenu.date)
                                : [...daysOff, dayMenu.date].sort(),
                        )
                    }
                    onClose={() => setDayMenu(null)}
                />
            )}

            {/* Quick Issue Creation Modal */}
            <Dialog open={quickCreateDate !== null} onOpenChange={(open) => !open && setQuickCreateDate(null)}>
                <DialogContent className="max-w-md" data-testid="calendar-quick-create-modal">
                    <DialogHeader>
                        <DialogTitle>
                            {quickCreateDate && quickStartDate && quickDueDate && quickStartDate !== quickDueDate
                                ? t('projectScheduling.createRange', {
                                      start: shortDate(quickStartDate),
                                      end: shortDate(quickDueDate),
                                  })
                                : quickCreateDate
                                  ? t('views.calendar.quickCreateOnDay', { date: shortDate(quickCreateDate) })
                                  : t('views.calendar.quickCreate')}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitQuickCreate} className="space-y-3.5">
                        <div className="space-y-1">
                            <Label htmlFor="cal-quick-summary">{t('globalCreate.summaryLabel')}</Label>
                            <Input
                                id="cal-quick-summary"
                                value={quickSummary}
                                onChange={(e) => setQuickSummary(e.target.value)}
                                placeholder={t('agile.backlog.quickCreatePlaceholder')}
                                required
                                autoFocus
                                data-testid="calendar-quick-summary-input"
                            />
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('globalCreate.issueTypeLabel')}</Label>
                                <Select value={quickTypeId} onValueChange={setQuickTypeId}>
                                    <SelectTrigger data-testid="calendar-quick-type-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {creatableTypes.map((it) => (
                                            <SelectItem key={it.id} value={String(it.id)}>
                                                {it.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>

                            <div className="space-y-1">
                                <Label>{t('issues.priority')}</Label>
                                <Select value={quickPriorityId} onValueChange={setQuickPriorityId}>
                                    <SelectTrigger data-testid="calendar-quick-priority-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {metadata.priorities.map((p) => (
                                            <SelectItem key={p.id} value={String(p.id)}>
                                                {p.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>

                        <div className="space-y-1">
                            <Label>{t('issues.assignee')}</Label>
                            <Select value={quickAssigneeId} onValueChange={setQuickAssigneeId}>
                                <SelectTrigger data-testid="calendar-quick-assignee-select">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="unassigned">{t('globalCreate.unassigned')}</SelectItem>
                                    {metadata.users.map((u) => (
                                        <SelectItem key={u.id} value={String(u.id)}>
                                            {u.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label htmlFor="cal-quick-start">{t('issues.startDate')}</Label>
                                <Input
                                    id="cal-quick-start"
                                    type="date"
                                    value={quickStartDate}
                                    onChange={(e) => setQuickStartDate(e.target.value)}
                                    data-testid="calendar-quick-start-input"
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="cal-quick-due">{t('issues.dueDate')}</Label>
                                <Input
                                    id="cal-quick-due"
                                    type="date"
                                    value={quickDueDate}
                                    onChange={(e) => setQuickDueDate(e.target.value)}
                                    data-testid="calendar-quick-due-input"
                                />
                            </div>
                        </div>

                        <div className="flex justify-end gap-2 pt-1">
                            <Button type="button" variant="ghost" onClick={() => setQuickCreateDate(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                disabled={quickSubmitting || !quickSummary.trim() || !quickTypeId}
                                data-testid="calendar-quick-submit-btn"
                            >
                                {quickSubmitting ? t('common.saving') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
            <CalendarSyncDialog open={syncDialogOpen} onOpenChange={setSyncDialogOpen} project={project} />
        </ProjectLayout>
    );
}
