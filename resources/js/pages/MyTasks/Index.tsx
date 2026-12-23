import { Head, Link, router } from '@inertiajs/react';
import { CalendarClock, CheckSquare, ChevronDown, ChevronRight, Layers, Search, X } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { TransitionScreenModal, type TransitionSubmitPayload } from '@/components/boards/TransitionScreenModal';
import { EmptyState } from '@/components/empty/EmptyState';
import { getProjectAvatarColor, IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';
import { computeDueBucket } from '@/lib/views/calendarUtils';
import type { AvailableTransitionDto } from '@/types/board';
import type { UserSummary } from '@/types/auth';
import type { PriorityDto } from '@/types/issue';
import type { DueDateBucket, MyTaskIssueDto, MyTasksGroupBy, MyTasksPageProps } from '@/types/views';
import type { TeamDto } from '@/types/org';

type OrgScopedUserSummary = UserSummary & { organization_id: number };

type MyTasksIndexPageProps = MyTasksPageProps & {
    priorities?: PriorityDto[];
    teams?: TeamDto[];
    orgUsers?: OrgScopedUserSummary[];
    totalCount?: number;
};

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

const DUE_BUCKET_ORDER: DueDateBucket[] = ['overdue', 'today', 'this_week', 'later', 'no_due_date'];
const STATUS_CATEGORY_ORDER = ['to_do', 'in_progress', 'done'] as const;

export default function MyTasksIndex({
    groupBy: initialGroupBy,
    selectedOrgId,
    selectedProjectId,
    searchQuery: initialSearchQuery,
    organizations,
    projects,
    resolutions,
    priorities = [],
    teams = [],
    orgUsers = [],
    tasks: initialTasks,
    totalCount = initialTasks.length,
    today,
}: MyTasksIndexPageProps) {
    const { t } = useTranslation();
    const [tasks, setTasks] = useState<MyTaskIssueDto[]>(initialTasks);
    const [groupBy, setGroupBy] = useState<MyTasksGroupBy>(initialGroupBy);
    const [orgFilter, setOrgFilter] = useState<string>(selectedOrgId ? String(selectedOrgId) : 'all');
    const [projectFilter, setProjectFilter] = useState<string>(selectedProjectId ? String(selectedProjectId) : 'all');
    const [searchText, setSearchText] = useState<string>(initialSearchQuery ?? '');
    const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({});
    const [transitionsByIssue, setTransitionsByIssue] = useState<Record<number, AvailableTransitionDto[]>>({});

    const [modalIssue, setModalIssue] = useState<MyTaskIssueDto | null>(null);
    const [pendingTransition, setPendingTransition] = useState<AvailableTransitionDto | null>(null);
    const [transitionModalOpen, setTransitionModalOpen] = useState(false);
    const [transitionErr, setTransitionErr] = useState<string | null>(null);
    const [submittingTransition, setSubmittingTransition] = useState(false);

    useEffect(() => {
        setTasks(initialTasks);
        const seed: Record<number, AvailableTransitionDto[]> = {};
        for (const item of initialTasks) {
            if (item.available_transitions) {
                seed[item.id] = item.available_transitions;
            }
        }
        setTransitionsByIssue(seed);
    }, [initialTasks]);

    useEffect(() => {
        setGroupBy(initialGroupBy);
    }, [initialGroupBy]);

    useEffect(() => {
        setOrgFilter(selectedOrgId ? String(selectedOrgId) : 'all');
    }, [selectedOrgId]);

    useEffect(() => {
        setProjectFilter(selectedProjectId ? String(selectedProjectId) : 'all');
    }, [selectedProjectId]);

    const visibleProjects = useMemo(() => {
        if (orgFilter === 'all') return projects;
        const oid = Number(orgFilter);
        return projects.filter((p) => p.organization_id === oid);
    }, [projects, orgFilter]);

    const applyQueryNavigation = (
        nextGroupBy: MyTasksGroupBy,
        nextOrg: string,
        nextProject: string,
        nextQuery: string,
    ) => {
        const params: Record<string, string> = { group_by: nextGroupBy };
        if (nextOrg !== 'all') params.org_id = nextOrg;
        if (nextProject !== 'all') params.project_id = nextProject;
        if (nextQuery.trim() !== '') params.q = nextQuery.trim();
        router.get('/my-tasks', params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    const filteredTasks = useMemo(() => {
        const q = searchText.trim().toLowerCase();
        return tasks.filter((task) => {
            if (orgFilter !== 'all' && String(task.organization_id) !== orgFilter) return false;
            if (projectFilter !== 'all' && String(task.project_id) !== projectFilter) return false;
            if (
                q &&
                !task.key.toLowerCase().includes(q) &&
                !task.summary.toLowerCase().includes(q) &&
                !task.project_key.toLowerCase().includes(q) &&
                !task.project_name.toLowerCase().includes(q)
            ) {
                return false;
            }
            return true;
        });
    }, [tasks, orgFilter, projectFilter, searchText]);

    const groupLabelFor = (key: string): string => {
        switch (key) {
            case 'overdue':
                return t('views.myTasks.overdue');
            case 'today':
                return t('views.myTasks.today');
            case 'this_week':
                return t('views.myTasks.thisWeek');
            case 'later':
                return t('views.myTasks.later');
            case 'no_due_date':
                return t('views.myTasks.noDueDate');
            case 'to_do':
                return t('views.myTasks.statusToDo');
            case 'in_progress':
                return t('views.myTasks.statusInProgress');
            case 'done':
                return t('views.myTasks.statusDone');
            default:
                return key;
        }
    };

    const groupedSections = useMemo(() => {
        if (groupBy === 'status') {
            return STATUS_CATEGORY_ORDER.map((cat) => ({
                key: cat,
                label: groupLabelFor(cat),
                items: filteredTasks.filter((item) => item.status_category === cat),
            })).filter((g) => g.items.length > 0);
        }
        return DUE_BUCKET_ORDER.map((bucket) => ({
            key: bucket,
            label: groupLabelFor(bucket),
            items: filteredTasks.filter((item) => item.due_bucket === bucket),
        })).filter((g) => g.items.length > 0);
    }, [filteredTasks, groupBy, t]);

    const handleDueDateChange = async (task: MyTaskIssueDto, nextDateRaw: string) => {
        if (!task.can_edit) return;
        const nextDueDate = nextDateRaw.trim() || null;
        if (nextDueDate === task.due_date) return;

        const nextBucket = computeDueBucket(nextDueDate, today);
        const snapshot = tasks;
        setTasks((prev) =>
            prev.map((item) =>
                item.id === task.id ? { ...item, due_date: nextDueDate, due_bucket: nextBucket } : item,
            ),
        );

        try {
            const res = await fetch(`/issues/${task.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ due_date: nextDueDate }),
            });
            if (!res.ok) {
                const body = await res.json().catch(() => null);
                setTasks(snapshot);
                toast.error(extractErrorMessage(body, t('views.myTasks.taskUpdateFailed')));
                return;
            }
            toast.success(t('views.myTasks.taskUpdated'));
        } catch {
            setTasks(snapshot);
            toast.error(t('views.myTasks.taskUpdateFailed'));
        }
    };

    const loadTransitions = async (issueId: number) => {
        try {
            const res = await fetch(`/issues/${issueId}/transitions`, {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) return;
            const data = (await res.json()) as { transitions?: AvailableTransitionDto[] };
            if (Array.isArray(data.transitions)) {
                setTransitionsByIssue((prev) => ({ ...prev, [issueId]: data.transitions! }));
            }
        } catch {
            // Keep existing cached transitions on transient error.
        }
    };

    const executeTransition = async (
        task: MyTaskIssueDto,
        tr: AvailableTransitionDto,
        payload: TransitionSubmitPayload,
        fromModal: boolean,
    ) => {
        const snapshot = tasks;
        if (!fromModal) {
            setTasks((prev) =>
                prev.map((item) =>
                    item.id === task.id
                        ? {
                              ...item,
                              status: tr.to_status,
                              status_category: tr.to_status.category,
                          }
                        : item,
                ),
            );
        } else {
            setSubmittingTransition(true);
            setTransitionErr(null);
        }

        try {
            const res = await fetch(`/issues/${task.id}/transitions`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify(payload),
            });
            if (res.ok) {
                if (fromModal) {
                    setTasks((prev) =>
                        prev.map((item) =>
                            item.id === task.id
                                ? {
                                      ...item,
                                      status: tr.to_status,
                                      status_category: tr.to_status.category,
                                  }
                                : item,
                        ),
                    );
                    setTransitionModalOpen(false);
                    setModalIssue(null);
                    setPendingTransition(null);
                }
                toast.success(t('views.myTasks.taskUpdated'));
                void loadTransitions(task.id);
                return;
            }

            const body = (await res.json().catch(() => null)) as {
                message?: string;
                error?: string;
                requires_screen?: boolean;
                requires_comment?: boolean;
            } | null;

            if (!fromModal) {
                setTasks(snapshot);
            }

            if (res.status === 422 && (body?.requires_screen || body?.requires_comment)) {
                setModalIssue(task);
                setPendingTransition(tr);
                setTransitionErr(body?.message ?? null);
                setTransitionModalOpen(true);
                return;
            }

            const errMsg = extractErrorMessage(body, t('views.myTasks.taskUpdateFailed'));
            if (fromModal) {
                setTransitionErr(errMsg);
            }
            toast.error(errMsg);
        } catch {
            if (!fromModal) {
                setTasks(snapshot);
            }
            toast.error(t('views.myTasks.taskUpdateFailed'));
        } finally {
            if (fromModal) {
                setSubmittingTransition(false);
            }
        }
    };

    const handleSelectStatusTransition = (task: MyTaskIssueDto, transitionIdStr: string) => {
        if (!task.can_transition || transitionIdStr === 'current') return;
        const list = transitionsByIssue[task.id] ?? task.available_transitions ?? [];
        const tr = list.find((item) => String(item.id) === transitionIdStr);
        if (!tr) return;
        if (!tr.allowed) {
            toast.error(tr.denial_reason || t('views.myTasks.taskUpdateFailed'));
            return;
        }
        if (tr.requires_screen || tr.requires_comment) {
            setModalIssue(task);
            setPendingTransition(tr);
            setTransitionErr(null);
            setTransitionModalOpen(true);
            return;
        }
        void executeTransition(
            task,
            tr,
            {
                transition_id: tr.id,
                to_status_id: tr.to_status_id,
                fields: {},
            },
            false,
        );
    };

    const modalMetadata = useMemo(() => {
        if (!modalIssue) {
            return {
                resolutions: [],
                users: [],
                priorities: [],
                teams: [],
                epics: [],
            };
        }
        const orgId = modalIssue.organization_id;
        return {
            resolutions: resolutions.filter((r) => r.organization_id === orgId),
            users: orgUsers.filter((u) => u.organization_id === orgId),
            priorities: priorities.filter((p) => p.organization_id === orgId),
            teams: teams.filter((tm) => tm.organization_id === orgId),
            epics: [],
        };
    }, [modalIssue, resolutions, orgUsers, priorities, teams]);

    const toggleGroupCollapsed = (groupKey: string) => {
        setCollapsedGroups((prev) => ({ ...prev, [groupKey]: !prev[groupKey] }));
    };

    return (
        <AppShell>
            <Head title={t('views.myTasks.title')} />

            <div className="space-y-5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1
                            className="flex items-center gap-2 text-2xl font-bold tracking-tight"
                            data-testid="my-tasks-title"
                        >
                            <CheckSquare className="h-6 w-6 text-[var(--accent-fg)]" />
                            <span>{t('views.myTasks.title')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">{t('views.myTasks.subtitle')}</p>
                    </div>

                    {/* Group by toggle */}
                    <div className="inline-flex rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-1">
                        <button
                            type="button"
                            data-testid="my-tasks-group-due-date"
                            onClick={() => {
                                setGroupBy('due_date');
                                applyQueryNavigation('due_date', orgFilter, projectFilter, searchText);
                            }}
                            className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
                                groupBy === 'due_date'
                                    ? 'bg-[var(--accent-primary)] text-white shadow-2xs'
                                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            <CalendarClock className="h-3.5 w-3.5" />
                            <span>{t('views.myTasks.groupByDueDate')}</span>
                        </button>
                        <button
                            type="button"
                            data-testid="my-tasks-group-status"
                            onClick={() => {
                                setGroupBy('status');
                                applyQueryNavigation('status', orgFilter, projectFilter, searchText);
                            }}
                            className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
                                groupBy === 'status'
                                    ? 'bg-[var(--accent-primary)] text-white shadow-2xs'
                                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            <Layers className="h-3.5 w-3.5" />
                            <span>{t('views.myTasks.groupByStatus')}</span>
                        </button>
                    </div>
                </div>

                {/* Filters */}
                <div className="flex flex-wrap items-center gap-2.5 rounded-xl border border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-2.5">
                    <div className="relative w-64">
                        <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                        <Input
                            value={searchText}
                            onChange={(e) => setSearchText(e.target.value)}
                            onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                    applyQueryNavigation(groupBy, orgFilter, projectFilter, searchText);
                                }
                            }}
                            placeholder={t('views.myTasks.searchPlaceholder')}
                            aria-label={t('views.myTasks.searchPlaceholder')}
                            data-testid="my-tasks-search-input"
                            className="h-8 pl-8 pr-7 text-xs bg-[var(--bg-canvas)]"
                        />
                        {searchText && (
                            <button
                                type="button"
                                aria-label={t('common.close')}
                                onClick={() => {
                                    setSearchText('');
                                    applyQueryNavigation(groupBy, orgFilter, projectFilter, '');
                                }}
                                className="absolute top-1/2 right-1.5 -translate-y-1/2 rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer"
                            >
                                <X className="h-3 w-3" />
                            </button>
                        )}
                    </div>

                    {organizations.length > 0 && (
                        <Select
                            value={orgFilter}
                            onValueChange={(val) => {
                                setOrgFilter(val);
                                const nextProj =
                                    val !== 'all' &&
                                    projectFilter !== 'all' &&
                                    !projects.some(
                                        (p) => String(p.id) === projectFilter && String(p.organization_id) === val,
                                    )
                                        ? 'all'
                                        : projectFilter;
                                setProjectFilter(nextProj);
                                applyQueryNavigation(groupBy, val, nextProj, searchText);
                            }}
                        >
                            <SelectTrigger
                                className="h-8 w-48 text-xs bg-[var(--bg-canvas)]"
                                data-testid="my-tasks-org-filter"
                            >
                                <SelectValue placeholder={t('views.myTasks.allOrganizations')} />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="all">{t('views.myTasks.allOrganizations')}</SelectItem>
                                {organizations.map((org) => (
                                    <SelectItem key={org.id} value={String(org.id)}>
                                        {org.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    )}

                    <Select
                        value={projectFilter}
                        onValueChange={(val) => {
                            setProjectFilter(val);
                            applyQueryNavigation(groupBy, orgFilter, val, searchText);
                        }}
                    >
                        <SelectTrigger
                            className="h-8 w-48 text-xs bg-[var(--bg-canvas)]"
                            data-testid="my-tasks-project-filter"
                        >
                            <SelectValue placeholder={t('views.myTasks.allProjects')} />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="all">{t('views.myTasks.allProjects')}</SelectItem>
                            {visibleProjects.map((p) => (
                                <SelectItem key={p.id} value={String(p.id)}>
                                    {p.key} · {p.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </div>

                {/* Task Groups */}
                {totalCount > initialTasks.length && (
                    <p
                        role="status"
                        className="rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-xs text-[var(--text-secondary)]"
                        data-testid="my-tasks-truncated-notice"
                    >
                        {t('views.myTasks.showingSome', { shown: initialTasks.length, total: totalCount })}
                    </p>
                )}

                {groupedSections.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('views.myTasks.title')}
                        description={t('views.myTasks.empty')}
                    />
                ) : (
                    <div className="space-y-4">
                        {groupedSections.map((section) => {
                            const collapsed = Boolean(collapsedGroups[section.key]);
                            const isOverdueGroup = section.key === 'overdue';
                            return (
                                <Card key={section.key} data-testid={`my-tasks-group-${section.key}`}>
                                    <CardHeader className="border-b border-[var(--border-subtle)] px-4 py-2.5">
                                        <button
                                            type="button"
                                            onClick={() => toggleGroupCollapsed(section.key)}
                                            className="flex w-full items-center justify-between gap-2 text-left cursor-pointer"
                                        >
                                            <div className="flex items-center gap-2">
                                                {collapsed ? (
                                                    <ChevronRight className="h-4 w-4 text-[var(--text-muted)]" />
                                                ) : (
                                                    <ChevronDown className="h-4 w-4 text-[var(--text-muted)]" />
                                                )}
                                                <CardTitle
                                                    className={`text-sm ${
                                                        isOverdueGroup ? 'text-[var(--danger-fg)]' : ''
                                                    }`}
                                                >
                                                    {section.label}
                                                </CardTitle>
                                                <Badge variant={isOverdueGroup ? 'danger' : 'outline'}>
                                                    {section.items.length}
                                                </Badge>
                                            </div>
                                        </button>
                                    </CardHeader>

                                    {!collapsed && (
                                        <CardContent className="divide-y divide-[var(--border-subtle)] p-0">
                                            {section.items.map((task) => {
                                                const transitions =
                                                    transitionsByIssue[task.id] ?? task.available_transitions ?? [];
                                                return (
                                                    <div
                                                        key={task.id}
                                                        data-testid={`my-task-row-${task.key}`}
                                                        className="flex flex-wrap items-center gap-3 px-4 py-2.5 text-sm hover:bg-[var(--bg-surface)]/70"
                                                    >
                                                        <IssueTypeIcon
                                                            slug={task.issue_type.slug}
                                                            icon={task.issue_type.icon}
                                                            color={task.issue_type.color}
                                                            size={15}
                                                            title={task.issue_type.name}
                                                        />

                                                        <Link
                                                            href={`/browse/${task.key}`}
                                                            className="shrink-0 font-mono text-xs font-semibold text-[var(--accent-fg)] hover:underline"
                                                        >
                                                            {task.key}
                                                        </Link>

                                                        <Link
                                                            href={`/browse/${task.key}`}
                                                            className="min-w-[180px] flex-1 truncate font-medium text-[var(--text-primary)] hover:underline"
                                                        >
                                                            {task.summary}
                                                        </Link>

                                                        <Link
                                                            href={`/projects/${task.project_id}/board`}
                                                            className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-default)] bg-[var(--bg-surface)] px-2 py-0.5 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                                        >
                                                            <span
                                                                className="h-2 w-2 rounded-full"
                                                                style={{
                                                                    backgroundColor: getProjectAvatarColor(
                                                                        task.project_avatar_color,
                                                                    ),
                                                                }}
                                                            />
                                                            <span>{task.project_key}</span>
                                                            {organizations.length > 1 && (
                                                                <span className="text-[var(--text-muted)]">
                                                                    · {task.organization_name}
                                                                </span>
                                                            )}
                                                        </Link>

                                                        <span
                                                            className="inline-flex items-center gap-1 text-xs text-[var(--text-secondary)]"
                                                            title={task.priority.name}
                                                        >
                                                            <PriorityIcon
                                                                slug={task.priority.slug}
                                                                color={task.priority.color}
                                                                size={13}
                                                            />
                                                        </span>

                                                        {/* Inline Status Transition Select */}
                                                        <Select
                                                            disabled={!task.can_transition}
                                                            value="current"
                                                            onOpenChange={(open) => {
                                                                if (open) void loadTransitions(task.id);
                                                            }}
                                                            onValueChange={(val) =>
                                                                handleSelectStatusTransition(task, val)
                                                            }
                                                        >
                                                            <SelectTrigger
                                                                className="h-7 w-40 text-xs"
                                                                data-testid={`my-task-status-${task.key}`}
                                                            >
                                                                <StatusBadge
                                                                    name={task.status.name}
                                                                    category={task.status.category}
                                                                    className="text-[10px]"
                                                                />
                                                            </SelectTrigger>
                                                            <SelectContent>
                                                                <SelectItem value="current" disabled>
                                                                    {task.status.name}
                                                                </SelectItem>
                                                                {transitions.map((tr) => (
                                                                    <SelectItem
                                                                        key={tr.id}
                                                                        value={String(tr.id)}
                                                                        disabled={!tr.allowed}
                                                                    >
                                                                        {tr.name} → {tr.to_status.name}
                                                                    </SelectItem>
                                                                ))}
                                                            </SelectContent>
                                                        </Select>

                                                        {/* Inline Due Date Input */}
                                                        <Input
                                                            type="date"
                                                            disabled={!task.can_edit}
                                                            value={task.due_date ?? ''}
                                                            onChange={(e) =>
                                                                void handleDueDateChange(task, e.target.value)
                                                            }
                                                            data-testid={`my-task-due-date-${task.key}`}
                                                            aria-label={t('issues.dueDate')}
                                                            className={`h-7 w-36 text-xs ${
                                                                task.due_bucket === 'overdue' &&
                                                                task.status_category !== 'done'
                                                                    ? 'border-[var(--danger-fg)]/40 text-[var(--danger-fg)]'
                                                                    : ''
                                                            }`}
                                                        />
                                                    </div>
                                                );
                                            })}
                                        </CardContent>
                                    )}
                                </Card>
                            );
                        })}
                    </div>
                )}
            </div>

            {modalIssue && (
                <TransitionScreenModal
                    open={transitionModalOpen}
                    onOpenChange={(open) => {
                        setTransitionModalOpen(open);
                        if (!open) {
                            setModalIssue(null);
                            setPendingTransition(null);
                            setTransitionErr(null);
                        }
                    }}
                    issueKey={modalIssue.key}
                    transition={pendingTransition}
                    metadata={modalMetadata}
                    submitting={submittingTransition}
                    error={transitionErr}
                    onSubmit={(payload) => {
                        if (modalIssue && pendingTransition) {
                            void executeTransition(modalIssue, pendingTransition, payload, true);
                        }
                    }}
                />
            )}
        </AppShell>
    );
}
