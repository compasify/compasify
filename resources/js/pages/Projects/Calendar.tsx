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
    CalendarDays,
    ChevronLeft,
    ChevronRight,
    GripVertical,
    Inbox,
    Plus,
    Rocket,
    Search,
    X,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { type BoardFilters, EMPTY_FILTERS, hasAnyFilter } from '@/components/boards/boardView';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import {
    buildCalendarGrid,
    type CalendarDayCell,
    computeDroppedIssueDates,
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
    readStoredProjectFilters,
    type WeekSpanSegment,
    writeStoredProjectFilters,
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

function DayDropBackdrop({ day, minHeightClass }: { day: CalendarDayCell; minHeightClass: string }) {
    const { setNodeRef, isOver } = useDroppable({
        id: `day-${day.date}`,
        data: { date: day.date },
    });

    return (
        <div
            ref={setNodeRef}
            data-testid={`calendar-day-${day.date}`}
            className={`${minHeightClass} border-r border-[var(--border-subtle)] last:border-r-0 transition-colors ${
                isOver
                    ? 'bg-[var(--accent-subtle)]/70 ring-1 ring-inset ring-[var(--accent-primary)]'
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

function DraggableCalendarIssueBar({
    issue,
    canEdit,
    startsBeforeWeek,
    endsAfterWeek,
}: {
    issue: CalendarIssueDto;
    canEdit: boolean;
    startsBeforeWeek: boolean;
    endsAfterWeek: boolean;
}) {
    const { attributes, listeners, setNodeRef, transform, isDragging } = useDraggable({
        id: `cal-issue-${issue.id}`,
        data: { issue },
        disabled: !canEdit,
    });

    const style = transform
        ? {
              transform: `translate3d(${transform.x}px, ${transform.y}px, 0)`,
          }
        : undefined;

    const statusTint =
        issue.status.category === 'done'
            ? 'border-[var(--status-done-fg)]/30 bg-[var(--status-done-bg)] text-[var(--status-done-fg)]'
            : issue.status.category === 'in_progress'
              ? 'border-[var(--status-in-progress-fg)]/30 bg-[var(--status-in-progress-bg)] text-[var(--status-in-progress-fg)]'
              : 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-primary)]';

    return (
        <div
            ref={setNodeRef}
            style={style}
            data-testid={`calendar-issue-${issue.key}`}
            className={`pointer-events-auto flex h-6 items-center gap-1.5 border px-1.5 text-[11px] font-medium shadow-2xs transition-opacity ${statusTint} ${
                startsBeforeWeek ? 'rounded-l-none border-l-0' : 'rounded-l-md'
            } ${endsAfterWeek ? 'rounded-r-none border-r-0' : 'rounded-r-md'} ${
                isDragging ? 'opacity-40' : 'hover:border-[var(--accent-primary)]'
            }`}
        >
            {canEdit && (
                <button
                    type="button"
                    {...attributes}
                    {...listeners}
                    aria-label={issue.key}
                    className="shrink-0 cursor-grab text-[var(--text-muted)] hover:text-[var(--text-primary)]"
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
                className="min-w-0 flex-1 truncate hover:underline"
                title={`${issue.key}: ${issue.summary}`}
            >
                <span className="font-mono font-semibold mr-1">{issue.key}</span>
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

export default function ProjectCalendar({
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
    const [showSprints, setShowSprints] = useState(true);
    const [showReleases, setShowReleases] = useState(true);
    const [unscheduledOpen, setUnscheduledOpen] = useState(false);
    const [activeDragIssue, setActiveDragIssue] = useState<CalendarIssueDto | null>(null);
    const [filters, setFilters] = useState<BoardFilters>(EMPTY_FILTERS);
    const [filtersHydrated, setFiltersHydrated] = useState(false);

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
        if (hasCalendarFilterInQuery(window.location.search)) {
            const fromQuery = queryParamsToFilters(window.location.search);
            const merged: BoardFilters = { ...EMPTY_FILTERS, ...fromQuery };
            setFilters(merged);
            writeStoredProjectFilters(project.id, merged);
        } else {
            const stored = readStoredProjectFilters(project.id);
            const merged: BoardFilters = { ...EMPTY_FILTERS, ...stored };
            setFilters(merged);
            if (hasAnyFilter(merged)) {
                syncUrlWithState(initialView, initialAnchorDate, merged);
            }
        }
        setFiltersHydrated(true);
    }, [project.id, initialView, initialAnchorDate, syncUrlWithState]);

    const reloadCalendarIssues = useCallback(
        (nextView: CalendarViewMode, nextDate: string, nextFilters: BoardFilters) => {
            const params: Record<string, string> = {
                view: nextView,
                date: nextDate,
                ...filtersToQueryParams(nextFilters),
            };
            router.get(`/projects/${project.id}/calendar`, params, {
                preserveState: true,
                preserveScroll: true,
                replace: true,
                only: ['issues'],
            });
        },
        [project.id],
    );

    const updateFilters = (next: BoardFilters, options?: { debounce?: boolean }) => {
        setFilters(next);
        if (filtersHydrated) {
            writeStoredProjectFilters(project.id, next);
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
        const params: Record<string, string> = {
            view: nextView,
            date: nextDate,
            ...filtersToQueryParams(filters),
        };
        router.get(`/projects/${project.id}/calendar`, params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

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

    const grid = useMemo(() => buildCalendarGrid(viewMode, anchorDate, todayDate), [viewMode, anchorDate, todayDate]);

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
            month: 'long',
            year: 'numeric',
            timeZone: 'UTC',
        }).format(dt);
    }, [anchorDate, viewMode, grid.rangeStart, grid.rangeEnd, locale]);

    const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }));

    const handleDragStart = (event: DragStartEvent) => {
        const iss = event.active.data.current?.issue as CalendarIssueDto | undefined;
        if (iss) setActiveDragIssue(iss);
    };

    const handleDragEnd = async (event: DragEndEvent) => {
        setActiveDragIssue(null);
        const { active, over } = event;
        if (!over || !permissions.canEdit) return;
        const dragged = active.data.current?.issue as CalendarIssueDto | undefined;
        const targetDate = over.data.current?.date as string | undefined;
        if (!dragged || !targetDate) return;

        const nextDates = computeDroppedIssueDates(dragged, targetDate);
        if (nextDates.start_date === dragged.start_date && nextDates.due_date === dragged.due_date) {
            return;
        }

        const snapshot = issues;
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
                body: JSON.stringify(nextDates),
            });
            if (!res.ok) {
                const body = await res.json().catch(() => null);
                setIssues(snapshot);
                toast.error(extractErrorMessage(body, t('views.calendar.dateUpdateFailed')));
                return;
            }
            toast.success(t('views.calendar.dateUpdated', { key: dragged.key }));
        } catch {
            setIssues(snapshot);
            toast.error(t('views.calendar.dateUpdateFailed'));
        }
    };

    const openQuickCreateForDay = (dayDate: string) => {
        setQuickCreateDate(dayDate);
        setQuickSummary('');
        setQuickTypeId(defaultTypeId);
        setQuickPriorityId(defaultPriorityId);
        setQuickAssigneeId('unassigned');
        setQuickStartDate(dayDate);
        setQuickDueDate(dayDate);
    };

    const submitQuickCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!quickSummary.trim() || !quickTypeId || quickSubmitting) return;
        setQuickSubmitting(true);
        try {
            const res = await fetch(`/projects/${project.id}/issues`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    issue_type_id: Number(quickTypeId),
                    summary: quickSummary.trim(),
                    priority_id: quickPriorityId ? Number(quickPriorityId) : undefined,
                    assignee_id: quickAssigneeId === 'unassigned' ? null : Number(quickAssigneeId),
                    start_date: quickStartDate || null,
                    due_date: quickDueDate || null,
                }),
            });
            if (!res.ok) {
                const body = await res.json().catch(() => null);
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

    const selectedAssigneeVal = filters.assigneeIds.length === 1 ? String(filters.assigneeIds[0]) : 'all';
    const selectedTypeVal = filters.typeIds.length === 1 ? String(filters.typeIds[0]) : 'all';
    const selectedPriorityVal = filters.priorityIds.length === 1 ? String(filters.priorityIds[0]) : 'all';
    const selectedStatusVal = filters.statusIds.length === 1 ? String(filters.statusIds[0]) : 'all';
    const selectedLabelVal = filters.labelIds.length === 1 ? String(filters.labelIds[0]) : 'all';
    const selectedEpicVal = filters.epicIds.length === 1 ? String(filters.epicIds[0]) : 'all';
    const hasFilters = hasAnyFilter(filters);

    const groupSegmentsByLane = <T,>(segments: WeekSpanSegment<T>[]) => {
        const maxLane = segments.reduce((acc, s) => Math.max(acc, s.lane), -1);
        const lanes: WeekSpanSegment<T>[][] = [];
        for (let lane = 0; lane <= maxLane; lane++) {
            lanes.push(segments.filter((s) => s.lane === lane));
        }
        return lanes;
    };

    const minCellHeightClass = viewMode === 'week' ? 'min-h-[300px]' : 'min-h-[124px]';

    return (
        <ProjectLayout project={project} wide tabs activeTab="calendar">
            <Head title={`${project.key} · ${t('views.calendar.title')}`} />

            <div className="space-y-4">
                {/* Top Calendar Toolbar */}
                <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-3">
                    <div className="flex flex-wrap items-center gap-2">
                        <div className="flex items-center gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-0.5">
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
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="h-7 px-2.5 text-xs font-medium"
                                data-testid="calendar-today-btn"
                                onClick={() => navigateCalendar(viewMode, todayDate || formatIsoDateUtc(new Date()))}
                            >
                                {t('views.calendar.today')}
                            </Button>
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

                        <h2
                            className="flex items-center gap-2 text-base font-bold text-[var(--text-primary)]"
                            data-testid="calendar-heading"
                        >
                            <CalendarDays className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{headerLabel}</span>
                        </h2>
                    </div>

                    <div className="flex flex-wrap items-center gap-3">
                        <label className="inline-flex items-center gap-2 text-xs font-medium text-[var(--text-secondary)] cursor-pointer">
                            <Switch
                                checked={showSprints}
                                onCheckedChange={setShowSprints}
                                data-testid="calendar-toggle-sprints"
                            />
                            <span>{t('views.calendar.showSprints')}</span>
                        </label>

                        <label className="inline-flex items-center gap-2 text-xs font-medium text-[var(--text-secondary)] cursor-pointer">
                            <Switch
                                checked={showReleases}
                                onCheckedChange={setShowReleases}
                                data-testid="calendar-toggle-releases"
                            />
                            <span>{t('views.calendar.showReleases')}</span>
                        </label>

                        <div className="inline-flex rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-0.5">
                            <button
                                type="button"
                                data-testid="calendar-view-month"
                                onClick={() => navigateCalendar('month', anchorDate)}
                                className={`rounded px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer ${
                                    viewMode === 'month'
                                        ? 'bg-[var(--accent-primary)] text-white'
                                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                                }`}
                            >
                                {t('views.calendar.monthView')}
                            </button>
                            <button
                                type="button"
                                data-testid="calendar-view-week"
                                onClick={() => navigateCalendar('week', anchorDate)}
                                className={`rounded px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer ${
                                    viewMode === 'week'
                                        ? 'bg-[var(--accent-primary)] text-white'
                                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                                }`}
                            >
                                {t('views.calendar.weekView')}
                            </button>
                        </div>

                        <Button
                            type="button"
                            variant={unscheduledOpen ? 'default' : 'outline'}
                            size="sm"
                            className="h-8 gap-1.5 text-xs"
                            data-testid="calendar-unscheduled-btn"
                            onClick={() => setUnscheduledOpen((o) => !o)}
                        >
                            <Inbox className="h-3.5 w-3.5" />
                            <span>{t('views.calendar.unscheduled')}</span>
                            <Badge variant="outline" className="ml-0.5 bg-[var(--bg-canvas)] text-[10px]">
                                {unscheduledIssues.length}
                            </Badge>
                        </Button>
                    </div>
                </div>

                {/* Filter Toolbar */}
                <div
                    className="flex flex-wrap items-center gap-2 rounded-xl border border-[var(--border-default)] bg-[var(--bg-canvas)] px-3 py-2"
                    data-testid="calendar-filter-toolbar"
                >
                    <div className="relative w-56">
                        <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                        <Input
                            value={filters.text}
                            onChange={(e) => updateFilters({ ...filters, text: e.target.value }, { debounce: true })}
                            placeholder={t('views.calendar.searchPlaceholder')}
                            aria-label={t('views.calendar.searchPlaceholder')}
                            data-testid="calendar-search-input"
                            className="h-8 pl-8 pr-7 text-xs"
                        />
                        {filters.text && (
                            <button
                                type="button"
                                aria-label={t('common.close')}
                                onClick={() => updateFilters({ ...filters, text: '' })}
                                className="absolute top-1/2 right-1.5 -translate-y-1/2 rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer"
                            >
                                <X className="h-3 w-3" />
                            </button>
                        )}
                    </div>

                    <Select
                        value={selectedAssigneeVal}
                        onValueChange={(val) =>
                            updateFilters({
                                ...filters,
                                assigneeIds: val === 'all' ? [] : val === 'none' ? ['none'] : [Number(val)],
                            })
                        }
                    >
                        <SelectTrigger className="h-8 w-40 text-xs" data-testid="calendar-filter-assignee">
                            <SelectValue placeholder={t('views.calendar.allAssignees')} />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="all">{t('views.calendar.allAssignees')}</SelectItem>
                            <SelectItem value="none">{t('globalCreate.unassigned')}</SelectItem>
                            {metadata.users.map((u) => (
                                <SelectItem key={u.id} value={String(u.id)}>
                                    {u.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>

                    <Select
                        value={selectedTypeVal}
                        onValueChange={(val) =>
                            updateFilters({
                                ...filters,
                                typeIds: val === 'all' ? [] : [Number(val)],
                            })
                        }
                    >
                        <SelectTrigger className="h-8 w-36 text-xs" data-testid="calendar-filter-type">
                            <SelectValue placeholder={t('views.calendar.allTypes')} />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="all">{t('views.calendar.allTypes')}</SelectItem>
                            {metadata.issueTypes.map((it) => (
                                <SelectItem key={it.id} value={String(it.id)}>
                                    {it.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>

                    <Select
                        value={selectedPriorityVal}
                        onValueChange={(val) =>
                            updateFilters({
                                ...filters,
                                priorityIds: val === 'all' ? [] : [Number(val)],
                            })
                        }
                    >
                        <SelectTrigger className="h-8 w-36 text-xs" data-testid="calendar-filter-priority">
                            <SelectValue placeholder={t('views.calendar.allPriorities')} />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="all">{t('views.calendar.allPriorities')}</SelectItem>
                            {metadata.priorities.map((p) => (
                                <SelectItem key={p.id} value={String(p.id)}>
                                    {p.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>

                    <Select
                        value={selectedStatusVal}
                        onValueChange={(val) =>
                            updateFilters({
                                ...filters,
                                statusIds: val === 'all' ? [] : [Number(val)],
                            })
                        }
                    >
                        <SelectTrigger className="h-8 w-36 text-xs" data-testid="calendar-filter-status">
                            <SelectValue placeholder={t('views.calendar.allStatuses')} />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="all">{t('views.calendar.allStatuses')}</SelectItem>
                            {metadata.statuses.map((st) => (
                                <SelectItem key={st.id} value={String(st.id)}>
                                    {st.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>

                    {metadata.labels.length > 0 && (
                        <Select
                            value={selectedLabelVal}
                            onValueChange={(val) =>
                                updateFilters({
                                    ...filters,
                                    labelIds: val === 'all' ? [] : [Number(val)],
                                })
                            }
                        >
                            <SelectTrigger className="h-8 w-36 text-xs" data-testid="calendar-filter-label">
                                <SelectValue placeholder={t('agile.board.filterLabels')} />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="all">{t('agile.board.filterLabels')}</SelectItem>
                                {metadata.labels.map((lbl) => (
                                    <SelectItem key={lbl.id} value={String(lbl.id)}>
                                        {lbl.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    )}

                    {metadata.epics.length > 0 && (
                        <Select
                            value={selectedEpicVal}
                            onValueChange={(val) =>
                                updateFilters({
                                    ...filters,
                                    epicIds: val === 'all' ? [] : val === 'none' ? ['none'] : [Number(val)],
                                })
                            }
                        >
                            <SelectTrigger className="h-8 w-36 text-xs" data-testid="calendar-filter-epic">
                                <SelectValue placeholder={t('agile.board.filterEpic')} />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="all">{t('agile.board.filterEpic')}</SelectItem>
                                <SelectItem value="none">{t('agile.board.noEpicLane')}</SelectItem>
                                {metadata.epics.map((ep) => (
                                    <SelectItem key={ep.id} value={String(ep.id)}>
                                        {ep.key} · {ep.summary}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    )}

                    {hasFilters && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-8 text-xs"
                            data-testid="calendar-clear-filters"
                            onClick={() => updateFilters(EMPTY_FILTERS)}
                        >
                            {t('views.calendar.clearFilters')}
                        </Button>
                    )}
                </div>

                {/* Main Calendar + Unscheduled Side Drawer */}
                <DndContext
                    sensors={sensors}
                    collisionDetection={pointerWithin}
                    onDragStart={handleDragStart}
                    onDragEnd={handleDragEnd}
                >
                    <div className="flex items-start gap-4">
                        <div className="min-w-0 flex-1 overflow-hidden rounded-xl border border-[var(--border-default)] bg-[var(--bg-canvas)] shadow-2xs">
                            {/* Weekday Header */}
                            <div className="grid grid-cols-7 border-b border-[var(--border-default)] bg-[var(--bg-surface)]">
                                {weekdayHeaders.map((label, idx) => (
                                    <div
                                        key={idx}
                                        className="border-r border-[var(--border-subtle)] px-2.5 py-2 text-center text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)] last:border-r-0"
                                    >
                                        {label}
                                    </div>
                                ))}
                            </div>

                            {/* Weeks */}
                            <div>
                                {grid.weeks.map((weekDays, weekIdx) => {
                                    const sprintLanes = groupSegmentsByLane(sprintWeekSegments[weekIdx] ?? []);
                                    const issueLanes = groupSegmentsByLane(issueWeekSegments[weekIdx] ?? []);
                                    return (
                                        <div
                                            key={weekDays[0]?.date ?? weekIdx}
                                            className={`relative border-b border-[var(--border-default)] last:border-b-0 ${minCellHeightClass}`}
                                        >
                                            {/* Layer 1: Full-height droppable day columns */}
                                            <div className="absolute inset-0 grid grid-cols-7">
                                                {weekDays.map((day) => (
                                                    <DayDropBackdrop
                                                        key={day.date}
                                                        day={day}
                                                        minHeightClass={minCellHeightClass}
                                                    />
                                                ))}
                                            </div>

                                            {/* Layer 2: Headers, Release pills, Sprint bars, Issue bars */}
                                            <div className="relative z-10 pointer-events-none flex flex-col gap-1 pb-2">
                                                {/* Day number + quick create + release milestone pills */}
                                                <div className="grid grid-cols-7">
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
                                                                        {day.dayOfMonth}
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
                                                        className="grid grid-cols-7 gap-x-1 px-1"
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
                                                        className="grid grid-cols-7 gap-x-1 px-1"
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
            </div>

            {/* Quick Issue Creation Modal */}
            <Dialog open={quickCreateDate !== null} onOpenChange={(open) => !open && setQuickCreateDate(null)}>
                <DialogContent className="max-w-md" data-testid="calendar-quick-create-modal">
                    <DialogHeader>
                        <DialogTitle>
                            {quickCreateDate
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
        </ProjectLayout>
    );
}
