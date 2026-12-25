import { Head, Link, router, usePage } from '@inertiajs/react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { EmptyState } from '@/components/empty/EmptyState';
import type { IssueMenuOptions, IssueMenuPermissions } from '@/components/issues/IssueActionMenu';
import { openIssuePreview } from '@/components/issues/ProjectIssuePreview';
import { useIssueActionMenu } from '@/components/issues/useIssueActionMenu';
import {
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
} from '@/components/ui/dropdown-menu';
import { childIssueTypeId } from '@/lib/project-issue-types';
import type { SharedPageProps } from '@/types/auth';
import type { BoardMetadata } from '@/types/board';
import type { TableIssueRowDto } from '@/types/views';
import { TableCreateRow } from '@/components/issues/TableCreateRow';
import type { IssueTypeDto } from '@/types/issue';
import { useEffect, useMemo, useRef, useState, type MouseEvent } from 'react';
import { toast } from 'sonner';
import {
    Gantt,
    timelineColumns,
    type Scale,
    type TimelineColorBy,
    type TimelineColumn,
} from '@/components/planning/Gantt';
import { TimelineSort, sortTimeline, type TimelineOrder } from '@/components/planning/TimelineSort';
import { PortfolioInsights } from '@/components/planning/PortfolioInsights';
import { BoardToolbar } from '@/components/boards/BoardToolbar';
import { ViewSettingsPanel } from '@/components/projects/ViewSettingsPanel';
import { useProjectIssueFilter } from '@/hooks/useProjectIssueFilter';
import {
    useProjectPreferences,
    useProjectViewPreferences,
    type ProjectViewSettings,
} from '@/hooks/useProjectPreferences';
import { ArrowLeftRight, Download, Ellipsis, FileSpreadsheet, FolderKanban } from 'lucide-react';
import { Input } from '@/components/ui/input';
import { Popover, PopoverTrigger, PopoverContent } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { ScheduleExchange } from '@/components/planning/ScheduleExchange';
import {
    ScheduleCommitDialog,
    UndoCommitBanner,
    type ProposedScheduleChange,
} from '@/components/planning/ScheduleCommitDialog';
import { TaskExplainPanel } from '@/components/planning/TaskExplainPanel';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import { calculate } from '@/lib/views/planningEngine';
import { localToday } from '@/lib/views/calendarUtils';
import { timelineDaysOff } from '@/lib/views/portfolio';
import {
    clickedDateRange,
    dateChanges,
    day,
    formatDependencyLabel,
    iso,
    outline,
    previewLinks,
    projectDocument,
    type AutoShiftMode,
    type BaselineRow,
    type DateAction,
    type Dependency,
    type OutlineTask,
    type Explanation,
    type JournalSnapshotRow,
    type PlanningData,
    type Preview,
    type ScheduleResult,
    type TaskDates,
} from '@/lib/views/scheduling';
import type { Project } from '@/types/org';

interface Filters {
    teams: number[];
    releases: number[];
    epics: number[];
}
interface TimelineData extends PlanningData {
    baselines: BaselineRow[];
    capture: boolean;
    canAnalyzeCosts?: boolean;
    releases: { id: number; name: string; date: string | null }[];
    plan: null | {
        id: number;
        owner: boolean;
        name: string;
        projects: string[];
        shared: boolean;
        filters: Partial<Filters>;
    };
}
interface Props {
    project: Project;
    schedule: TimelineData;
    creationTypes?: IssueTypeDto[];
    menu?: {
        permissions: IssueMenuPermissions;
        options: Omit<IssueMenuOptions, 'epics'> &
            Pick<BoardMetadata, 'resolutions' | 'teams'> & { issueTypes: IssueTypeDto[] };
    } | null;
}

const NO_PERMISSIONS: IssueMenuPermissions = {
    canCreate: false,
    canEdit: false,
    canTransition: false,
    canAssign: false,
    canDelete: false,
    canLink: false,
    canComment: false,
    canWork: false,
    canManageSprints: false,
};

export default function Timeline(props: Props) {
    const { scope } = useProjectViewPreferences(props.project.id, 'timeline');
    return <TimelineView key={`${props.project.id}:${props.schedule.plan?.id ?? scope}`} {...props} />;
}

function TimelineView({ project, schedule: serverSchedule, creationTypes = [], menu }: Props) {
    // The server's date first, so the first render matches the one it may have sent.
    const [today, setToday] = useState(serverSchedule.today);
    useEffect(() => setToday(localToday()), []);
    const schedule = useMemo(() => ({ ...serverSchedule, today }), [serverSchedule, today]);
    const currentUserId = usePage<SharedPageProps>().props.auth?.user?.id ?? null;
    const { t } = useTranslation();
    const search = useProjectSearch();
    const { plan, tasks, links } = schedule;
    const base = `/projects/${project.id}`;
    const { pin, preferences, settings: viewSettings, save } = useProjectViewPreferences(project.id, 'timeline');
    const { save: saveProjectPreferences } = useProjectPreferences(project.id);
    const [dayOffDate, setDayOffDate] = useState('');
    const [savingDaysOff, setSavingDaysOff] = useState(false);
    const daysOff = timelineDaysOff(!!plan, preferences.daysOff);
    async function saveDaysOff(next: string[]) {
        setSavingDaysOff(true);
        if (await saveProjectPreferences({ daysOff: next })) setDayOffDate('');
        setSavingDaysOff(false);
    }
    const [display, setDisplay] = useState<ProjectViewSettings>({});
    const pendingDisplay = useRef(new Map<keyof ProjectViewSettings, Promise<boolean>>());
    async function changeDisplay<K extends keyof ProjectViewSettings>(key: K, value: ProjectViewSettings[K]) {
        const patch = { [key]: value };
        setDisplay((current) => ({ ...current, ...patch }));
        if (plan) return;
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
    const {
        scale = 'month',
        order = { field: 'rank', descending: false } as TimelineOrder,
        critical = true,
        computed = false,
        timelineColumns: selectedColumns = plan ? [] : (['status', 'assignee'] as TimelineColumn[]),
        timelineDependencies: dependencies = true,
        timelineWeekends = true,
        timelineColor = 'epic' as TimelineColorBy,
    } = { ...(plan || pin ? {} : { scale: preferences.scale }), ...(plan ? {} : viewSettings), ...display };
    const availableColumns: TimelineColumn[] = plan
        ? ['start', 'end', 'startVar', 'finishVar', 'durationVar']
        : ['status', 'assignee', 'start', 'end', 'startVar', 'finishVar', 'durationVar'];
    const columns = selectedColumns.filter((column) => availableColumns.includes(column));
    const changeScale = (next: Scale) => void changeDisplay('scale', next);
    const setOrder = (next: TimelineOrder) => void changeDisplay('order', next);
    const setCritical = (next: boolean) => void changeDisplay('critical', next);
    const setComputed = (next: boolean) => void changeDisplay('computed', next);
    const [todayRequest, setTodayRequest] = useState(0);
    const [settings, setSettings] = useState(false);
    const [exchange, setExchange] = useState(false);
    const filter = useProjectIssueFilter(project.id, !plan);
    const { byId: loadedIssues, ready: issuesReady, refresh: refreshIssues } = filter;
    useEffect(() => {
        if (issuesReady && tasks.some((task) => !loadedIssues.has(task.id))) refreshIssues();
        // Only a new task list can bring issues that are not loaded yet.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [tasks]);
    const matching = useMemo(() => new Set(filter.matches.map((row) => row.id)), [filter.matches]);
    const [slot, setSlot] = useState(0);
    const [filters, setFilters] = useState<Filters>({ teams: [], releases: [], epics: [], ...plan?.filters });
    const [shared, setShared] = useState(plan?.shared ?? false);
    const [scenario, setScenario] = useState<Record<number, TaskDates> | null>(null);
    const [result, setResult] = useState<ScheduleResult>();
    const [changes, setChanges] = useState<Preview['changes']>([]);
    const [error, setError] = useState('');
    const request = useRef<AbortController | null>(null);
    const [tip, setTip] = useState<{
        id: number;
        loading: boolean;
        start?: Explanation;
        finish?: Explanation;
        error?: string;
    }>();
    const [commitDialogOpen, setCommitDialogOpen] = useState(false);
    const [commitSourceKind, setCommitSourceKind] = useState<'what_if' | 'auto_shift'>('what_if');
    const [autoShiftProposed, setAutoShiftProposed] = useState<ProposedScheduleChange[]>([]);
    const [activeUndo, setActiveUndo] = useState<{ undoToken: string; summary: string } | null>(() => {
        const first = schedule.recentCommits?.[0];
        return first ? { undoToken: first.undoToken, summary: first.summary ?? '' } : null;
    });
    const [journalDate, setJournalDate] = useState('');
    const [journalMap, setJournalMap] = useState<Map<number, JournalSnapshotRow>>();
    const [loadingJournal, setLoadingJournal] = useState(false);
    const [autoShiftMode, setAutoShiftMode] = useState<AutoShiftMode>(
        schedule.schedulingConfig?.autoShiftMode ?? 'manual_warning',
    );
    const [pending, setPending] = useState(false);
    const [removing, setRemoving] = useState<Dependency | null>(null);
    const original = useMemo(() => outline(tasks), [tasks]);
    const rows = useMemo(() => original.map((r) => ({ ...r, ...scenario?.[r.id] })), [original, scenario]);
    const activeRows = useMemo(() => rows.filter((r) => !r.isInactive), [rows]);
    const { active, ignored } = useMemo(() => previewLinks(links), [links]);
    const name = plan?.name ?? project.name;
    const previewData = useMemo(() => ({ ...schedule, links: active, name }), [schedule, active, name]);
    const doc = useMemo(
        () => projectDocument(previewData, original, undefined, daysOff),
        [previewData, original, daysOff],
    );
    const candidate = useMemo(
        () => (scenario ? projectDocument(previewData, rows, undefined, daysOff) : doc),
        [doc, previewData, rows, scenario, daysOff],
    );
    const exchangeDocument = useMemo(
        () => (ignored.size ? projectDocument({ ...schedule, name }, rows, undefined, daysOff) : candidate),
        [ignored, schedule, name, rows, candidate, daysOff],
    );
    const index = useMemo(() => new Map(activeRows.map((r, i) => [r.id, i + 1])), [activeRows]);
    const rowsByUid = useMemo(() => new Map(activeRows.map((r, i) => [i + 1, r])), [activeRows]);
    const rowsById = useMemo(() => new Map(rows.map((r) => [r.id, r])), [rows]);
    useEffect(() => {
        const controller = new AbortController();
        const { signal } = controller;
        setTip(undefined);
        setError('');
        setResult(undefined);
        setChanges([]);
        if (!original.length) return;
        async function run() {
            try {
                const preview =
                    candidate !== doc ? await calculate(project.id, 'what_if', doc, candidate, signal) : null;
                const next = preview?.schedule ?? (await calculate(project.id, 'schedule', doc, undefined, signal));
                if (!signal.aborted) {
                    setResult(next);
                    setChanges(preview?.changes ?? []);
                }
            } catch (e) {
                if (!signal.aborted) setError(String(e));
            }
        }
        void run();
        return () => {
            controller.abort();
            request.current?.abort();
        };
    }, [doc, candidate, project.id, original]);

    async function explain(id: number) {
        const uid = index.get(id);
        if (!result || !uid) return;
        request.current?.abort();
        const controller = new AbortController();
        request.current = controller;
        setTip({ id, loading: true });
        try {
            const [startInfo, finishInfo] = await Promise.all([
                calculate(project.id, 'explain_date', candidate, uid, controller.signal),
                calculate(project.id, 'explain_finish', candidate, uid, controller.signal).catch(() => undefined),
            ]);
            if (controller.signal.aborted) return;
            setTip({ id, loading: false, start: startInfo, finish: finishInfo });
        } catch (e) {
            if (!controller.signal.aborted) setTip({ id, loading: false, error: String(e) });
        }
    }
    async function loadJournalSnapshot(atDate: string) {
        setJournalDate(atDate);
        if (!atDate) {
            setJournalMap(undefined);
            return;
        }
        setLoadingJournal(true);
        try {
            const res = await fetch(`${base}/timeline/journal-snapshot?at=${encodeURIComponent(atDate)}`, {
                headers: { Accept: 'application/json' },
            });
            const body = (await res.json()) as { snapshots?: JournalSnapshotRow[]; message?: string };
            if (!res.ok) {
                toast.error(body.message ?? res.statusText);
                return;
            }
            setJournalMap(new Map((body.snapshots ?? []).map((row) => [row.id, row])));
        } finally {
            setLoadingJournal(false);
        }
    }
    async function saveAutoShiftMode(mode: AutoShiftMode) {
        setAutoShiftMode(mode);
        if (plan || !schedule.capture) return;
        const res = await fetch(`${base}/scheduling-config`, {
            method: 'PATCH',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ auto_shift_mode: mode }),
        });
        if (!res.ok) toast.error(t('planning.failed'));
    }
    const scenarioProposedChanges: ProposedScheduleChange[] = useMemo(() => {
        if (commitSourceKind === 'auto_shift' && autoShiftProposed.length > 0) return autoShiftProposed;
        const byIssue = new Map<number, ProposedScheduleChange>();
        for (const c of changes) {
            const task = rowsByUid.get(c.task);
            if (!task || !task.edit) continue;
            byIssue.set(task.id, {
                issueId: task.id,
                key: task.key,
                summary: task.summary,
                beforeStart: task.start,
                beforeEnd: task.end,
                afterStart: c.after?.start?.slice(0, 10) ?? task.start,
                afterEnd: c.after?.finish?.slice(0, 10) ?? task.end,
            });
        }
        if (scenario) {
            for (const [idStr, dates] of Object.entries(scenario)) {
                const taskId = Number(idStr);
                const task = original.find((r) => r.id === taskId);
                if (!task || !task.edit) continue;
                if (!byIssue.has(taskId) && (dates.start !== task.start || dates.end !== task.end)) {
                    byIssue.set(taskId, {
                        issueId: task.id,
                        key: task.key,
                        summary: task.summary,
                        beforeStart: task.start,
                        beforeEnd: task.end,
                        afterStart: dates.start,
                        afterEnd: dates.end,
                    });
                }
            }
        }
        return [...byIssue.values()];
    }, [commitSourceKind, autoShiftProposed, changes, rowsByUid, scenario, original]);
    async function mutate(path: string, method: string, body: object) {
        if (pending || scenario || (plan && !plan.owner)) return false;
        setPending(true);
        try {
            const response = await fetch(path, { method, headers: buildJsonHeaders(), body: JSON.stringify(body) });
            if (!response.ok) {
                const message = (await response.json()).message ?? response.statusText;
                if (response.status !== 409) throw new Error(message);
                toast.error(message);
            }
            router.reload({ only: ['schedule'], onFinish: () => setPending(false) });
            return response.ok;
        } catch (e) {
            setPending(false);
            toast.error(String(e));
            return false;
        }
    }
    function change(id: number, dates: TaskDates, action: DateAction) {
        if (scenario) {
            setScenario({ ...scenario, [id]: dates });
            return;
        }
        const task = original.find((r) => r.id === id);
        if (!task) return;
        const patch = dateChanges(task, dates, action);
        if (!Object.keys(patch).length) return;

        if (!plan && autoShiftMode !== 'manual_warning' && dates.end) {
            const outgoing = active.filter((e) => e.from === id);
            if (outgoing.length > 0) {
                const movedEnd = day(dates.end);
                const cascaded: ProposedScheduleChange[] = [
                    {
                        issueId: task.id,
                        key: task.key,
                        summary: task.summary,
                        beforeStart: task.start,
                        beforeEnd: task.end,
                        afterStart: dates.start,
                        afterEnd: dates.end,
                    },
                ];
                for (const edge of outgoing) {
                    const succ = original.find((r) => r.id === edge.to);
                    if (!succ || !succ.edit || !succ.start) continue;
                    const lagDays = edge.delayDays ?? 0;
                    const minSuccStart = movedEnd + 1 + lagDays;
                    const curSuccStart = day(succ.start);
                    const needsShift =
                        autoShiftMode === 'strict' ? curSuccStart !== minSuccStart : curSuccStart < minSuccStart;
                    if (needsShift) {
                        const shiftDelta = minSuccStart - curSuccStart;
                        const curSuccEnd = day(succ.end ?? succ.start);
                        cascaded.push({
                            issueId: succ.id,
                            key: succ.key,
                            summary: succ.summary,
                            beforeStart: succ.start,
                            beforeEnd: succ.end,
                            afterStart: iso(curSuccStart + shiftDelta),
                            afterEnd: iso(curSuccEnd + shiftDelta),
                        });
                    }
                }
                if (cascaded.length > 1) {
                    setCommitSourceKind('auto_shift');
                    setAutoShiftProposed(cascaded);
                    setCommitDialogOpen(true);
                    return;
                }
            }
        }
        void mutate(`/issues/${id}`, 'PATCH', patch).then((saved) => {
            if (!saved) return;
            toast.success(t('planning.datesChanged', { key: task.key }), {
                duration: 8000,
                action: {
                    label: t('planning.undo'),
                    onClick: () =>
                        void mutate(`/issues/${id}`, 'PATCH', { start_date: task.start, due_date: task.end }),
                },
            });
        });
    }
    async function connect(from: number, to: number) {
        try {
            const edge = { from, to, id: 0 };
            if (ignored.size && previewLinks([...links, edge]).ignored.has(edge)) {
                toast.error(t('planning.cycleRejected'));
                return;
            }
            const trial = projectDocument({ ...previewData, links: [...active, edge] }, original, undefined, daysOff);
            await calculate(project.id, 'schedule', trial);
            await mutate(`/issues/${from}/links`, 'POST', { target_issue_id: to, link_type: 'blocks' });
        } catch (e) {
            toast.error(String(e));
        }
    }
    const { openMenu, menu: issueMenu } = useIssueActionMenu<TableIssueRowDto>({
        projectId: project.id,
        permissions: menu?.permissions ?? NO_PERMISSIONS,
        options: {
            users: menu?.options.users ?? [],
            priorities: menu?.options.priorities ?? [],
            labels: menu?.options.labels ?? [],
            sprints: menu?.options.sprints ?? [],
            epics: original.filter((row) => row.epic),
        },
        screenFields: { resolutions: menu?.options.resolutions ?? [], teams: menu?.options.teams ?? [] },
        currentUserId,
        childTypeFor: (issue) => childIssueTypeId(menu?.options.issueTypes ?? [], issue.issue_type),
        onChanged: () => {
            filter.refresh();
            router.reload({ only: ['schedule'] });
        },
        onAction: (issue, action) => {
            if (action.type !== 'open' && action.type !== 'detail') return false;
            const fullUrl = `/browse/${issue.key}`;
            if (action.type === 'open' && preferences.issueMode === 'page') router.visit(fullUrl);
            else openIssuePreview({ id: issue.id, fullUrl, action: action.type === 'detail' ? action.action : null });
            return true;
        },
    });
    function openRowMenu(event: MouseEvent<HTMLElement>, row: OutlineTask) {
        const issue = filter.byId.get(row.id);
        if (!issue) return;
        const from = row.start ?? row.end;
        const length = from ? day(row.end ?? from) - day(from) : 0;
        const moveTo = (first: number) =>
            change(
                row.id,
                from ? { start: iso(first), end: iso(first + length) } : clickedDateRange(first, scale),
                'move',
            );
        openMenu(event, issue, {
            boardHref: `${base}/board?q=${encodeURIComponent(row.key)}`,
            extra: (
                <>
                    {row.edit && !pending && (
                        <DropdownMenuSub>
                            <DropdownMenuSubTrigger data-testid="timeline-menu-dates">
                                {t(from ? 'views.calendar.reschedule' : 'planning.setDates')}
                            </DropdownMenuSubTrigger>
                            <DropdownMenuSubContent>
                                <DropdownMenuItem onSelect={() => moveTo(day(today))}>
                                    {t('views.calendar.moveToToday')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => moveTo(day(today) + 1)}>
                                    {t('views.calendar.moveToTomorrow')}
                                </DropdownMenuItem>
                                {from && (
                                    <>
                                        <DropdownMenuItem onSelect={() => moveTo(day(from) + 7)}>
                                            {t('views.calendar.moveOneWeek')}
                                        </DropdownMenuItem>
                                        <DropdownMenuSeparator />
                                        <DropdownMenuItem
                                            onSelect={() => change(row.id, { start: null, end: null }, 'move')}
                                        >
                                            {t('planning.clearDates')}
                                        </DropdownMenuItem>
                                    </>
                                )}
                            </DropdownMenuSubContent>
                        </DropdownMenuSub>
                    )}
                    {result && index.has(row.id) && (
                        <DropdownMenuItem onSelect={() => void explain(row.id)}>
                            {t('planning.explain')}
                        </DropdownMenuItem>
                    )}
                </>
            ),
        });
    }
    const baseline = new Map(schedule.baselines.filter((b) => b.slot === slot).map((b) => [b.id, b]));
    const path = new Set<number>();
    const options = {
        teams: new Map<number, string>(),
        epics: new Map<number, string>(),
        releases: new Map(schedule.releases.map((r) => [r.id, `${r.name} ${r.date ?? ''}`])),
    };
    const included = new Set<number>();
    const epicByIssue = new Map<number, number>();
    for (const [i, row] of rows.entries()) {
        const epic = row.epic ? row.id : (epicByIssue.get(row.parent ?? 0) ?? 0);
        epicByIssue.set(row.id, epic);
        if (row.epic) {
            options.epics.set(row.id, `${row.key} ${row.summary}`);
        }
        if (row.team) options.teams.set(row.team, row.teamName ?? String(row.team));
        if (critical && result?.tasks[i + 1]?.critical) path.add(row.id);
        if (filters.teams.length && !filters.teams.includes(row.team ?? 0)) continue;
        if (filters.releases.length && !row.releases.some((id) => filters.releases.includes(id))) continue;
        if (filters.epics.length && !filters.epics.includes(epic)) continue;
        if (filter.active && !matching.has(row.id)) continue;
        if ((plan || filter.failed) && !search.matches(row.key, row.summary, row.teamName)) continue;
        included.add(row.id);
    }
    const visible = sortTimeline(
        rows
            .filter((row) => included.has(row.id))
            .map((row) => {
                const outcome = result?.tasks[index.get(row.id)!];
                const useOutcome = (computed || (scenario && !scenario[row.id])) && outcome?.start;
                return {
                    ...row,
                    edit: scenario !== null || (row.edit && !computed && (!plan || plan.owner)),
                    link: row.link && !scenario && !pending && (!plan || plan.owner),
                    start: useOutcome ? outcome.start.slice(0, 10) : row.start,
                    end: useOutcome ? outcome.finish.slice(0, 10) : row.end,
                };
            }),
        order,
        filter.byId,
    );
    const edges = links.filter((e) => included.has(e.from) && included.has(e.to));
    function download() {
        const blob = new Blob(
            [JSON.stringify({ name: plan?.name ?? project.name, tasks: visible, links: edges, filters }, null, 2)],
            { type: 'application/json' },
        );
        const url = URL.createObjectURL(blob);
        const a = document.createElement('a');
        a.href = url;
        a.download = `${project.key}-timeline.json`;
        a.click();
        URL.revokeObjectURL(url);
    }
    function downloadCsv() {
        const escapeCell = (value: string | number | null | undefined) => {
            const text = value === null || value === undefined ? '' : String(value);
            return /[",\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
        };
        const header = ['Key', 'Summary', 'Start', 'Finish', 'Team', 'Points', 'Minutes', 'Status'];
        const lines = [
            header.map(escapeCell).join(','),
            ...visible.map((row) =>
                [
                    row.key,
                    row.summary,
                    row.start ?? '',
                    row.end ?? '',
                    row.teamName ?? '',
                    row.points ?? '',
                    row.minutes ?? '',
                    row.done ? 'Done' : 'Open',
                ]
                    .map(escapeCell)
                    .join(','),
            ),
        ];
        const blob = new Blob([`\uFEFF${lines.join('\r\n')}\r\n`], { type: 'text/csv;charset=utf-8' });
        const url = URL.createObjectURL(blob);
        const a = document.createElement('a');
        a.href = url;
        a.download = `${project.key}-timeline.csv`;
        a.click();
        URL.revokeObjectURL(url);
    }
    return (
        <ProjectLayout project={project} wide fitViewport tabs activeTab={plan ? 'plan' : 'timeline'}>
            <Head title={plan?.name ?? t('projects.views.timeline')} />
            <section className="scrollbar-thin -mx-1 -mt-1 flex min-h-0 min-w-0 flex-1 flex-col gap-3 overflow-y-auto px-1 pt-1 text-sm">
                <div className="flex flex-wrap items-center gap-1.5">
                    {plan && <h2 className="text-lg font-semibold">{plan.name}</h2>}
                    {plan || filter.failed ? (
                        <ProjectSearch {...search.controls} empty={!visible.length} />
                    ) : (
                        <BoardToolbar {...filter.toolbar} scope="timeline" />
                    )}
                    <TimelineSort order={order} onChange={setOrder} details={filter.ready && !filter.failed} />
                    {plan && (
                        <span>
                            {plan.projects.join(' · ')} {!plan.owner && `· ${t('planning.readOnly')}`}
                        </span>
                    )}
                    <div className="ml-auto flex items-center gap-1.5">
                        <Button
                            variant="outline"
                            size="sm"
                            data-testid="timeline-today-btn"
                            onClick={() => setTodayRequest((n) => n + 1)}
                        >
                            {t('views.calendar.today')}
                        </Button>
                        <Select value={scale} onValueChange={(next) => changeScale(next as Scale)}>
                            <SelectTrigger
                                className="h-8 w-24 text-xs"
                                aria-label={t('planning.scale')}
                                data-testid="timeline-scale-select"
                            >
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {(['day', 'week', 'month', 'quarter'] as const).map((s) => (
                                    <SelectItem key={s} value={s}>
                                        {t(`planning.${s}`)}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                        <ViewSettingsPanel
                            testId="timeline-view-settings-btn"
                            onReset={
                                !plan
                                    ? () => {
                                          setDisplay({});
                                          void save({});
                                      }
                                    : undefined
                            }
                        >
                            <div className="space-y-1.5">
                                <p className="font-semibold text-[var(--text-secondary)]">
                                    {t('projectScheduling.columns')}
                                </p>
                                {availableColumns.map((column) => (
                                    <label
                                        key={column}
                                        className="flex cursor-pointer items-center justify-between py-0.5"
                                    >
                                        <span>{t(timelineColumns[column])}</span>
                                        <Switch
                                            checked={columns.includes(column)}
                                            onCheckedChange={(checked) => {
                                                const selected = new Set(selectedColumns);
                                                if (checked) selected.add(column);
                                                else selected.delete(column);
                                                void changeDisplay(
                                                    'timelineColumns',
                                                    availableColumns.filter((key) => selected.has(key)),
                                                );
                                            }}
                                        />
                                    </label>
                                ))}
                            </div>
                            <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
                                <label className="grid gap-1">
                                    <span className="font-semibold text-[var(--text-secondary)]">
                                        {t('projectScheduling.colorBy')}
                                    </span>
                                    <Select
                                        value={timelineColor}
                                        onValueChange={(value) =>
                                            void changeDisplay('timelineColor', value as TimelineColorBy)
                                        }
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="epic">{t('issues.epicLink')}</SelectItem>
                                            <SelectItem value="status">{t('views.table.columnsStatus')}</SelectItem>
                                            <SelectItem value="priority">{t('views.table.columnsPriority')}</SelectItem>
                                            <SelectItem value="type">{t('views.table.columnsType')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </label>
                                <label className="flex cursor-pointer items-center justify-between py-0.5">
                                    <span>{t('projectScheduling.dependencies')}</span>
                                    <Switch
                                        checked={dependencies}
                                        onCheckedChange={(checked) =>
                                            void changeDisplay('timelineDependencies', checked)
                                        }
                                    />
                                </label>
                                <label className="flex cursor-pointer items-center justify-between py-0.5">
                                    <span>{t('projectUi.weekends')}</span>
                                    <Switch
                                        checked={timelineWeekends}
                                        onCheckedChange={(checked) => void changeDisplay('timelineWeekends', checked)}
                                    />
                                </label>
                                <label className="flex cursor-pointer items-center justify-between py-0.5">
                                    <span>{t('planning.critical')}</span>
                                    <Switch checked={critical} onCheckedChange={setCritical} />
                                </label>
                                <label className="flex cursor-pointer items-center justify-between py-0.5">
                                    <span>{t('planning.computed')}</span>
                                    <Switch checked={computed} disabled={!!scenario} onCheckedChange={setComputed} />
                                </label>
                            </div>
                            {!plan && (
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
                                            size="sm"
                                            variant="outline"
                                            className="h-7 px-2 text-xs"
                                            disabled={
                                                !dayOffDate || daysOff.length >= 100 || daysOff.includes(dayOffDate)
                                            }
                                            onClick={() => void saveDaysOff([...daysOff, dayOffDate].sort())}
                                        >
                                            +
                                        </Button>
                                    </div>
                                    {daysOff.length > 0 && (
                                        <ul className="max-h-24 space-y-0.5 overflow-y-auto">
                                            {daysOff.map((date) => (
                                                <li
                                                    key={date}
                                                    className="flex items-center justify-between text-[11px]"
                                                >
                                                    <time dateTime={date}>{date}</time>
                                                    <button
                                                        type="button"
                                                        onClick={() =>
                                                            void saveDaysOff(daysOff.filter((d) => d !== date))
                                                        }
                                                        className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                                        aria-label={t('projectScheduling.removeDayOff', { date })}
                                                    >
                                                        ×
                                                    </button>
                                                </li>
                                            ))}
                                        </ul>
                                    )}
                                </fieldset>
                            )}
                            <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
                                <label className="grid gap-1">
                                    <span className="font-semibold text-[var(--text-secondary)]">
                                        {t('planning.baseline')}
                                    </span>
                                    <Select value={String(slot)} onValueChange={(v) => setSlot(Number(v))}>
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {Array.from({ length: 11 }, (_, i) => (
                                                <SelectItem key={i} value={String(i)}>
                                                    {t('planning.baseline')} {i}{' '}
                                                    {schedule.baselines.some((b) => b.slot === i) ? '✓' : ''}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </label>
                                <div className="flex flex-wrap gap-1.5 pt-1">
                                    {schedule.capture && !scenario && (
                                        <Button
                                            variant="outline"
                                            size="sm"
                                            className="h-7 text-xs"
                                            onClick={() =>
                                                router.post(`${base}/baselines`, { slot }, { preserveScroll: true })
                                            }
                                        >
                                            {t('planning.capture')}
                                        </Button>
                                    )}
                                    <Button
                                        size="sm"
                                        variant={scenario ? 'destructive' : 'outline'}
                                        className="h-7 text-xs"
                                        onClick={() => {
                                            setComputed(false);
                                            setScenario(scenario ? null : {});
                                        }}
                                    >
                                        {scenario ? t('planning.discard') : t('planning.scenario')}
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="h-7 text-xs"
                                        onClick={() => setSettings((s) => !s)}
                                    >
                                        {t('projectScheduling.dependencies')} ({links.length})
                                    </Button>
                                </div>
                                {!plan && (
                                    <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
                                        <label className="grid gap-1">
                                            <span className="font-semibold text-[var(--text-secondary)]">
                                                {t('planning.journalCompare')}
                                            </span>
                                            <div className="flex items-center gap-1.5">
                                                <Input
                                                    type="date"
                                                    className="h-7 text-xs"
                                                    value={journalDate}
                                                    disabled={loadingJournal}
                                                    onChange={(e) => void loadJournalSnapshot(e.target.value)}
                                                />
                                                {journalDate && (
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="ghost"
                                                        className="h-7 px-2 text-xs"
                                                        onClick={() => void loadJournalSnapshot('')}
                                                    >
                                                        {t('planning.journalClear')}
                                                    </Button>
                                                )}
                                            </div>
                                        </label>
                                        {schedule.capture && (
                                            <label className="grid gap-1">
                                                <span className="font-semibold text-[var(--text-secondary)]">
                                                    {t('planning.autoShiftMode')}
                                                </span>
                                                <Select
                                                    value={autoShiftMode}
                                                    onValueChange={(v) => void saveAutoShiftMode(v as AutoShiftMode)}
                                                >
                                                    <SelectTrigger className="h-7 text-xs">
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value="manual_warning">
                                                            {t('planning.autoShiftManual')}
                                                        </SelectItem>
                                                        <SelectItem value="shift_on_overlap">
                                                            {t('planning.autoShiftOverlap')}
                                                        </SelectItem>
                                                        <SelectItem value="strict">
                                                            {t('planning.autoShiftStrict')}
                                                        </SelectItem>
                                                    </SelectContent>
                                                </Select>
                                            </label>
                                        )}
                                    </div>
                                )}
                            </div>
                        </ViewSettingsPanel>
                        <Popover>
                            <Tooltip delayDuration={200}>
                                <TooltipTrigger asChild>
                                    <PopoverTrigger asChild>
                                        <Button
                                            className="size-8"
                                            size="icon"
                                            variant="outline"
                                            aria-label={t('projectUi.actions')}
                                            data-testid="timeline-more-btn"
                                        >
                                            <Ellipsis />
                                        </Button>
                                    </PopoverTrigger>
                                </TooltipTrigger>
                                <TooltipContent>{t('projectUi.actions')}</TooltipContent>
                            </Tooltip>
                            <PopoverContent align="end" className="grid w-56 gap-0.5 p-1.5">
                                <Button variant="ghost" size="sm" className="h-8 justify-start gap-2 text-xs" asChild>
                                    <Link href={`${base}/plans`}>
                                        <FolderKanban className="size-3.5 text-[var(--text-muted)]" />
                                        {t('planning.portfolio')}
                                    </Link>
                                </Button>
                                <Button
                                    variant="ghost"
                                    size="sm"
                                    className="h-8 justify-start gap-2 text-xs"
                                    data-testid="timeline-export-csv"
                                    onClick={downloadCsv}
                                >
                                    <FileSpreadsheet className="size-3.5 text-[var(--text-muted)]" />
                                    {t('planning.exportCsv')}
                                </Button>
                                <Button
                                    variant="ghost"
                                    size="sm"
                                    className="h-8 justify-start gap-2 text-xs"
                                    data-testid="timeline-export-json"
                                    onClick={download}
                                >
                                    <Download className="size-3.5 text-[var(--text-muted)]" />
                                    {t('planning.export')}
                                </Button>
                                {!plan && (
                                    <Button
                                        variant="ghost"
                                        size="sm"
                                        className="h-8 justify-start gap-2 text-xs"
                                        aria-pressed={exchange}
                                        onClick={() => setExchange(!exchange)}
                                    >
                                        <ArrowLeftRight className="size-3.5 text-[var(--text-muted)]" />
                                        {t('projectUi.exchange')}
                                    </Button>
                                )}
                            </PopoverContent>
                        </Popover>
                    </div>
                </div>
                {filter.failed && <p role="alert">{t('projectUi.filterError')}</p>}
                {!plan && exchange && (
                    <ScheduleExchange
                        projectId={project.id}
                        scheduleDocument={exchangeDocument}
                        today={today}
                        canImport={schedule.capture}
                        canAnalyzeCosts={schedule.canAnalyzeCosts ?? schedule.capture}
                        baselineSlots={[...new Set(schedule.baselines.map((b) => b.slot))].sort((a, b) => a - b)}
                    />
                )}
                {plan && (
                    <div className="flex flex-wrap items-center gap-3">
                        {(['teams', 'releases', 'epics'] as const).map((key) => (
                            <details key={key} className="relative">
                                <summary className="cursor-pointer">
                                    {t(`planning.${key}`)} ({filters[key].length})
                                </summary>
                                <div className="absolute z-30 max-h-64 w-72 overflow-auto rounded border bg-[var(--bg-canvas)] p-3 shadow">
                                    <Button
                                        size="sm"
                                        variant="ghost"
                                        onClick={() => setFilters({ ...filters, [key]: [] })}
                                    >
                                        {t('planning.all')}
                                    </Button>
                                    {[...options[key]].map(([id, name]) => (
                                        <label key={id} className="block py-1">
                                            <input
                                                type="checkbox"
                                                checked={filters[key].includes(id)}
                                                onChange={(e) =>
                                                    setFilters({
                                                        ...filters,
                                                        [key]: e.target.checked
                                                            ? [...filters[key], id]
                                                            : filters[key].filter((x) => x !== id),
                                                    })
                                                }
                                            />{' '}
                                            {name}
                                        </label>
                                    ))}
                                </div>
                            </details>
                        ))}
                        {plan.owner && (
                            <>
                                <label>
                                    <input
                                        type="checkbox"
                                        checked={shared}
                                        onChange={(e) => setShared(e.target.checked)}
                                    />{' '}
                                    {t('planning.share')}
                                </label>
                                <Button
                                    size="sm"
                                    onClick={() =>
                                        router.patch(
                                            `${base}/plans/${plan.id}`,
                                            { ...filters, shared },
                                            { onError: (e) => toast.error(Object.values(e).join(' ')) },
                                        )
                                    }
                                >
                                    {t('common.save')}
                                </Button>
                            </>
                        )}
                        {plan.shared && (
                            <Button
                                variant="outline"
                                size="sm"
                                onClick={() =>
                                    void navigator.clipboard
                                        .writeText(location.href)
                                        .then(() => toast.success(t('planning.copied')))
                                }
                            >
                                {t('planning.copy')}
                            </Button>
                        )}
                    </div>
                )}
                {scenario && (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--warning-border)] bg-[var(--warning-bg)]/50 px-3 py-2 text-xs">
                        <span>
                            {t('planning.sandbox')} {t('planning.keyboard')}
                        </span>
                        <div className="flex items-center gap-1.5">
                            {!plan && scenarioProposedChanges.length > 0 && (
                                <Button
                                    size="sm"
                                    className="h-7 text-xs"
                                    onClick={() => {
                                        setCommitSourceKind('what_if');
                                        setAutoShiftProposed([]);
                                        setCommitDialogOpen(true);
                                    }}
                                >
                                    {t('planning.applyScenario')} ({scenarioProposedChanges.length})
                                </Button>
                            )}
                            <Button
                                size="sm"
                                variant="outline"
                                className="h-7 text-xs"
                                onClick={() => {
                                    setComputed(false);
                                    setScenario(null);
                                }}
                            >
                                {t('planning.discard')}
                            </Button>
                        </div>
                    </div>
                )}
                {!plan && activeUndo && (
                    <UndoCommitBanner
                        projectId={project.id}
                        undoToken={activeUndo.undoToken}
                        summary={activeUndo.summary}
                        onUndone={() => {
                            setActiveUndo(null);
                            router.reload({ only: ['schedule'] });
                        }}
                    />
                )}
                {ignored.size > 0 && <p role="alert">{t('planning.cycles', { n: ignored.size })}</p>}
                {error && (
                    <p role="alert" className="text-red-600">
                        {t('planning.failed')} {error}
                    </p>
                )}
                {tip && rowsById.get(tip.id) && (
                    <TaskExplainPanel
                        task={rowsById.get(tip.id)!}
                        startExplanation={tip.start}
                        finishExplanation={tip.finish}
                        loading={tip.loading}
                        rowsByUid={rowsByUid}
                        onClose={() => setTip(undefined)}
                        onResetConstraint={(taskId) => {
                            void mutate(`/issues/${taskId}`, 'PATCH', {
                                constraint_type: 'asap',
                                constraint_date: null,
                            });
                            setTip(undefined);
                        }}
                    />
                )}
                {tip?.error && (
                    <p role="alert" className="text-xs text-rose-600">
                        {tip.error}
                    </p>
                )}
                {plan && (
                    <>
                        <p className="text-xs text-[var(--text-muted)]">{t('planning.portfolioCalendarNote')}</p>
                        <PortfolioInsights
                            visible={visible}
                            dependencies={edges}
                            ignored={ignored}
                            schedule={result}
                            scheduleIds={index}
                            error={!!error}
                        />
                    </>
                )}
                <div className="flex min-h-72 flex-1 flex-col overflow-hidden rounded-md border border-[var(--border-default)]">
                    {visible.length > 0 ? (
                        <Gantt
                            items={filter.byId}
                            todayRequest={todayRequest}
                            rows={visible}
                            today={today}
                            scale={scale}
                            columns={columns}
                            daysOff={daysOff}
                            showWeekends={timelineWeekends}
                            colorBy={timelineColor}
                            critical={path}
                            baseline={baseline}
                            journalSnapshot={journalMap}
                            links={dependencies ? edges : []}
                            onRemoveLink={
                                !scenario && (!plan || plan.owner) && rows.some((row) => row.link)
                                    ? setRemoving
                                    : undefined
                            }
                            canExplain={!!result}
                            saving={pending}
                            explaining={tip?.loading ? tip.id : undefined}
                            onChange={change}
                            onLink={connect}
                            onExplain={explain}
                            onOpenMenu={menu && filter.ready && !filter.failed ? openRowMenu : undefined}
                        />
                    ) : (
                        <div className="grid min-h-0 flex-1 place-items-center overflow-y-auto">
                            <EmptyState
                                variant={rows.length ? 'filters' : 'generic'}
                                title={t(rows.length ? 'common.noResults' : 'planning.empty')}
                                description={t(rows.length ? 'planning.noMatchesDesc' : 'planning.emptyDesc')}
                            />
                        </div>
                    )}
                    {!plan && !scenario && creationTypes.length > 0 && (
                        <TableCreateRow projectId={project.id} issueTypes={creationTypes} disabled={pending} />
                    )}
                </div>
                {issueMenu}
                <ConfirmDialog
                    open={!!removing}
                    onOpenChange={(open) => !open && setRemoving(null)}
                    title={t('planning.removeLinkTitle')}
                    description={t('planning.removeLinkDesc', {
                        from: rowsById.get(removing?.from ?? 0)?.key ?? '',
                        to: rowsById.get(removing?.to ?? 0)?.key ?? '',
                    })}
                    confirmLabel={t('common.remove')}
                    cancelLabel={t('common.cancel')}
                    destructive
                    onConfirm={() => {
                        if (removing) void mutate(`/issues/${removing.from}/links`, 'DELETE', { link_id: removing.id });
                        setRemoving(null);
                    }}
                />
                {changes.length > 0 && (
                    <div className="scrollbar-thin max-h-28 shrink-0 overflow-y-auto">
                        {changes.map((c) => (
                            <p key={c.task} className="text-xs">
                                {rowsByUid.get(c.task)?.key}: {c.before?.start} – {c.before?.finish} → {c.after?.start}{' '}
                                – {c.after?.finish}
                            </p>
                        ))}
                    </div>
                )}
                {!plan && (
                    <ScheduleCommitDialog
                        open={commitDialogOpen}
                        onOpenChange={setCommitDialogOpen}
                        projectId={project.id}
                        sourceKind={commitSourceKind}
                        changes={scenarioProposedChanges}
                        onApplied={(res) => {
                            setActiveUndo({ undoToken: res.undoToken, summary: res.summary });
                            setScenario(null);
                            setAutoShiftProposed([]);
                            setComputed(false);
                            router.reload({ only: ['schedule'] });
                        }}
                    />
                )}
                {settings && (
                    <div className="scrollbar-thin max-h-40 shrink-0 overflow-y-auto">
                        {edges.map((e) => {
                            const from = rowsById.get(e.from),
                                to = rowsById.get(e.to);
                            if (!from || !to) return null;
                            return (
                                <div key={e.id} className="flex items-center gap-2 text-xs">
                                    <span>
                                        {from.key} → {to.key} {formatDependencyLabel(e)}
                                    </span>
                                    {ignored.has(e) && <span className="text-rose-600">{t('planning.cycle')}</span>}
                                    {from.link && !scenario && (!plan || plan.owner) && (
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            onClick={() =>
                                                void mutate(`/issues/${from.id}/links`, 'DELETE', { link_id: e.id })
                                            }
                                        >
                                            {t('common.remove')}
                                        </Button>
                                    )}
                                </div>
                            );
                        })}
                    </div>
                )}
            </section>
        </ProjectLayout>
    );
}
