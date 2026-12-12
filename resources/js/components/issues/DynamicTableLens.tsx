import { Link } from '@inertiajs/react';
import { flexRender, type SortingState } from '@tanstack/react-table';
import { getCoreRowModel, getSortedRowModel, type LegacyColumnDef, useLegacyTable } from '@tanstack/react-table/legacy';
import { useVirtualizer } from '@tanstack/react-virtual';
import {
    ArrowUpDown,
    Calculator,
    ChevronDown,
    ChevronRight,
    Columns,
    FolderPlus,
    Layers,
    Loader2,
    Paintbrush,
    Save,
    Search,
    Sigma,
    Trash2,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { TransitionScreenModal, type TransitionSubmitPayload } from '@/components/boards/TransitionScreenModal';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { NumericCellEditor, TableCellEditor } from '@/components/issues/TableCellEditor';
import { TableFormattingModal } from '@/components/issues/TableFormattingModal';
import { TableFormulaModal, TableRollupModal } from '@/components/issues/TableFormulaModal';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import { evaluateConditionalFormatting } from '@/lib/views/conditionalFormatting';
import { evaluateAllFormulaColumns, formatFormulaValue } from '@/lib/views/formulaEngine';
import { computeAllRollups, formatRollupValue } from '@/lib/views/rollupEngine';
import { type FlatTableItem, groupTableIssues } from '@/lib/views/tableGrouping';
import { cn } from '@/lib/utils';
import type { UserSummary } from '@/types/auth';
import type { AvailableTransitionDto, SprintDto, TransitionFieldConfig } from '@/types/board';
import type { IssueTypeDto, LabelDto, PriorityDto, ResolutionDto, StatusDto } from '@/types/issue';
import type { CustomFieldDto } from '@/types/search';
import type {
    ConditionalFormattingRule,
    FormulaColumnConfig,
    FormulaEvalResult,
    FormulaValue,
    RollupColumnConfig,
    TableColumnConfig,
    TableDataResponse,
    TableIssueRowDto,
    TableViewDto,
} from '@/types/views';
import type { Project, TeamDto } from '@/types/org';

export interface DynamicTableLensProps {
    project: Project;
    issues: TableIssueRowDto[];
    totalCount: number;
    hasMore: boolean;
    canEdit: boolean;
    canAssign: boolean;
    canTransition: boolean;
    issueTypes: IssueTypeDto[];
    statuses: StatusDto[];
    priorities: PriorityDto[];
    resolutions?: ResolutionDto[];
    users: UserSummary[];
    teams: TeamDto[];
    sprints: SprintDto[];
    labels: LabelDto[];
    epics: { id: number; key: string; summary: string }[];
    customFields: CustomFieldDto[];
    savedTableViews: TableViewDto[];
    onOpenCreate?: () => void;
}

function formatMinutes(minutes: number | null | undefined): string {
    if (minutes === null || minutes === undefined) return '—';
    const h = Math.floor(minutes / 60);
    const m = minutes % 60;
    if (h > 0 && m > 0) return `${h}h ${m}m`;
    if (h > 0) return `${h}h`;
    return `${m}m`;
}

function extractApiError(payload: unknown, fallback: string): string {
    if (!payload || typeof payload !== 'object') return fallback;
    const obj = payload as Record<string, unknown>;
    if (typeof obj.message === 'string' && obj.message.trim()) return obj.message;
    if (typeof obj.error === 'string' && obj.error.trim()) return obj.error;
    if (obj.errors && typeof obj.errors === 'object') {
        const firstList = Object.values(obj.errors as Record<string, unknown>)[0];
        if (Array.isArray(firstList) && typeof firstList[0] === 'string') return firstList[0];
    }
    return fallback;
}

export function DynamicTableLens({
    project,
    issues: initialIssues,
    totalCount,
    hasMore: initialHasMore,
    canEdit,
    canAssign,
    canTransition,
    issueTypes,
    priorities,
    resolutions = [],
    users,
    teams,
    sprints,
    labels,
    epics,
    customFields,
    savedTableViews: initialViews,
}: DynamicTableLensProps) {
    const { t } = useTranslation();

    const [rows, setRows] = useState<TableIssueRowDto[]>(initialIssues);
    const [loadedCount, setLoadedCount] = useState<number>(initialIssues.length);
    const [isLoadingMore, setIsLoadingMore] = useState<boolean>(initialHasMore);

    const [views, setViews] = useState<TableViewDto[]>(initialViews);
    const initialActiveView = useMemo(
        () => initialViews.find((v) => v.is_default) ?? initialViews[0] ?? null,
        [initialViews],
    );
    const [activeViewId, setActiveViewId] = useState<number | null>(initialActiveView?.id ?? null);

    const [density, setDensity] = useState<'compact' | 'comfortable'>('compact');
    const [searchQuery, setSearchQuery] = useState<string>(
        typeof initialActiveView?.filters_config?.q === 'string' ? initialActiveView.filters_config.q : '',
    );
    const [groupBy, setGroupBy] = useState<string>(initialActiveView?.group_by ?? 'none');
    const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(() => new Set());
    const [sorting, setSorting] = useState<SortingState>(() =>
        Array.isArray(initialActiveView?.sort_config)
            ? initialActiveView.sort_config.map((s) => ({ id: s.id, desc: Boolean(s.desc) }))
            : [],
    );

    const [formulaColumns, setFormulaColumns] = useState<FormulaColumnConfig[]>(
        initialActiveView?.formula_columns ?? [],
    );
    const [rollupColumns, setRollupColumns] = useState<RollupColumnConfig[]>(initialActiveView?.rollup_columns ?? []);
    const [conditionalRules, setConditionalRules] = useState<ConditionalFormattingRule[]>(
        initialActiveView?.conditional_rules ?? [],
    );

    const buildVisibilityFromView = useCallback(
        (view: TableViewDto | null): Record<string, boolean> => {
            const map: Record<string, boolean> = {
                team_id: false,
                sprint_id: false,
                original_estimate_minutes: false,
                remaining_estimate_minutes: false,
                time_spent_minutes: false,
            };
            customFields.forEach((cf, idx) => {
                map[`cf_${cf.id}`] = idx < 3;
            });
            if (view && Array.isArray(view.columns_config) && view.columns_config.length > 0) {
                for (const colCfg of view.columns_config) {
                    map[colCfg.key] = colCfg.visible;
                }
            }
            return map;
        },
        [customFields],
    );

    const [columnVisibility, setColumnVisibility] = useState<Record<string, boolean>>(() =>
        buildVisibilityFromView(initialActiveView),
    );

    // Modals & Popovers
    const [formulaModalOpen, setFormulaModalOpen] = useState(false);
    const [editingFormula, setEditingFormula] = useState<FormulaColumnConfig | null>(null);
    const [rollupModalOpen, setRollupModalOpen] = useState(false);
    const [editingRollup, setEditingRollup] = useState<RollupColumnConfig | null>(null);
    const [formattingModalOpen, setFormattingModalOpen] = useState(false);

    // Save View Modal / Delete AlertDialog
    const [saveViewOpen, setSaveViewOpen] = useState(false);
    const [newViewName, setNewViewName] = useState('');
    const [newViewShared, setNewViewShared] = useState(true);
    const [newViewDefault, setNewViewDefault] = useState(false);
    const [savingView, setSavingView] = useState(false);
    const [deleteViewOpen, setDeleteViewOpen] = useState(false);

    // Workflow Transition Modal
    const [transitionIssue, setTransitionIssue] = useState<TableIssueRowDto | null>(null);
    const [pendingTransition, setPendingTransition] = useState<AvailableTransitionDto | null>(null);
    const [transitionSubmitting, setTransitionSubmitting] = useState(false);
    const [transitionError, setTransitionError] = useState<string | null>(null);

    useEffect(() => {
        setViews(initialViews);
    }, [initialViews]);

    // Progressive chunk fetch for 10,000+ rows (SSR-safe)
    useEffect(() => {
        if (typeof window === 'undefined') return;
        // A fresh first page invalidates the old fetch even when counts match.
        setRows(initialIssues);
        setLoadedCount(initialIssues.length);
        if (!initialHasMore || initialIssues.length >= totalCount) {
            setIsLoadingMore(false);
            return;
        }

        const controller = new AbortController();
        let cancelled = false;

        const fetchRemaining = async () => {
            setIsLoadingMore(true);
            let offset = initialIssues.length;
            const limit = 15_000;

            try {
                while (!cancelled && offset < totalCount) {
                    const res = await fetch(
                        `/projects/${project.id}/issues/table-data?offset=${offset}&limit=${limit}`,
                        {
                            headers: buildJsonHeaders(),
                            signal: controller.signal,
                        },
                    );
                    if (!res.ok) break;
                    const data = (await res.json()) as TableDataResponse;
                    if (cancelled || !Array.isArray(data.rows) || data.rows.length === 0) break;

                    setRows((prev) => {
                        const existingIds = new Set(prev.map((r) => r.id));
                        const nextRows = [...prev];
                        for (const item of data.rows) {
                            if (!existingIds.has(item.id)) {
                                existingIds.add(item.id);
                                nextRows.push(item);
                            }
                        }
                        return nextRows;
                    });
                    offset += data.rows.length;
                    setLoadedCount(offset);
                    if (!data.has_more) break;
                }
            } catch (err) {
                if (!cancelled && !(err instanceof DOMException && err.name === 'AbortError')) {
                    // Non-fatal; keep loaded rows
                }
            } finally {
                if (!cancelled) {
                    setIsLoadingMore(false);
                }
            }
        };

        void fetchRemaining();
        return () => {
            cancelled = true;
            controller.abort();
        };
    }, [project.id, initialHasMore, initialIssues, totalCount]);

    const applyViewConfig = useCallback(
        (view: TableViewDto | null) => {
            setActiveViewId(view?.id ?? null);
            if (!view) {
                setGroupBy('none');
                setFormulaColumns([]);
                setRollupColumns([]);
                setConditionalRules([]);
                setSorting([]);
                setSearchQuery('');
                setColumnVisibility(buildVisibilityFromView(null));
                return;
            }
            setGroupBy(view.group_by ?? 'none');
            setFormulaColumns(view.formula_columns ?? []);
            setRollupColumns(view.rollup_columns ?? []);
            setConditionalRules(view.conditional_rules ?? []);
            setSorting(
                Array.isArray(view.sort_config)
                    ? view.sort_config.map((s) => ({ id: s.id, desc: Boolean(s.desc) }))
                    : [],
            );
            setSearchQuery(typeof view.filters_config?.q === 'string' ? view.filters_config.q : '');
            setColumnVisibility(buildVisibilityFromView(view));
        },
        [buildVisibilityFromView],
    );

    const activeView = useMemo(() => views.find((v) => v.id === activeViewId) ?? null, [views, activeViewId]);

    const epicsById = useMemo(() => {
        const map = new Map<number, { id: number; key: string; summary: string }>();
        for (const e of epics) {
            map.set(e.id, e);
        }
        return map;
    }, [epics]);

    // Roll-ups run over the full loaded project dataset so parent summaries stay accurate
    const rollupValuesByIssue = useMemo<Map<number, Record<string, FormulaValue>>>(
        () => computeAllRollups(rows, rollupColumns),
        [rows, rollupColumns],
    );

    const filteredRows = useMemo(() => {
        const q = searchQuery.trim().toLowerCase();
        if (!q) return rows;
        return rows.filter((r) => {
            if (r.key.toLowerCase().includes(q)) return true;
            if (r.summary.toLowerCase().includes(q)) return true;
            if (r.assignee?.name.toLowerCase().includes(q)) return true;
            if (r.status?.name.toLowerCase().includes(q)) return true;
            if (r.labels?.some((l) => l.name.toLowerCase().includes(q))) return true;
            return false;
        });
    }, [rows, searchQuery]);

    const formulaResultsByIssue = useMemo<Map<number, Record<string, FormulaEvalResult>>>(() => {
        const map = new Map<number, Record<string, FormulaEvalResult>>();
        if (formulaColumns.length === 0) return map;
        for (const row of filteredRows) {
            map.set(
                row.id,
                evaluateAllFormulaColumns(row, formulaColumns, rollupValuesByIssue.get(row.id), customFields),
            );
        }
        return map;
    }, [filteredRows, formulaColumns, rollupValuesByIssue, customFields]);

    // Inline editing handlers with optimistic update & rollback
    const handleCommitStandard = useCallback(
        async (
            issue: TableIssueRowDto,
            patch: Record<string, unknown>,
            optimisticUpdate: (row: TableIssueRowDto) => TableIssueRowDto,
        ) => {
            const snapshot = issue;
            setRows((prev) => prev.map((r) => (r.id === issue.id ? optimisticUpdate(r) : r)));

            try {
                const res = await fetch(`/issues/${issue.id}`, {
                    method: 'PATCH',
                    headers: buildJsonHeaders(),
                    body: JSON.stringify(patch),
                });
                if (!res.ok) {
                    let message = t('views.table.cellUpdateFailed');
                    try {
                        const errJson = (await res.json()) as unknown;
                        message = extractApiError(errJson, message);
                    } catch {
                        // ignore parse error
                    }
                    setRows((prev) => prev.map((r) => (r.id === issue.id ? snapshot : r)));
                    toast.error(message);
                    return;
                }
                const updated = (await res.json()) as Partial<TableIssueRowDto>;
                setRows((prev) =>
                    prev.map((r) =>
                        r.id === issue.id
                            ? {
                                  ...r,
                                  updated_at: updated.updated_at ?? r.updated_at,
                              }
                            : r,
                    ),
                );
            } catch {
                setRows((prev) => prev.map((r) => (r.id === issue.id ? snapshot : r)));
                toast.error(t('views.table.cellUpdateFailed'));
            }
        },
        [t],
    );

    const handleCommitCustomField = useCallback(
        async (issue: TableIssueRowDto, fieldKey: string, nextValue: unknown) => {
            const snapshot = issue;
            setRows((prev) =>
                prev.map((r) =>
                    r.id === issue.id
                        ? {
                              ...r,
                              custom_fields: {
                                  ...r.custom_fields,
                                  [fieldKey]: nextValue,
                              },
                          }
                        : r,
                ),
            );

            try {
                const res = await fetch(`/issues/${issue.id}`, {
                    method: 'PATCH',
                    headers: buildJsonHeaders(),
                    body: JSON.stringify({
                        custom_fields: {
                            [fieldKey]: nextValue,
                        },
                    }),
                });
                if (!res.ok) {
                    let message = t('views.table.cellUpdateFailed');
                    try {
                        const errJson = (await res.json()) as unknown;
                        message = extractApiError(errJson, message);
                    } catch {
                        // ignore
                    }
                    setRows((prev) => prev.map((r) => (r.id === issue.id ? snapshot : r)));
                    toast.error(message);
                    return;
                }
                const updated = (await res.json()) as Partial<TableIssueRowDto>;
                if (updated.custom_fields) {
                    setRows((prev) =>
                        prev.map((r) =>
                            r.id === issue.id
                                ? {
                                      ...r,
                                      custom_fields: updated.custom_fields ?? r.custom_fields,
                                      updated_at: updated.updated_at ?? r.updated_at,
                                  }
                                : r,
                        ),
                    );
                }
            } catch {
                setRows((prev) => prev.map((r) => (r.id === issue.id ? snapshot : r)));
                toast.error(t('views.table.cellUpdateFailed'));
            }
        },
        [t],
    );

    const executeTransitionRequest = useCallback(
        async (
            issue: TableIssueRowDto,
            transition: AvailableTransitionDto,
            payload: Partial<TransitionSubmitPayload>,
            isModalSubmit: boolean,
        ) => {
            const snapshot = issue;
            if (!isModalSubmit) {
                setRows((prev) =>
                    prev.map((r) =>
                        r.id === issue.id
                            ? {
                                  ...r,
                                  status_id: transition.to_status_id,
                                  status: transition.to_status,
                              }
                            : r,
                    ),
                );
            } else {
                setTransitionSubmitting(true);
                setTransitionError(null);
            }

            try {
                const res = await fetch(`/issues/${issue.id}/transitions`, {
                    method: 'POST',
                    headers: buildJsonHeaders(),
                    body: JSON.stringify({
                        transition_id: transition.id,
                        to_status_id: transition.to_status_id,
                        ...payload,
                    }),
                });

                if (res.ok) {
                    const updated = (await res.json()) as Partial<TableIssueRowDto>;
                    setRows((prev) =>
                        prev.map((r) =>
                            r.id === issue.id
                                ? {
                                      ...r,
                                      status_id: updated.status_id ?? transition.to_status_id,
                                      status: transition.to_status,
                                      assignee_id:
                                          updated.assignee_id !== undefined ? updated.assignee_id : r.assignee_id,
                                      priority_id: updated.priority_id ?? r.priority_id,
                                      story_points:
                                          updated.story_points !== undefined ? updated.story_points : r.story_points,
                                      start_date: updated.start_date !== undefined ? updated.start_date : r.start_date,
                                      due_date: updated.due_date !== undefined ? updated.due_date : r.due_date,
                                      custom_fields: updated.custom_fields ?? r.custom_fields,
                                      updated_at: updated.updated_at ?? r.updated_at,
                                  }
                                : r,
                        ),
                    );
                    if (isModalSubmit) {
                        setTransitionIssue(null);
                        setPendingTransition(null);
                    }
                    return;
                }

                if (!isModalSubmit) {
                    setRows((prev) => prev.map((r) => (r.id === issue.id ? snapshot : r)));
                }

                let errPayload: Record<string, unknown> = {};
                try {
                    errPayload = (await res.json()) as Record<string, unknown>;
                } catch {
                    // ignore
                }
                const message = extractApiError(errPayload, t('views.table.cellUpdateFailed'));

                if (
                    res.status === 422 &&
                    !isModalSubmit &&
                    (errPayload.requires_screen ||
                        errPayload.requires_comment ||
                        Array.isArray(errPayload.transition_fields))
                ) {
                    const enrichedTransition: AvailableTransitionDto = {
                        ...transition,
                        requires_screen: Boolean(errPayload.requires_screen ?? transition.requires_screen),
                        requires_comment: Boolean(errPayload.requires_comment ?? transition.requires_comment),
                        transition_fields: Array.isArray(errPayload.transition_fields)
                            ? (errPayload.transition_fields as TransitionFieldConfig[])
                            : transition.transition_fields,
                    };
                    setTransitionIssue(snapshot);
                    setPendingTransition(enrichedTransition);
                    setTransitionError(null);
                    return;
                }

                if (isModalSubmit) {
                    setTransitionError(message);
                } else {
                    toast.error(message);
                }
            } catch {
                if (!isModalSubmit) {
                    setRows((prev) => prev.map((r) => (r.id === issue.id ? snapshot : r)));
                    toast.error(t('views.table.cellUpdateFailed'));
                } else {
                    setTransitionError(t('views.table.cellUpdateFailed'));
                }
            } finally {
                if (isModalSubmit) {
                    setTransitionSubmitting(false);
                }
            }
        },
        [t],
    );

    const handleTransitionSelect = useCallback(
        (issue: TableIssueRowDto, transition: AvailableTransitionDto) => {
            if (transition.to_status_id === issue.status_id) return;
            if (transition.requires_screen || transition.requires_comment || transition.transition_fields.length > 0) {
                setTransitionIssue(issue);
                setPendingTransition(transition);
                setTransitionError(null);
                return;
            }
            void executeTransitionRequest(issue, transition, {}, false);
        },
        [executeTransitionRequest],
    );

    // TanStack Table column definitions
    const columns = useMemo<LegacyColumnDef<TableIssueRowDto>[]>(() => {
        const estimateCell = (
            issue: TableIssueRowDto,
            field: 'original_estimate_minutes' | 'remaining_estimate_minutes',
        ) => (
            <NumericCellEditor
                value={issue[field]}
                disabled={!canEdit}
                display={formatMinutes(issue[field])}
                minutesLabel={t('views.table.estimateMinutes')}
                onCommit={(value) => {
                    if (value === issue[field]) return;
                    void handleCommitStandard(issue, { [field]: value }, (row) => ({
                        ...row,
                        [field]: value,
                        remaining_estimate_minutes:
                            field === 'remaining_estimate_minutes' ? value : (row.remaining_estimate_minutes ?? value),
                    }));
                }}
            />
        );
        const cols: LegacyColumnDef<TableIssueRowDto>[] = [
            {
                id: 'key',
                accessorKey: 'key',
                header: t('views.table.columnsKey'),
                size: 112,
                cell: ({ row }) => (
                    <div className="flex items-center gap-1.5">
                        <IssueTypeIcon
                            slug={row.original.issue_type.slug}
                            icon={row.original.issue_type.icon}
                            color={row.original.issue_type.color}
                            size={14}
                        />
                        <Link
                            href={`/browse/${row.original.key}`}
                            className="font-mono text-xs font-semibold text-[var(--accent-fg)] hover:underline"
                        >
                            {row.original.key}
                        </Link>
                    </div>
                ),
            },
            {
                id: 'summary',
                accessorKey: 'summary',
                header: t('views.table.columnsSummary'),
                size: 280,
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey="summary"
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            },
            {
                id: 'issue_type',
                header: t('views.table.columnsType'),
                size: 115,
                accessorFn: (row) => row.issue_type.name,
                cell: ({ row }) => (
                    <span className="inline-flex items-center gap-1.5 text-xs text-[var(--text-secondary)]">
                        <IssueTypeIcon
                            slug={row.original.issue_type.slug}
                            icon={row.original.issue_type.icon}
                            color={row.original.issue_type.color}
                            size={13}
                        />
                        {canEdit ? (
                            <select
                                aria-label={`${row.original.key} ${t('views.table.columnsType')}`}
                                className="min-w-0 truncate bg-transparent"
                                value={row.original.issue_type_id}
                                onChange={(event) => {
                                    const type = issueTypes.find((item) => item.id === Number(event.target.value));
                                    if (!type || type.id === row.original.issue_type_id) return;
                                    void handleCommitStandard(row.original, { issue_type_id: type.id }, (issue) => ({
                                        ...issue,
                                        issue_type_id: type.id,
                                        issue_type: type,
                                    }));
                                }}
                            >
                                {issueTypes
                                    .filter(
                                        (type) =>
                                            type.hierarchy_level === row.original.issue_type.hierarchy_level &&
                                            type.is_subtask === row.original.issue_type.is_subtask,
                                    )
                                    .map((type) => (
                                        <option key={type.id} value={type.id}>
                                            {type.name}
                                        </option>
                                    ))}
                            </select>
                        ) : (
                            <span className="truncate">{row.original.issue_type.name}</span>
                        )}
                    </span>
                ),
            },
            {
                id: 'status_id',
                header: t('views.table.columnsStatus'),
                size: 145,
                accessorFn: (row) => row.status.name,
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey="status_id"
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            },
            {
                id: 'priority_id',
                header: t('views.table.columnsPriority'),
                size: 120,
                accessorFn: (row) => row.priority.rank,
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey="priority_id"
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            },
            {
                id: 'assignee_id',
                header: t('views.table.columnsAssignee'),
                size: 150,
                accessorFn: (row) => row.assignee?.name ?? '',
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey="assignee_id"
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            },
            {
                id: 'story_points',
                accessorKey: 'story_points',
                header: t('views.table.columnsPoints'),
                size: 90,
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey="story_points"
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            },
            {
                id: 'start_date',
                accessorKey: 'start_date',
                header: t('views.table.columnsStartDate'),
                size: 118,
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey="start_date"
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            },
            {
                id: 'due_date',
                accessorKey: 'due_date',
                header: t('views.table.columnsDueDate'),
                size: 118,
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey="due_date"
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            },
            {
                id: 'sprint_id',
                header: t('views.table.columnsSprint'),
                size: 140,
                accessorFn: (row) => row.sprint?.name ?? '',
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey="sprint_id"
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            },
            {
                id: 'team_id',
                header: t('views.table.columnsTeam'),
                size: 135,
                accessorFn: (row) => row.team?.name ?? '',
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey="team_id"
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            },
            {
                id: 'labels',
                header: t('views.table.columnsLabels'),
                size: 160,
                accessorFn: (row) => row.labels.map((l) => l.name).join(', '),
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey="labels"
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            },
            {
                id: 'original_estimate_minutes',
                accessorKey: 'original_estimate_minutes',
                header: t('views.table.columnsOriginalEstimate'),
                size: 105,
                cell: ({ row }) => estimateCell(row.original, 'original_estimate_minutes'),
            },
            {
                id: 'remaining_estimate_minutes',
                accessorKey: 'remaining_estimate_minutes',
                header: t('views.table.columnsRemainingEstimate'),
                size: 105,
                cell: ({ row }) => estimateCell(row.original, 'remaining_estimate_minutes'),
            },
            {
                id: 'time_spent_minutes',
                accessorKey: 'time_spent_minutes',
                header: t('views.table.columnsTimeSpent'),
                size: 95,
                cell: ({ row }) => (
                    <span className="font-mono text-xs text-[var(--text-muted)]">
                        {formatMinutes(row.original.time_spent_minutes)}
                    </span>
                ),
            },
        ];

        for (const cf of customFields) {
            const cfKey = `cf_${cf.id}`;
            cols.push({
                id: cfKey,
                header: cf.name,
                size: 145,
                accessorFn: (row) => row.custom_fields?.[cfKey] ?? null,
                cell: ({ row }) => (
                    <TableCellEditor
                        issue={row.original}
                        fieldKey={cfKey}
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        priorities={priorities}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        customField={cf}
                        onCommitStandard={handleCommitStandard}
                        onCommitCustomField={handleCommitCustomField}
                        onTransitionSelect={handleTransitionSelect}
                    />
                ),
            });
        }

        for (const rc of rollupColumns) {
            const colId = `rollup:${rc.key}`;
            cols.push({
                id: colId,
                header: rc.name,
                size: 135,
                accessorFn: (row) => rollupValuesByIssue.get(row.id)?.[rc.key] ?? null,
                cell: ({ row }) => {
                    const val = rollupValuesByIssue.get(row.original.id)?.[rc.key] ?? null;
                    return (
                        <button
                            type="button"
                            onClick={() => {
                                setEditingRollup(rc);
                                setRollupModalOpen(true);
                            }}
                            className="w-full truncate rounded px-1 py-0.5 text-left font-mono text-xs text-[var(--text-primary)] hover:bg-[var(--bg-subtle)]"
                            title={`${rc.aggregation} (${rc.scope})`}
                        >
                            {formatRollupValue(val, rc)}
                        </button>
                    );
                },
            });
        }

        for (const fc of formulaColumns) {
            const colId = `formula:${fc.key}`;
            cols.push({
                id: colId,
                header: fc.name,
                size: 140,
                accessorFn: (row) => {
                    const res = formulaResultsByIssue.get(row.id)?.[fc.key];
                    return res?.ok ? res.value : null;
                },
                cell: ({ row }) => {
                    const res = formulaResultsByIssue.get(row.original.id)?.[fc.key] ?? {
                        ok: true,
                        value: null,
                    };
                    const formatted = formatFormulaValue(res, fc.format);
                    return (
                        <button
                            type="button"
                            onClick={() => {
                                setEditingFormula(fc);
                                setFormulaModalOpen(true);
                            }}
                            className={cn(
                                'w-full truncate rounded px-1 py-0.5 text-left font-mono text-xs hover:bg-[var(--bg-subtle)]',
                                !res.ok ? 'font-semibold text-[var(--danger-fg)]' : 'text-[var(--text-primary)]',
                            )}
                            title={res.ok ? fc.expression : res.message}
                        >
                            {formatted}
                        </button>
                    );
                },
            });
        }

        return cols;
    }, [
        t,
        canEdit,
        canAssign,
        canTransition,
        issueTypes,
        priorities,
        users,
        teams,
        sprints,
        labels,
        customFields,
        rollupColumns,
        formulaColumns,
        rollupValuesByIssue,
        formulaResultsByIssue,
        handleCommitStandard,
        handleCommitCustomField,
        handleTransitionSelect,
    ]);

    const table = useLegacyTable({
        data: filteredRows,
        columns,
        state: {
            sorting,
            columnVisibility,
        },
        onSortingChange: setSorting,
        onColumnVisibilityChange: setColumnVisibility,
        getCoreRowModel: getCoreRowModel(),
        getSortedRowModel: getSortedRowModel(),
    });

    const sortedTableRows = table.getRowModel().rows;
    const rowModelByIssueId = useMemo(() => {
        const map = new Map<number, (typeof sortedTableRows)[number]>();
        for (const r of sortedTableRows) {
            map.set(r.original.id, r);
        }
        return map;
    }, [sortedTableRows]);

    const sortedIssues = useMemo(() => sortedTableRows.map((r) => r.original), [sortedTableRows]);

    const flatItems = useMemo<FlatTableItem[]>(
        () =>
            groupTableIssues({
                issues: sortedIssues,
                groupBy,
                collapsedGroups,
                formulaResultsByIssue,
                rollupValuesByIssue,
                epicsById,
                customFields,
                labels: {
                    unassigned: t('views.table.unassigned'),
                    noDueDate: t('views.table.noDueDate'),
                    overdue: t('views.table.overdue'),
                    today: t('views.table.today'),
                    thisWeek: t('views.table.thisWeek'),
                    later: t('views.table.later'),
                    unlabeled: t('views.table.unlabeled'),
                },
            }),
        [
            sortedIssues,
            groupBy,
            collapsedGroups,
            formulaResultsByIssue,
            rollupValuesByIssue,
            epicsById,
            customFields,
            t,
        ],
    );

    const rowHeight = density === 'compact' ? 34 : 42;
    const scrollContainerRef = useRef<HTMLDivElement | null>(null);

    const rowVirtualizer = useVirtualizer({
        count: flatItems.length,
        getScrollElement: () => scrollContainerRef.current,
        estimateSize: () => rowHeight,
        overscan: 15,
    });

    useEffect(() => {
        rowVirtualizer.measure();
    }, [density, rowVirtualizer]);

    const virtualItems = rowVirtualizer.getVirtualItems();
    const totalSize = rowVirtualizer.getTotalSize();
    const paddingTop = virtualItems.length > 0 ? virtualItems[0].start : 0;
    const paddingBottom =
        virtualItems.length > 0 ? Math.max(0, totalSize - virtualItems[virtualItems.length - 1].end) : 0;

    const visibleLeafColumns = table.getVisibleLeafColumns();
    const totalTableWidth = useMemo(
        () => visibleLeafColumns.reduce((sum, col) => sum + (col.getSize() || 130), 0),
        [visibleLeafColumns],
    );

    const toggleGroupCollapsed = (groupKey: string) => {
        setCollapsedGroups((prev) => {
            const next = new Set(prev);
            if (next.has(groupKey)) next.delete(groupKey);
            else next.add(groupKey);
            return next;
        });
    };

    const serializeColumnsConfig = (): TableColumnConfig[] =>
        table.getAllLeafColumns().map((col, idx) => ({
            key: col.id,
            visible: col.getIsVisible(),
            width: col.getSize(),
            order: idx,
        }));

    const handleSaveExistingView = async () => {
        if (!activeView || activeView.can_edit === false) {
            setNewViewName(activeView ? `${activeView.name} (copy)` : '');
            setSaveViewOpen(true);
            return;
        }
        setSavingView(true);
        try {
            const res = await fetch(`/projects/${project.id}/table-views/${activeView.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    columns_config: serializeColumnsConfig(),
                    formula_columns: formulaColumns,
                    rollup_columns: rollupColumns,
                    group_by: groupBy === 'none' ? null : groupBy,
                    sort_config: sorting.map((s) => ({ id: s.id, desc: s.desc })),
                    conditional_rules: conditionalRules,
                    filters_config: { q: searchQuery },
                }),
            });
            if (!res.ok) {
                const err = (await res.json().catch(() => ({}))) as unknown;
                toast.error(extractApiError(err, t('views.table.cellUpdateFailed')));
                return;
            }
            const updated = (await res.json()) as TableViewDto;
            setViews((prev) => prev.map((v) => (v.id === updated.id ? updated : v)));
            toast.success(t('views.table.viewSaved'));
        } finally {
            setSavingView(false);
        }
    };

    const handleCreateView = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!newViewName.trim()) return;
        setSavingView(true);
        try {
            const res = await fetch(`/projects/${project.id}/table-views`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    name: newViewName.trim(),
                    is_shared: newViewShared,
                    is_default: newViewDefault,
                    columns_config: serializeColumnsConfig(),
                    formula_columns: formulaColumns,
                    rollup_columns: rollupColumns,
                    group_by: groupBy === 'none' ? null : groupBy,
                    sort_config: sorting.map((s) => ({ id: s.id, desc: s.desc })),
                    conditional_rules: conditionalRules,
                    filters_config: { q: searchQuery },
                }),
            });
            if (!res.ok) {
                const err = (await res.json().catch(() => ({}))) as unknown;
                toast.error(extractApiError(err, t('views.table.cellUpdateFailed')));
                return;
            }
            const created = (await res.json()) as TableViewDto;
            setViews((prev) => {
                const mapped = created.is_default ? prev.map((v) => ({ ...v, is_default: false })) : prev;
                return [...mapped, created];
            });
            setActiveViewId(created.id);
            setSaveViewOpen(false);
            setNewViewName('');
            toast.success(t('views.table.viewSaved'));
        } finally {
            setSavingView(false);
        }
    };

    const handleDeleteActiveView = async () => {
        if (!activeView) return;
        const res = await fetch(`/projects/${project.id}/table-views/${activeView.id}`, {
            method: 'DELETE',
            headers: buildJsonHeaders(),
        });
        if (!res.ok) {
            const err = (await res.json().catch(() => ({}))) as unknown;
            toast.error(extractApiError(err, t('views.table.cellUpdateFailed')));
            return;
        }
        const remaining = views.filter((v) => v.id !== activeView.id);
        setViews(remaining);
        applyViewConfig(remaining[0] ?? null);
        setDeleteViewOpen(false);
        toast.success(t('views.table.viewDeleted'));
    };

    const groupByOptions = useMemo(() => {
        const base = [
            { value: 'none', label: t('views.table.groupNone') },
            { value: 'status', label: t('views.table.groupStatus') },
            { value: 'priority', label: t('views.table.groupPriority') },
            { value: 'issue_type', label: t('views.table.groupIssueType') },
            { value: 'assignee', label: t('views.table.groupAssignee') },
            { value: 'team', label: t('views.table.groupTeam') },
            { value: 'epic', label: t('views.table.groupEpic') },
            { value: 'sprint', label: t('views.table.groupSprint') },
            { value: 'labels', label: t('views.table.groupLabels') },
            { value: 'due_date', label: t('views.table.groupDueDate') },
            { value: 'start_date', label: t('views.table.columnsStartDate') },
            { value: 'story_points', label: t('views.table.columnsPoints') },
            { value: 'original_estimate_minutes', label: t('views.table.columnsOriginalEstimate') },
            { value: 'remaining_estimate_minutes', label: t('views.table.columnsRemainingEstimate') },
            { value: 'time_spent_minutes', label: t('views.table.columnsTimeSpent') },
            { value: 'summary', label: t('views.table.columnsSummary') },
            { value: 'key', label: t('views.table.columnsKey') },
        ];
        for (const cf of customFields) {
            base.push({ value: `cf_${cf.id}`, label: cf.name });
        }
        for (const fc of formulaColumns) {
            base.push({ value: `formula:${fc.key}`, label: fc.name });
        }
        for (const rc of rollupColumns) {
            base.push({ value: `rollup:${rc.key}`, label: rc.name });
        }
        return base;
    }, [t, customFields, formulaColumns, rollupColumns]);

    return (
        <div className="space-y-3" data-testid="dynamic-table-lens">
            {/* Toolbar */}
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-2.5">
                <div className="flex flex-wrap items-center gap-2">
                    <div className="relative w-56 sm:w-64">
                        <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                        <Input
                            value={searchQuery}
                            onChange={(e) => setSearchQuery(e.target.value)}
                            placeholder={t('views.table.searchPlaceholder')}
                            className="h-8 pl-8 text-xs"
                            data-testid="table-search-input"
                        />
                    </div>

                    <div className="flex items-center gap-1.5">
                        <Layers className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                        <Select value={groupBy} onValueChange={setGroupBy}>
                            <SelectTrigger className="h-8 w-40 text-xs" data-testid="table-groupby-select">
                                <SelectValue placeholder={t('views.table.groupBy')} />
                            </SelectTrigger>
                            <SelectContent>
                                {groupByOptions.map((opt) => (
                                    <SelectItem key={opt.value} value={opt.value}>
                                        {opt.label}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>

                    {/* Density toggle */}
                    <div className="inline-flex rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-0.5">
                        <button
                            type="button"
                            onClick={() => setDensity('compact')}
                            className={cn(
                                'rounded px-2 py-1 text-[11px] font-medium transition-colors',
                                density === 'compact'
                                    ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]',
                            )}
                        >
                            {t('views.table.densityCompact')}
                        </button>
                        <button
                            type="button"
                            onClick={() => setDensity('comfortable')}
                            className={cn(
                                'rounded px-2 py-1 text-[11px] font-medium transition-colors',
                                density === 'comfortable'
                                    ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]',
                            )}
                        >
                            {t('views.table.densityComfortable')}
                        </button>
                    </div>

                    {isLoadingMore ? (
                        <Badge variant="default" className="gap-1.5 text-[11px]">
                            <Loader2 className="h-3 w-3 animate-spin" />
                            <span>
                                {t('views.table.loadingMore', {
                                    loaded: loadedCount.toLocaleString(),
                                    total: totalCount.toLocaleString(),
                                })}
                            </span>
                        </Badge>
                    ) : (
                        <Badge variant="outline" className="text-[11px] text-[var(--text-muted)]">
                            {t('views.table.rowsCount', { count: filteredRows.length.toLocaleString() })}
                        </Badge>
                    )}
                </div>

                <div className="flex flex-wrap items-center gap-1.5">
                    {/* Columns Popover */}
                    <Popover>
                        <PopoverTrigger asChild>
                            <Button type="button" variant="outline" size="sm" className="h-8 text-xs">
                                <Columns className="h-3.5 w-3.5" />
                                <span>{t('views.table.columns')}</span>
                            </Button>
                        </PopoverTrigger>
                        <PopoverContent align="end" className="w-60 space-y-2 p-3">
                            <div className="text-xs font-semibold">{t('views.table.columns')}</div>
                            <div className="max-h-64 space-y-1.5 overflow-y-auto">
                                {table.getAllLeafColumns().map((col) => (
                                    <label key={col.id} className="flex cursor-pointer items-center gap-2 text-xs">
                                        <Checkbox
                                            checked={col.getIsVisible()}
                                            onCheckedChange={(checked) => col.toggleVisibility(Boolean(checked))}
                                            disabled={col.id === 'key' || col.id === 'summary'}
                                        />
                                        <span className="truncate">
                                            {typeof col.columnDef.header === 'string' ? col.columnDef.header : col.id}
                                        </span>
                                    </label>
                                ))}
                            </div>
                        </PopoverContent>
                    </Popover>

                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-8 text-xs"
                        onClick={() => {
                            setEditingFormula(null);
                            setFormulaModalOpen(true);
                        }}
                        data-testid="add-formula-btn"
                    >
                        <Calculator className="h-3.5 w-3.5" />
                        <span>{t('views.table.addFormulaColumn')}</span>
                    </Button>

                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-8 text-xs"
                        onClick={() => {
                            setEditingRollup(null);
                            setRollupModalOpen(true);
                        }}
                        data-testid="add-rollup-btn"
                    >
                        <Sigma className="h-3.5 w-3.5" />
                        <span>{t('views.table.addRollupColumn')}</span>
                    </Button>

                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-8 text-xs"
                        onClick={() => setFormattingModalOpen(true)}
                        data-testid="conditional-formatting-btn"
                    >
                        <Paintbrush className="h-3.5 w-3.5" />
                        <span>{t('views.table.conditionalFormatting')}</span>
                        {conditionalRules.filter((r) => r.enabled).length > 0 && (
                            <Badge variant="default" className="ml-0.5 h-4 px-1 text-[10px]">
                                {conditionalRules.filter((r) => r.enabled).length}
                            </Badge>
                        )}
                    </Button>

                    {/* Saved Views Selector & Actions */}
                    <Select
                        value={activeViewId ? String(activeViewId) : '__default__'}
                        onValueChange={(val) => {
                            if (val === '__default__') {
                                applyViewConfig(null);
                            } else {
                                const found = views.find((v) => v.id === Number(val)) ?? null;
                                applyViewConfig(found);
                            }
                        }}
                    >
                        <SelectTrigger className="h-8 w-40 text-xs" data-testid="saved-views-select">
                            <SelectValue placeholder={t('views.table.views')} />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="__default__">{t('views.table.defaultView')}</SelectItem>
                            {views.map((v) => (
                                <SelectItem key={v.id} value={String(v.id)}>
                                    {v.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>

                    {activeView && activeView.can_edit !== false && (
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            className="h-8 text-xs"
                            disabled={savingView}
                            onClick={handleSaveExistingView}
                            data-testid="save-view-btn"
                        >
                            <Save className="h-3.5 w-3.5" />
                            <span>{t('views.table.saveView')}</span>
                        </Button>
                    )}

                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-8 text-xs"
                        onClick={() => {
                            setNewViewName('');
                            setSaveViewOpen(true);
                        }}
                        data-testid="save-new-view-btn"
                    >
                        <FolderPlus className="h-3.5 w-3.5" />
                        <span>{t('views.table.saveAsNewView')}</span>
                    </Button>

                    {activeView && activeView.can_edit !== false && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-8 px-2 text-xs text-[var(--danger-fg)]"
                            onClick={() => setDeleteViewOpen(true)}
                            title={t('views.table.deleteView')}
                            data-testid="delete-view-btn"
                        >
                            <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                    )}
                </div>
            </div>

            {/* Virtualized Table */}
            <div className="overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)]">
                <div
                    ref={scrollContainerRef}
                    className="h-[68vh] min-h-[420px] overflow-auto [overflow-anchor:none]"
                    data-testid="table-virtual-scroll"
                >
                    <table
                        className="w-full table-fixed border-collapse text-left text-xs"
                        style={{ minWidth: totalTableWidth }}
                    >
                        <thead className="sticky top-0 z-20 border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                            {table.getHeaderGroups().map((hg) => (
                                <tr key={hg.id}>
                                    {hg.headers.map((header) => {
                                        const canSort = header.column.getCanSort();
                                        return (
                                            <th
                                                key={header.id}
                                                style={{ width: header.getSize() }}
                                                className="border-r border-[var(--border-subtle)] px-2.5 py-2 select-none last:border-r-0"
                                            >
                                                {header.isPlaceholder ? null : canSort ? (
                                                    <button
                                                        type="button"
                                                        onClick={header.column.getToggleSortingHandler()}
                                                        className="inline-flex w-full items-center justify-between gap-1 text-left hover:text-[var(--text-primary)]"
                                                    >
                                                        <span className="truncate">
                                                            {flexRender(
                                                                header.column.columnDef.header,
                                                                header.getContext(),
                                                            )}
                                                        </span>
                                                        <ArrowUpDown className="h-3 w-3 shrink-0 opacity-60" />
                                                    </button>
                                                ) : (
                                                    flexRender(header.column.columnDef.header, header.getContext())
                                                )}
                                            </th>
                                        );
                                    })}
                                </tr>
                            ))}
                        </thead>

                        <tbody>
                            {flatItems.length === 0 ? (
                                <tr>
                                    <td
                                        colSpan={visibleLeafColumns.length}
                                        className="px-4 py-12 text-center text-sm text-[var(--text-muted)]"
                                    >
                                        {t('views.table.emptyRows')}
                                    </td>
                                </tr>
                            ) : (
                                <>
                                    {paddingTop > 0 && (
                                        <tr>
                                            <td
                                                colSpan={visibleLeafColumns.length}
                                                style={{ height: paddingTop, padding: 0, border: 0 }}
                                            />
                                        </tr>
                                    )}

                                    {virtualItems.map((vItem) => {
                                        const item = flatItems[vItem.index];
                                        if (!item) return null;

                                        if (item.kind === 'group') {
                                            return (
                                                <tr
                                                    key={`grp-${item.groupKey}`}
                                                    style={{ height: rowHeight }}
                                                    className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] font-medium"
                                                >
                                                    <td colSpan={visibleLeafColumns.length} className="px-3">
                                                        <button
                                                            type="button"
                                                            onClick={() => toggleGroupCollapsed(item.groupKey)}
                                                            className="flex w-full items-center justify-between gap-3 text-left"
                                                        >
                                                            <span className="inline-flex items-center gap-2 text-xs font-semibold text-[var(--text-primary)]">
                                                                {item.collapsed ? (
                                                                    <ChevronRight className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                                ) : (
                                                                    <ChevronDown className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                                )}
                                                                <span>{item.label}</span>
                                                                <Badge
                                                                    variant="default"
                                                                    className="h-4 px-1.5 text-[10px]"
                                                                >
                                                                    {item.count}
                                                                </Badge>
                                                            </span>
                                                            <span className="flex items-center gap-3 font-mono text-[11px] text-[var(--text-muted)]">
                                                                <span>
                                                                    {item.sumPoints} {t('views.table.columnsPoints')}
                                                                </span>
                                                                <span>{item.donePercent}%</span>
                                                            </span>
                                                        </button>
                                                    </td>
                                                </tr>
                                            );
                                        }

                                        const rowModel = rowModelByIssueId.get(item.issue.id);
                                        if (!rowModel) return null;

                                        const styles = evaluateConditionalFormatting(
                                            item.issue,
                                            conditionalRules,
                                            formulaResultsByIssue.get(item.issue.id),
                                            rollupValuesByIssue.get(item.issue.id),
                                        );

                                        return (
                                            <tr
                                                key={`${item.groupKey}-${item.issue.id}`}
                                                style={{
                                                    height: rowHeight,
                                                    backgroundColor: styles.rowStyle?.bgColor ?? undefined,
                                                    color: styles.rowStyle?.textColor ?? undefined,
                                                }}
                                                className={cn(
                                                    'border-b border-[var(--border-subtle)] transition-colors hover:bg-[var(--bg-surface)]',
                                                    styles.rowStyle?.className,
                                                )}
                                            >
                                                {rowModel.getVisibleCells().map((cell) => {
                                                    const colId = cell.column.id;
                                                    const cellRule =
                                                        styles.cellStyles[colId] ??
                                                        styles.cellStyles[colId.replace(/_id$/, '')];
                                                    return (
                                                        <td
                                                            key={cell.id}
                                                            style={{
                                                                width: cell.column.getSize(),
                                                                backgroundColor: cellRule?.bgColor ?? undefined,
                                                                color: cellRule?.textColor ?? undefined,
                                                            }}
                                                            className={cn(
                                                                'border-r border-[var(--border-subtle)] px-2 align-middle last:border-r-0',
                                                                cellRule?.className,
                                                            )}
                                                        >
                                                            {flexRender(cell.column.columnDef.cell, cell.getContext())}
                                                        </td>
                                                    );
                                                })}
                                            </tr>
                                        );
                                    })}

                                    {paddingBottom > 0 && (
                                        <tr>
                                            <td
                                                colSpan={visibleLeafColumns.length}
                                                style={{ height: paddingBottom, padding: 0, border: 0 }}
                                            />
                                        </tr>
                                    )}
                                </>
                            )}
                        </tbody>
                    </table>
                </div>
            </div>

            {/* Formula Modal */}
            <TableFormulaModal
                open={formulaModalOpen}
                onOpenChange={setFormulaModalOpen}
                initial={editingFormula}
                customFields={customFields}
                rollupColumns={rollupColumns}
                onSave={(col) => {
                    setFormulaColumns((prev) => {
                        const exists = prev.some((c) => c.id === col.id);
                        return exists ? prev.map((c) => (c.id === col.id ? col : c)) : [...prev, col];
                    });
                }}
                onDelete={(id) => {
                    setFormulaColumns((prev) => prev.filter((c) => c.id !== id));
                }}
            />

            {/* Roll-up Modal */}
            <TableRollupModal
                open={rollupModalOpen}
                onOpenChange={setRollupModalOpen}
                initial={editingRollup}
                customFields={customFields}
                onSave={(col) => {
                    setRollupColumns((prev) => {
                        const exists = prev.some((c) => c.id === col.id);
                        return exists ? prev.map((c) => (c.id === col.id ? col : c)) : [...prev, col];
                    });
                }}
                onDelete={(id) => {
                    setRollupColumns((prev) => prev.filter((c) => c.id !== id));
                }}
            />

            {/* Conditional Formatting Modal */}
            <TableFormattingModal
                open={formattingModalOpen}
                onOpenChange={setFormattingModalOpen}
                rules={conditionalRules}
                customFields={customFields}
                formulaColumns={formulaColumns}
                rollupColumns={rollupColumns}
                onSave={setConditionalRules}
            />

            {/* Save As New View Dialog */}
            <Dialog open={saveViewOpen} onOpenChange={setSaveViewOpen}>
                <DialogContent className="max-w-sm" data-testid="save-table-view-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('views.table.saveAsNewView')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={handleCreateView} className="space-y-3.5">
                        <div className="space-y-1">
                            <Label htmlFor="table-view-name">{t('views.table.viewName')}</Label>
                            <Input
                                id="table-view-name"
                                value={newViewName}
                                onChange={(e) => setNewViewName(e.target.value)}
                                maxLength={120}
                                required
                            />
                        </div>
                        <div className="flex items-center justify-between">
                            <Label htmlFor="table-view-shared" className="text-xs">
                                {t('views.table.shareView')}
                            </Label>
                            <Switch id="table-view-shared" checked={newViewShared} onCheckedChange={setNewViewShared} />
                        </div>
                        <div className="flex items-center justify-between">
                            <Label htmlFor="table-view-default" className="text-xs">
                                {t('views.table.setDefaultView')}
                            </Label>
                            <Switch
                                id="table-view-default"
                                checked={newViewDefault}
                                onCheckedChange={setNewViewDefault}
                            />
                        </div>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setSaveViewOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={savingView || !newViewName.trim()}>
                                {savingView ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Delete View Confirmation AlertDialog */}
            <AlertDialog open={deleteViewOpen} onOpenChange={setDeleteViewOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('common.confirmDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('common.confirmDeleteDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={handleDeleteActiveView}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            {/* Workflow Transition Screen Modal */}
            <TransitionScreenModal
                open={Boolean(transitionIssue && pendingTransition)}
                onOpenChange={(open) => {
                    if (!open) {
                        setTransitionIssue(null);
                        setPendingTransition(null);
                        setTransitionError(null);
                    }
                }}
                issueKey={transitionIssue?.key ?? ''}
                transition={pendingTransition}
                metadata={{
                    resolutions,
                    users,
                    priorities,
                    teams,
                    epics,
                    customFields,
                }}
                submitting={transitionSubmitting}
                error={transitionError}
                onSubmit={(payload) => {
                    if (transitionIssue && pendingTransition) {
                        void executeTransitionRequest(transitionIssue, pendingTransition, payload, true);
                    }
                }}
            />
        </div>
    );
}
