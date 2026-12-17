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
import { Head, Link, router } from '@inertiajs/react';
import {
    Calendar as CalendarIcon,
    ChevronLeft,
    ChevronRight,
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
import { CalendarSyncDialog } from '@/components/calendar/CalendarSyncDialog';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { ViewSettingsPanel } from '@/components/projects/ViewSettingsPanel';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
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
import {
    buildCalendarGrid,
    type CalendarDayCell,
    computeDroppedIssueDates,
    resizeIssueDates,
    addDays,
    filtersToQueryParams,
    formatIsoDateUtc,
    getReleaseMilestoneDate,
    hasCalendarFilterInQuery,
    layoutWeekSegments,
    mapSprintRange,
    matchesCalendarFilters,
    navigateAnchorDate,
    normalizeIssueDateRange,
    parseIsoDateUtc,
    queryParamsToFilters,
    type WeekSpanSegment,
} from '@/lib/views/calendarUtils';
import type { CalendarIssueDto, CalendarReleaseDto, CalendarViewMode, ProjectCalendarPageProps } from '@/types/views';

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
    minHeightClass,
}: {
    day: CalendarDayCell;
    selected: boolean;
    dayOff: boolean;
    minHeightClass: string;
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
            className={`${minHeightClass} border-r border-[var(--border-subtle)] last:border-r-0 transition-colors ${
                isOver || selected
                    ? 'bg-[var(--accent-subtle)]/70 ring-1 ring-inset ring-[var(--accent-primary)]'
                    : dayOff
                      ? 'bg-[var(--warning-bg)]'
                      : day.isToday
                        ? 'bg-[var(--accent-subtle)]/25'
                        : day.inCurrentMonth
                          ? day.isWeekend
                              ? 'bg-[var(--bg-surface)]/45'
                              : 'bg-[var(--bg-canvas)]'
                          : 'bg-[var(--bg-subtle)]/55'
            }`}
        />
    );
}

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
}) {
    const { attributes, listeners, setNodeRef, transform, isDragging } = useDraggable({
        id: `cal-issue-${issue.id}-${segment}`,
        data: { issue, sourceDate },
        disabled: !canEdit,
    });

    const color =
        colorBy === 'priority' ? issue.priority.color : colorBy === 'type' ? issue.issue_type.color : undefined;
    const style = {
        transform: transform ? `translate3d(${transform.x}px, ${transform.y}px, 0)` : undefined,
        boxShadow: color ? `inset 3px 0 ${color}` : undefined,
    };

    const statusTint =
        colorBy !== 'status' && color
            ? 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-primary)]'
            : issue.status.category === 'done'
              ? 'border-[var(--status-done-fg)]/30 bg-[var(--status-done-bg)] text-[var(--status-done-fg)]'
              : issue.status.category === 'in_progress'
                ? 'border-[var(--status-in-progress-fg)]/30 bg-[var(--status-in-progress-bg)] text-[var(--status-in-progress-fg)]'
                : 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-primary)]';

    return (
        <div
            ref={setNodeRef}
            style={style}
            data-testid={`calendar-issue-${issue.key}`}
            className={`group/bar relative pointer-events-auto flex h-6 items-center gap-1.5 border px-1.5 text-[11px] font-medium shadow-2xs transition-opacity ${statusTint} ${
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
            {canEdit && (
                <button
                    type="button"
                    {...attributes}
                    {...listeners}
                    aria-label={issue.key}
                    className="shrink-0 touch-none cursor-grab text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                >
                    <GripVertical className="h-3 w-3" />
                </button>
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
                className="min-w-0 flex-1 truncate hover:underline"
                title={`${issue.key}: ${issue.summary}`}
            >
                {showKey && <span className="mr-1">{issue.key}</span>}
                <span>{issue.summary}</span>
            </Link>
            {issue.assignee && (
                <Avatar className="h-4 w-4 shrink-0">
                    {issue.assignee.avatar_url && (
                        <AvatarImage src={issue.assignee.avatar_url} alt={issue.assignee.name} />
                    )}
                    <AvatarFallback className="bg-[var(--accent-primary)] text-[8px] text-white">
                        {issue.assignee.name.slice(0, 2).toUpperCase()}
                    </AvatarFallback>
                </Avatar>
            )}
        </div>
    );
}

function UnscheduledDraggableItem({ issue, canEdit }: { issue: CalendarIssueDto; canEdit: boolean }) {
    const { attributes, listeners, setNodeRef, transform, isDragging } = useDraggable({
        id: `unscheduled-issue-${issue.id}`,
        data: { issue },
        disabled: !canEdit,
    });

    const style = transform
        ? {
              transform: `translate3d(${transform.x}px, ${transform.y}px, 0)`,
          }
        : undefined;

    return (
        <div
            ref={setNodeRef}
            style={style}
            data-testid={`unscheduled-issue-${issue.key}`}
            className={`rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] p-2.5 text-xs shadow-2xs transition-colors ${
                isDragging ? 'opacity-40' : 'hover:border-[var(--accent-primary)]'
            }`}
        >
            <div className="flex items-start gap-2">
                {canEdit && (
                    <button
                        type="button"
                        {...attributes}
                        {...listeners}
                        aria-label={issue.key}
                        className="mt-0.5 shrink-0 cursor-grab text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    >
                        <GripVertical className="h-3.5 w-3.5" />
                    </button>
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
        () => filteredIssues.filter((iss) => !iss.start_date && !iss.due_date),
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

    const sprintWeekSegments = useMemo(
        () => (showSprints ? layoutWeekSegments(sprints, mapSprintRange, grid.weeks) : grid.weeks.map(() => [])),
        [showSprints, sprints, grid.weeks],
    );

    const issueWeekSegments = useMemo(
        () => layoutWeekSegments(scheduledIssues, normalizeIssueDateRange, grid.weeks),
        [scheduledIssues, grid.weeks],
    );

    const releasesByDate = useMemo(() => {
        const map = new Map<string, CalendarReleaseDto[]>();
        if (!showReleases) return map;
        for (const rel of releases) {
            const dt = getReleaseMilestoneDate(rel);
            if (!dt) continue;
            const list = map.get(dt) ?? [];
            list.push(rel);
            map.set(dt, list);
        }
        return map;
    }, [releases, showReleases]);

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
                year: 'numeric',
                timeZone: 'UTC',
            });
            return `${fmt.format(parseIsoDateUtc(grid.rangeStart))} – ${fmt.format(parseIsoDateUtc(grid.rangeEnd))}`;
        }
        return new Intl.DateTimeFormat(locale === 'vi' ? 'vi-VN' : 'en-US', {
            month: 'short',
            year: 'numeric',
            timeZone: 'UTC',
        }).format(dt);
    }, [anchorDate, viewMode, grid.rangeStart, grid.rangeEnd, locale]);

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
        const targetDate = over.data.current?.date as string | undefined;
        if (!dragged || !targetDate) return;

        const edge = active.data.current?.edge;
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
            toast.success(t('views.calendar.dateUpdated', { key: dragged.key }));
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
            toast.success(created.key ? `${created.key} created` : t('common.create'));
            setQuickCreateDate(null);
            setQuickSummary('');
            router.reload({ only: ['issues'] });
        } catch {
            toast.error(t('views.calendar.dateUpdateFailed'));
        } finally {
            setQuickSubmitting(false);
        }
    };

    const groupSegmentsByLane = <T,>(segments: WeekSpanSegment<T>[]) => {
        const maxLane = segments.reduce((acc, s) => Math.max(acc, s.lane), -1);
        const lanes: WeekSpanSegment<T>[][] = [];
        for (let lane = 0; lane <= maxLane; lane++) {
            lanes.push(segments.filter((s) => s.lane === lane));
        }
        return lanes;
    };

    const minCellHeightClass = 'min-h-[max(5rem,calc((100dvh-20.25rem)/var(--week-count)))]';

    return (
        <ProjectLayout project={project} wide tabs activeTab="calendar" calendarViewMode={viewMode}>
            <Head title={`${project.key} · ${t('views.calendar.title')}`} />

            <div className="space-y-4">
                {/* Top Calendar Toolbar */}
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div data-testid="calendar-filter-toolbar">
                        <BoardToolbar
                            scope="calendar"
                            projectId={project.id}
                            issues={issues}
                            metadata={metadata}
                            filters={filters}
                            onFiltersChange={(next) => updateFilters(next, { debounce: next.text !== filters.text })}
                            onClearAll={() => updateFilters(EMPTY_FILTERS)}
                        />
                    </div>
                    <div className="flex flex-wrap items-center gap-1.5">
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
                                onClick={() => navigateCalendar(viewMode, navigateAnchorDate(viewMode, anchorDate, -1))}
                            >
                                <ChevronLeft className="h-4 w-4" />
                            </Button>
                            <h2 className="text-xs font-medium" data-testid="calendar-heading">
                                {headerLabel}
                            </h2>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                className="h-7 w-7"
                                aria-label={t('views.calendar.next')}
                                data-testid="calendar-next-btn"
                                onClick={() => navigateCalendar(viewMode, navigateAnchorDate(viewMode, anchorDate, 1))}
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
                        <Tooltip delayDuration={200}>
                            <TooltipTrigger asChild>
                                <Button
                                    variant={unscheduledOpen ? 'default' : 'outline'}
                                    size="icon"
                                    className="size-8"
                                    data-testid="calendar-unscheduled-btn"
                                    aria-label={t('views.calendar.unscheduled')}
                                    aria-pressed={unscheduledOpen}
                                    onClick={() => setUnscheduledOpen((o) => !o)}
                                >
                                    <Inbox className="size-4" />
                                </Button>
                            </TooltipTrigger>
                            <TooltipContent>
                                {t('views.calendar.unscheduled')} ({unscheduledIssues.length})
                            </TooltipContent>
                        </Tooltip>
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            className="h-8 gap-1.5 text-xs"
                            onClick={() => setSyncDialogOpen(true)}
                            data-testid="calendar-sync-btn"
                        >
                            <CalendarIcon className="h-3.5 w-3.5" />
                            <span>{t('calendarSync.button')}</span>
                        </Button>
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
                                    onValueChange={(value) => changeDisplay('calendarColor', value as CalendarColor)}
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
                                        disabled={!dayOffDate || daysOff.length >= 100 || daysOff.includes(dayOffDate)}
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
                                                onClick={() => void saveDaysOff(daysOff.filter((day) => day !== date))}
                                            >
                                                <X className="size-3" />
                                            </Button>
                                        </li>
                                    ))}
                                </ul>
                            </fieldset>
                        </ViewSettingsPanel>
                    </div>
                </div>
                {permissions.canCreate && (
                    <p className="text-xs text-[var(--text-muted)]">{t('projectScheduling.selectRange')}</p>
                )}

                {/* Main Calendar + Unscheduled Side Drawer */}
                <DndContext
                    sensors={sensors}
                    collisionDetection={pointerWithin}
                    onDragStart={handleDragStart}
                    onDragEnd={handleDragEnd}
                    onDragCancel={() => setActiveDragIssue(null)}
                >
                    <div className="flex items-start gap-4">
                        <div className="min-w-0 flex-1 overflow-hidden rounded-xl border border-[var(--border-default)] bg-[var(--bg-canvas)] shadow-2xs">
                            {/* Weekday Header */}
                            <div
                                className={`grid ${columns} border-b border-[var(--border-default)] bg-[var(--bg-surface)]`}
                            >
                                {weekdayHeaders.slice(0, weekends ? 7 : 5).map((label, idx) => (
                                    <div
                                        key={idx}
                                        className="border-r border-[var(--border-subtle)] px-2 py-2 text-center text-xs font-medium text-[var(--text-secondary)] last:border-r-0"
                                    >
                                        {label}
                                    </div>
                                ))}
                            </div>

                            {/* Weeks */}
                            <div
                                style={{ '--week-count': grid.weeks.length } as React.CSSProperties}
                                className={permissions.canCreate ? 'select-none' : undefined}
                                onPointerDown={(event) => {
                                    if (!permissions.canCreate || !event.isPrimary || event.button !== 0) return;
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
                                    const sprintLanes = groupSegmentsByLane(sprintWeekSegments[weekIdx] ?? []);
                                    const issueLanes = groupSegmentsByLane(issueWeekSegments[weekIdx] ?? []);
                                    return (
                                        <div
                                            key={weekDays[0]?.date ?? weekIdx}
                                            className={`relative border-b border-[var(--border-default)] last:border-b-0 ${minCellHeightClass}`}
                                        >
                                            {/* Layer 1: Full-height droppable day columns */}
                                            <div className={`absolute inset-0 grid ${columns}`}>
                                                {weekDays.map((day) => (
                                                    <DayDropBackdrop
                                                        key={day.date}
                                                        day={day}
                                                        dayOff={daysOff.includes(day.date)}
                                                        selected={Boolean(
                                                            selectedRange &&
                                                            day.date >= selectedRange.start &&
                                                            day.date <= selectedRange.end,
                                                        )}
                                                        minHeightClass={minCellHeightClass}
                                                    />
                                                ))}
                                            </div>

                                            {/* Layer 2: Headers, Release pills, Sprint bars, Issue bars */}
                                            <div className="relative z-10 pointer-events-none flex flex-col gap-1 pb-2">
                                                {/* Day number + quick create + release milestone pills */}
                                                <div className={`grid ${columns}`}>
                                                    {weekDays.map((day) => {
                                                        const dayReleases = releasesByDate.get(day.date) ?? [];
                                                        return (
                                                            <div
                                                                key={day.date}
                                                                className="group flex min-w-0 flex-col gap-1 px-1.5 pt-1.5"
                                                            >
                                                                <div className="flex items-center justify-between gap-1">
                                                                    <span
                                                                        className={`inline-flex h-6 min-w-6 items-center justify-center rounded-full px-1.5 text-xs font-semibold ${
                                                                            day.isToday
                                                                                ? 'bg-[var(--accent-primary)] text-white'
                                                                                : day.inCurrentMonth
                                                                                  ? 'text-[var(--text-primary)]'
                                                                                  : 'text-[var(--text-muted)]'
                                                                        }`}
                                                                    >
                                                                        {day.dayOfMonth === 1
                                                                            ? parseIsoDateUtc(
                                                                                  day.date,
                                                                              ).toLocaleDateString(locale, {
                                                                                  month: 'short',
                                                                                  day: 'numeric',
                                                                                  timeZone: 'UTC',
                                                                              })
                                                                            : day.dayOfMonth}
                                                                    </span>

                                                                    {permissions.canCreate && (
                                                                        <button
                                                                            type="button"
                                                                            onClick={() =>
                                                                                openQuickCreateForDay(day.date)
                                                                            }
                                                                            aria-label={t(
                                                                                'views.calendar.quickCreateOnDay',
                                                                                { date: day.date },
                                                                            )}
                                                                            title={t(
                                                                                'views.calendar.quickCreateOnDay',
                                                                                {
                                                                                    date: day.date,
                                                                                },
                                                                            )}
                                                                            data-testid={`calendar-quick-create-${day.date}`}
                                                                            className="pointer-events-auto flex h-5 w-5 items-center justify-center rounded text-[var(--text-muted)] opacity-0 transition-opacity hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:opacity-100 group-hover:opacity-100 cursor-pointer"
                                                                        >
                                                                            <Plus className="h-3.5 w-3.5" />
                                                                        </button>
                                                                    )}
                                                                </div>
                                                                {daysOff.includes(day.date) && (
                                                                    <span
                                                                        className="truncate text-[10px] text-[var(--warning-fg)]"
                                                                        title={t('projectScheduling.daysOff')}
                                                                    >
                                                                        {t('projectScheduling.daysOff')}
                                                                    </span>
                                                                )}

                                                                {dayReleases.map((rel) => (
                                                                    <Link
                                                                        key={rel.id}
                                                                        href={`/projects/${project.id}/releases/${rel.id}`}
                                                                        data-testid={`calendar-release-${rel.id}`}
                                                                        className="pointer-events-auto inline-flex items-center gap-1 truncate rounded-full border border-[var(--warning-fg)]/35 bg-[var(--warning-bg)] px-2 py-0.5 text-[10px] font-semibold text-[var(--warning-fg)] hover:underline"
                                                                        title={t('views.calendar.releaseMilestone', {
                                                                            name: rel.name,
                                                                        })}
                                                                    >
                                                                        <Rocket className="h-2.5 w-2.5 shrink-0" />
                                                                        <span className="truncate">{rel.name}</span>
                                                                    </Link>
                                                                ))}
                                                            </div>
                                                        );
                                                    })}
                                                </div>

                                                {/* Sprint banners */}
                                                {sprintLanes.map((laneSegs, laneIdx) => (
                                                    <div
                                                        key={`sp-${laneIdx}`}
                                                        className={`grid ${columns} gap-x-1 px-1`}
                                                    >
                                                        {laneSegs.map((seg) => (
                                                            <div
                                                                key={`sprint-${seg.item.id}`}
                                                                data-testid={`calendar-sprint-${seg.item.id}`}
                                                                style={{
                                                                    gridColumn: `${seg.startCol + 1} / span ${seg.spanCols}`,
                                                                }}
                                                                className={`pointer-events-auto flex h-5 items-center gap-1.5 border border-[var(--accent-primary)]/30 bg-[var(--accent-subtle)] px-2 text-[10px] font-semibold text-[var(--accent-fg)] ${
                                                                    seg.startsBeforeWeek
                                                                        ? 'rounded-l-none'
                                                                        : 'rounded-l-md'
                                                                } ${
                                                                    seg.endsAfterWeek
                                                                        ? 'rounded-r-none'
                                                                        : 'rounded-r-md'
                                                                }`}
                                                                title={t('views.calendar.sprintBanner', {
                                                                    name: seg.item.name,
                                                                })}
                                                            >
                                                                <CalendarIcon className="h-2.5 w-2.5 shrink-0" />
                                                                <span className="truncate">
                                                                    {t('views.calendar.sprintBanner', {
                                                                        name: seg.item.name,
                                                                    })}
                                                                </span>
                                                            </div>
                                                        ))}
                                                    </div>
                                                ))}

                                                {/* Issue spanning bars */}
                                                {issueLanes.map((laneSegs, laneIdx) => (
                                                    <div
                                                        key={`iss-${laneIdx}`}
                                                        className={`grid ${columns} gap-x-1 px-1`}
                                                    >
                                                        {laneSegs.map((seg) => (
                                                            <div
                                                                key={`issue-${seg.item.id}`}
                                                                style={{
                                                                    gridColumn: `${seg.startCol + 1} / span ${seg.spanCols}`,
                                                                }}
                                                                className="min-w-0"
                                                            >
                                                                <DraggableCalendarIssueBar
                                                                    segment={seg.weekIndex}
                                                                    sourceDate={seg.sourceDate}
                                                                    weekends={weekends}
                                                                    onResize={(issue, edge, date) =>
                                                                        void saveDates(
                                                                            issue,
                                                                            resizeIssueDates(issue, edge, date),
                                                                        )
                                                                    }
                                                                    showKey={showKey}
                                                                    colorBy={calendarColor}
                                                                    issue={seg.item}
                                                                    canEdit={permissions.canEdit}
                                                                    startsBeforeWeek={seg.startsBeforeWeek}
                                                                    endsAfterWeek={seg.endsAfterWeek}
                                                                />
                                                            </div>
                                                        ))}
                                                    </div>
                                                ))}
                                            </div>
                                        </div>
                                    );
                                })}
                            </div>
                        </div>

                        {/* Unscheduled Issues Side Drawer (non-blocking so drag-to-calendar works!) */}
                        {unscheduledOpen && (
                            <aside
                                data-testid="calendar-unscheduled-drawer"
                                className="w-80 shrink-0 rounded-xl border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 shadow-sm"
                            >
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

                                <div className="mt-3 max-h-[540px] space-y-2 overflow-y-auto pr-0.5">
                                    {unscheduledIssues.length === 0 ? (
                                        <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                                            {t('views.calendar.noIssuesInRange')}
                                        </p>
                                    ) : (
                                        unscheduledIssues.map((iss) => (
                                            <UnscheduledDraggableItem
                                                key={iss.id}
                                                issue={iss}
                                                canEdit={permissions.canEdit}
                                            />
                                        ))
                                    )}
                                </div>
                            </aside>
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
                {issueWeekSegments.every((segments) => !segments.length) && (
                    <p role="status" className="text-xs text-[var(--text-muted)]">
                        {t('views.calendar.noIssuesInRange')}
                    </p>
                )}
            </div>

            {/* Quick Issue Creation Modal */}
            <Dialog open={quickCreateDate !== null} onOpenChange={(open) => !open && setQuickCreateDate(null)}>
                <DialogContent className="max-w-md" data-testid="calendar-quick-create-modal">
                    <DialogHeader>
                        <DialogTitle>
                            {quickCreateDate && quickStartDate && quickDueDate && quickStartDate !== quickDueDate
                                ? t('projectScheduling.createRange', { start: quickStartDate, end: quickDueDate })
                                : quickCreateDate
                                  ? t('views.calendar.quickCreateOnDay', { date: quickCreateDate })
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
            <CalendarSyncDialog
                open={syncDialogOpen}
                onOpenChange={setSyncDialogOpen}
                projectId={project.id}
            />
        </ProjectLayout>
    );
}
