import { Link, router, usePage } from '@inertiajs/react';
import { useProjectPreferences } from '@/hooks/useProjectPreferences';
import { BoardToolbar, IssueModePicker } from '@/components/boards/BoardToolbar';
import { useInitialSharedFilters } from '@/hooks/useSharedFilters';
import {
    type BoardFilters,
    EMPTY_FILTERS,
    matchesFilters,
    countActiveFilters,
    hasAnyFilter,
} from '@/components/boards/boardView';
import { flexRender, type SortingState } from '@tanstack/react-table';
import { getCoreRowModel, getSortedRowModel, type LegacyColumnDef, useLegacyTable } from '@tanstack/react-table/legacy';
import { useVirtualizer } from '@tanstack/react-virtual';
import {
    Archive,
    ArrowUpDown,
    ArrowDown,
    ArrowDownToLine,
    ArrowUp,
    ArrowUpToLine,
    ArrowLeft,
    ArrowRight,
    ArrowRightLeft,
    ArrowUpRight,
    BarChart3,
    Clock,
    Copy,
    CopyPlus,
    Download,
    ExternalLink,
    Eye,
    EyeOff,
    FileSpreadsheet,
    FileUp,
    Flag,
    Globe,
    KanbanSquare,
    Link2,
    MessageSquare,
    Paperclip,
    Pin,
    PinOff,
    Printer,
    Calculator,
    ChevronDown,
    ChevronRight,
    Columns,
    Ellipsis,
    FolderPlus,
    Loader2,
    Paintbrush,
    Plus,
    Save,
    RotateCcw,
    Sigma,
    ThumbsUp,
    Trash2,
} from 'lucide-react';
import { type ComponentProps, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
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
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { openIssuePreview, useRegisterIssuePreviewList } from './ProjectIssuePreview';
import { TableGrouping } from './TableGrouping';
import { TableCreateRow } from './TableCreateRow';
import {
    buildListPatches,
    copyListCells,
    isListColumn,
    listCellRange,
    listCellValue,
    readListCells,
    visibleListIssues,
    type CellAddress,
    type CellRange,
    type ListColumn,
    type ListRowPatch,
} from './listCells';
import { buildTableHierarchy } from './tableHierarchy';
import { readColumnLayout, swapColumns } from './tableColumns';
import { keepListedRows, mergeTableRows } from './tableRows';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useDensity } from '@/hooks/useDensity';
import { useTranslation } from '@/i18n';
import { SavedFiltersPicker } from '@/components/projects/SavedFiltersPicker';
import { openIssueCreate } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';
import { defaultIssueType, issueTypesForProject } from '@/lib/project-issue-types';
import { sharedFilterJql } from '@/lib/views/sharedFilters';
import { evaluateConditionalFormatting } from '@/lib/views/conditionalFormatting';
import { evaluateAllFormulaColumns, formatFormulaValue } from '@/lib/views/formulaEngine';
import { computeAllRollups, formatRollupValue } from '@/lib/views/rollupEngine';
import { type FlatTableItem, groupTableIssues } from '@/lib/views/tableGrouping';
import { cn } from '@/lib/utils';
import type { SharedPageProps, UserSummary } from '@/types/auth';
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

function readFilters(config: TableViewDto['filters_config'] = {}): BoardFilters {
    const ids = (key: string) =>
        Array.isArray(config[key]) ? config[key].filter((v): v is number => Number.isSafeInteger(v)) : [];
    const nullable = (key: string) =>
        Array.isArray(config[key]) && config[key].includes('none') ? [...ids(key), 'none' as const] : ids(key);
    const { q, flagged, due, subtasks } = config;
    return {
        ...EMPTY_FILTERS,
        text: typeof q === 'string' ? q : '',
        assigneeIds: nullable('assigneeIds'),
        teamIds: nullable('teamIds'),
        epicIds: nullable('epicIds'),
        parentIds: nullable('parentIds'),
        typeIds: ids('typeIds'),
        statusIds: ids('statusIds'),
        labelIds: ids('labelIds'),
        priorityIds: ids('priorityIds'),
        flagged: flagged === 'flagged' || flagged === 'unflagged' ? flagged : 'any',
        due: due === 'overdue' || due === 'due_soon' || due === 'no_due_date' ? due : 'any',
        subtasks: subtasks === 'has_subtasks' || subtasks === 'is_subtask' ? subtasks : 'any',
    };
}

const useIsomorphicLayoutEffect = typeof window !== 'undefined' ? useLayoutEffect : useEffect;

function TableAction({ label, ...props }: ComponentProps<typeof Button> & { label: string }) {
    return (
        <Tooltip delayDuration={200}>
            <TooltipTrigger asChild>
                <Button
                    type="button"
                    variant="outline"
                    size="icon"
                    className="relative size-8 shrink-0"
                    aria-label={label}
                    {...props}
                />
            </TooltipTrigger>
            <TooltipContent>{label}</TooltipContent>
        </Tooltip>
    );
}

export interface DynamicTableLensProps {
    project: Project;
    issues: TableIssueRowDto[];
    totalCount: number;
    hasMore: boolean;
    tableQuery?: string;
    canEdit: boolean;
    canAssign: boolean;
    canTransition: boolean;
    canDelete?: boolean;
    canLink?: boolean;
    canComment?: boolean;
    canWork?: boolean;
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
    tableQuery = '',
    canEdit,
    canAssign,
    canTransition,
    canDelete = false,
    canLink = false,
    canComment = false,
    canWork = false,
    issueTypes,
    statuses,
    priorities,
    resolutions = [],
    users,
    teams,
    sprints,
    labels,
    epics,
    customFields,
    savedTableViews: initialViews,
    onOpenCreate,
}: DynamicTableLensProps) {
    const { t } = useTranslation();

    const [rows, setRows] = useState<TableIssueRowDto[]>(initialIssues);
    const [selectedIds, setSelectedIds] = useState(new Set<number>());
    const [bulkPriority, setBulkPriority] = useState('');
    const [bulkAssignee, setBulkAssignee] = useState('');
    const [bulkStatus, setBulkStatus] = useState('');
    const [bulkSprint, setBulkSprint] = useState('');
    const [bulkTeam, setBulkTeam] = useState('');
    const [bulkDeleteConfirm, setBulkDeleteConfirm] = useState<number[] | null>(null);
    const [bulkBusy, setBulkBusy] = useState(false);
    const draggingRange = useRef(false);
    const [fillColumnValues, setFillColumnValues] = useState<Partial<Record<ListColumn, string>>>({});
    const inlinePending = useRef(new Set<number>());
    const batchPending = useRef(false);
    const loadedListKey = useRef<string | null>(null);
    const [cellRange, setCellRange] = useState<CellRange | null>(null);
    const [cellMenu, setCellMenu] = useState<{
        row: TableIssueRowDto;
        range: CellRange | null;
        x: number;
        y: number;
    } | null>(null);
    const [cellEditor, setCellEditor] = useState<
        | ({ rows: TableIssueRowDto[]; columns: ListColumn[]; appliedValues?: ReadonlyMap<number, string[]> } & (
              | { mode: 'grid'; values: string[][] }
              | { mode: 'paste'; text: string }
          ))
        | null
    >(null);
    const [cellError, setCellError] = useState('');
    const menuCell = useRef<HTMLTableCellElement>(null);
    const [loadedCount, setLoadedCount] = useState<number>(initialIssues.length);
    const [isLoadingMore, setIsLoadingMore] = useState<boolean>(initialHasMore);

    const [views, setViews] = useState<TableViewDto[]>(initialViews);
    const page = usePage<SharedPageProps>();
    const requestedList = new URLSearchParams(page.url.split('?')[1]).get('list');
    const { preferences, save: savePreferences } = useProjectPreferences(project.id);
    const pinnedLists = (preferences.pinnedLists ?? []).map((v) => v.id);
    const [pinningList, setPinningList] = useState(false);
    const initialActiveView = useMemo(
        () =>
            requestedList
                ? (initialViews.find((v) => String(v.id) === requestedList) ?? null)
                : (initialViews.find((v) => v.is_default) ?? null),
        [initialViews, requestedList],
    );
    const [activeViewId, setActiveViewId] = useState<number | null>(initialActiveView?.id ?? null);

    const { density } = useDensity();
    const currentUserId = page.props.auth?.user?.id;
    const canAccessAdmin = Boolean(page.props.canAccessAdmin);
    const shared = useInitialSharedFilters(project.id);
    const [filters, setFilters] = useState(() => {
        const incoming = new URLSearchParams(page.url.split('?')[1]).get('summaryFilters');
        if (incoming) {
            try {
                const parsed: unknown = JSON.parse(incoming);
                if (parsed && typeof parsed === 'object') return readFilters({ ...parsed });
            } catch {
                /* Ignore malformed shared links. */
            }
        }
        return shared && (!initialActiveView || new URLSearchParams(page.url.split('?')[1]).has('shared'))
            ? { ...EMPTY_FILTERS, ...shared }
            : readFilters(initialActiveView?.filters_config);
    });
    const { text: searchQuery, ...criteria } = filters;
    const changeFilters = (next: BoardFilters) => {
        if (bulkBusy) return;
        setSelectedIds(new Set());
        setBulkPriority('');
        setBulkAssignee('');
        setCellRange(null);
        setFilters(next);
    };
    const [groupBy, setGroupBy] = useState<string>(initialActiveView?.group_by ?? 'none');
    const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(() => new Set());
    const [collapsedIssues, setCollapsedIssues] = useState<Set<string>>(() => new Set());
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
                    if (colCfg.key === 'key') continue;
                    map[colCfg.key] = colCfg.key === 'summary' ? true : colCfg.visible;
                }
            }
            return map;
        },
        [customFields],
    );

    const initialLayout = useMemo(() => readColumnLayout(initialActiveView?.columns_config), [initialActiveView]);
    const [columnSizing, setColumnSizing] = useState(initialLayout.sizing);
    const [columnOrder, setColumnOrder] = useState(initialLayout.order);
    const [columnPinning, setColumnPinning] = useState(initialLayout.pinning);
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
    const [inlineCreateOpen, setInlineCreateOpen] = useState(false);
    const [deleteViewOpen, setDeleteViewOpen] = useState(false);
    const [openRowMenuId, setOpenRowMenuId] = useState<number | null>(null);
    const [rowActionBusyId, setRowActionBusyId] = useState<number | null>(null);
    const [cloneTarget, setCloneTarget] = useState<TableIssueRowDto | null>(null);
    const [cloneSummary, setCloneSummary] = useState('');
    const [cloneLinkToSource, setCloneLinkToSource] = useState(true);
    const [cloneIncludeSubtasks, setCloneIncludeSubtasks] = useState(false);
    const [cloneIncludeLinks, setCloneIncludeLinks] = useState(false);
    const [cloneSubmitting, setCloneSubmitting] = useState(false);
    const [cloneError, setCloneError] = useState('');
    const [webLinkTarget, setWebLinkTarget] = useState<TableIssueRowDto | null>(null);
    const [webLinkUrl, setWebLinkUrl] = useState('');
    const [webLinkTitle, setWebLinkTitle] = useState('');
    const [webLinkSubmitting, setWebLinkSubmitting] = useState(false);
    const [webLinkError, setWebLinkError] = useState('');
    const [toolbarMoreOpen, setToolbarMoreOpen] = useState(false);
    const [toolbarExportOpen, setToolbarExportOpen] = useState(false);
    const [hideDone, setHideDone] = useState(false);
    const [showHierarchy, setShowHierarchy] = useState(true);
    const [toolbarTier, setToolbarTier] = useState<0 | 1 | 2 | 3 | 4>(0);
    const [toolbarWidth, setToolbarWidth] = useState<number | null>(null);
    const toolbarRef = useRef<HTMLDivElement | null>(null);
    const overflowedAtRef = useRef<Partial<Record<number, number>>>({});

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
        const listKey = `${project.id}?${tableQuery}`;
        const isRefresh = loadedListKey.current === listKey;
        loadedListKey.current = listKey;
        const freshIds = new Set(initialIssues.map((row) => row.id));
        const finishRefresh = () => {
            setRows((prev) => keepListedRows(prev, freshIds));
            setSelectedIds((prev) => new Set([...prev].filter((id) => freshIds.has(id))));
        };
        if (isRefresh) {
            // Someone may be working in the list, so keep its rows and selection until the new data is in.
            const beingEdited = new Set(inlinePending.current);
            setRows((prev) => mergeTableRows(prev, initialIssues, beingEdited));
        } else {
            setRows(initialIssues);
            setSelectedIds(new Set());
            setLoadedCount(initialIssues.length);
        }
        if (!initialHasMore || initialIssues.length >= totalCount) {
            if (isRefresh) finishRefresh();
            setLoadedCount(initialIssues.length);
            setIsLoadingMore(false);
            return;
        }

        const controller = new AbortController();
        let cancelled = false;

        const fetchRemaining = async () => {
            if (!isRefresh) setIsLoadingMore(true);
            let offset = initialIssues.length;
            const limit = 15_000;

            try {
                while (!cancelled && offset < totalCount) {
                    const query = new URLSearchParams(tableQuery);
                    query.set('offset', String(offset));
                    query.set('limit', String(limit));
                    const res = await fetch(`/projects/${project.id}/issues/table-data?${query}`, {
                        headers: buildJsonHeaders(),
                        signal: controller.signal,
                    });
                    if (!res.ok) break;
                    const data = (await res.json()) as TableDataResponse;
                    if (cancelled || !Array.isArray(data.rows) || data.rows.length === 0) break;

                    const newRows = data.rows.filter((row) => !freshIds.has(row.id));
                    for (const row of newRows) freshIds.add(row.id);
                    const beingEdited = new Set(inlinePending.current);
                    setRows((prev) => mergeTableRows(prev, newRows, beingEdited));
                    offset += data.rows.length;
                    if (!isRefresh || !data.has_more) setLoadedCount(offset);
                    if (!data.has_more) {
                        if (isRefresh) finishRefresh();
                        break;
                    }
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
    }, [project.id, initialHasMore, initialIssues, totalCount, tableQuery]);

    const applyViewConfig = useCallback(
        (view: TableViewDto | null) => {
            setActiveViewId(view?.id ?? null);
            const layout = readColumnLayout(view?.columns_config);
            setColumnSizing(layout.sizing);
            setColumnOrder(layout.order);
            setColumnPinning(layout.pinning);
            setSelectedIds(new Set());
            setBulkPriority('');
            setBulkAssignee('');
            setCellRange(null);
            if (!view) {
                setGroupBy('none');
                setFormulaColumns([]);
                setRollupColumns([]);
                setConditionalRules([]);
                setSorting([]);
                setFilters(EMPTY_FILTERS);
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
            setFilters(readFilters(view.filters_config));
            setColumnVisibility(buildVisibilityFromView(view));
        },
        [buildVisibilityFromView],
    );

    const activeView = useMemo(() => views.find((v) => v.id === activeViewId) ?? null, [views, activeViewId]);
    const allowedIssueTypes = useMemo(
        () => issueTypesForProject([project], issueTypes, project.id),
        [project, issueTypes],
    );
    const subtaskIssueType = useMemo(
        () => allowedIssueTypes.find((it) => it.is_subtask || it.hierarchy_level === 0) ?? null,
        [allowedIssueTypes],
    );
    const defaultChildIssueType = useMemo(
        () =>
            defaultIssueType(allowedIssueTypes) ??
            allowedIssueTypes.find((it) => !it.is_subtask && it.hierarchy_level === 1) ??
            null,
        [allowedIssueTypes],
    );
    const activeConditionalCount = useMemo(() => conditionalRules.filter((r) => r.enabled).length, [conditionalRules]);
    const hasAnyActiveFilter = hasAnyFilter(filters);
    const toolbarLayoutKey = `${project.id}:${activeViewId ?? ''}:${views.length}:${hasAnyActiveFilter ? 1 : 0}:${groupBy}:${activeConditionalCount}:${rows.length > 0 ? 1 : 0}`;
    const prevLayoutKeyRef = useRef(toolbarLayoutKey);

    useEffect(() => {
        const el = toolbarRef.current;
        if (!el || typeof ResizeObserver === 'undefined') return;
        const update = () => setToolbarWidth(el.clientWidth);
        update();
        const observer = new ResizeObserver(update);
        observer.observe(el);
        return () => observer.disconnect();
    }, []);

    useIsomorphicLayoutEffect(() => {
        const el = toolbarRef.current;
        if (!el) return;
        if (prevLayoutKeyRef.current !== toolbarLayoutKey) {
            prevLayoutKeyRef.current = toolbarLayoutKey;
            overflowedAtRef.current = {};
            if (toolbarTier !== 0) {
                setToolbarTier(0);
                return;
            }
        }
        if (el.clientWidth <= 0) return;
        if (el.scrollWidth > el.clientWidth + 1 && toolbarTier < 4) {
            overflowedAtRef.current[toolbarTier] = el.scrollWidth;
            setToolbarTier((toolbarTier + 1) as 0 | 1 | 2 | 3 | 4);
            return;
        }
        if (toolbarTier > 0) {
            const needed = overflowedAtRef.current[toolbarTier - 1];
            if (needed !== undefined && el.clientWidth >= needed + 8) {
                setToolbarTier((toolbarTier - 1) as 0 | 1 | 2 | 3 | 4);
            }
        }
    }, [toolbarWidth, toolbarTier, toolbarLayoutKey]);

    const openAddChildIssue = useCallback(
        (issue: TableIssueRowDto, toggleKey: string | null) => {
            const isEpic = issue.issue_type.hierarchy_level >= 2;
            const targetType = isEpic ? defaultChildIssueType : subtaskIssueType;
            if (!targetType) return;
            if (toggleKey) {
                setCollapsedIssues((prev) => {
                    if (!prev.has(toggleKey)) return prev;
                    const next = new Set(prev);
                    next.delete(toggleKey);
                    return next;
                });
            }
            const refOption = { id: issue.id, key: issue.key, summary: issue.summary };
            openIssueCreate({
                projectId: project.id,
                lockProject: true,
                issue_type_id: targetType.id,
                ...(isEpic
                    ? { epic_id: issue.id, epic_option: refOption }
                    : { parent_id: issue.id, parent_option: refOption }),
                redirect_back: true,
            });
        },
        [defaultChildIssueType, project.id, subtaskIssueType],
    );

    const handleCopyIssueKey = useCallback(
        async (key: string) => {
            try {
                await navigator.clipboard.writeText(key);
                toast.success(t('common.copied'));
            } catch {
                toast.error(t('listCells.clipboardFailed'));
            }
        },
        [t],
    );

    const handleCopyIssueLink = useCallback(
        async (key: string) => {
            try {
                await navigator.clipboard.writeText(`${window.location.origin}/browse/${key}`);
                toast.success(t('planning.copied'));
            } catch {
                toast.error(t('listCells.clipboardFailed'));
            }
        },
        [t],
    );

    const handleToggleWatch = useCallback(
        async (issue: TableIssueRowDto) => {
            if (rowActionBusyId !== null) return;
            const watching = Boolean(issue.is_watching);
            setRowActionBusyId(issue.id);
            try {
                const res = await fetch(`/issues/${issue.id}/watchers`, {
                    method: watching ? 'DELETE' : 'POST',
                    headers: buildJsonHeaders(),
                    ...(watching ? {} : { body: JSON.stringify({}) }),
                });
                if (!res.ok) {
                    const err = (await res.json().catch(() => ({}))) as unknown;
                    toast.error(extractApiError(err, t('views.table.cellUpdateFailed')));
                    return;
                }
                setRows((prev) => prev.map((r) => (r.id === issue.id ? { ...r, is_watching: !watching } : r)));
                toast.success(t(watching ? 'issues.unwatch' : 'issues.watch'));
            } catch {
                toast.error(t('views.table.cellUpdateFailed'));
            } finally {
                setRowActionBusyId(null);
            }
        },
        [rowActionBusyId, t],
    );

    const handleToggleVote = useCallback(
        async (issue: TableIssueRowDto) => {
            if (rowActionBusyId !== null) return;
            const voted = Boolean(issue.has_voted);
            setRowActionBusyId(issue.id);
            try {
                const res = await fetch(`/issues/${issue.id}/votes`, {
                    method: voted ? 'DELETE' : 'POST',
                    headers: buildJsonHeaders(),
                });
                if (!res.ok) {
                    const err = (await res.json().catch(() => ({}))) as unknown;
                    toast.error(extractApiError(err, t('views.table.cellUpdateFailed')));
                    return;
                }
                setRows((prev) => prev.map((r) => (r.id === issue.id ? { ...r, has_voted: !voted } : r)));
                toast.success(t(voted ? 'issues.unvote' : 'issues.vote'));
            } catch {
                toast.error(t('views.table.cellUpdateFailed'));
            } finally {
                setRowActionBusyId(null);
            }
        },
        [rowActionBusyId, t],
    );

    const handleToggleFlag = useCallback(
        async (issue: TableIssueRowDto) => {
            if (rowActionBusyId !== null) return;
            const flagged = Boolean(issue.is_flagged);
            setRowActionBusyId(issue.id);
            try {
                const res = await fetch(`/issues/${issue.id}/flag`, {
                    method: flagged ? 'DELETE' : 'POST',
                    headers: buildJsonHeaders(),
                });
                if (!res.ok) {
                    const err = (await res.json().catch(() => ({}))) as unknown;
                    toast.error(extractApiError(err, t('views.table.cellUpdateFailed')));
                    return;
                }
                setRows((prev) => prev.map((r) => (r.id === issue.id ? { ...r, is_flagged: !flagged } : r)));
                toast.success(t(flagged ? 'agile.board.flagRemoved' : 'agile.board.flagAdded', { key: issue.key }));
            } catch {
                toast.error(t('views.table.cellUpdateFailed'));
            } finally {
                setRowActionBusyId(null);
            }
        },
        [rowActionBusyId, t],
    );

    const handleRankIssue = useCallback(
        async (issue: TableIssueRowDto, position: 'top' | 'bottom') => {
            if (rowActionBusyId !== null) return;
            setRowActionBusyId(issue.id);
            try {
                const res = await fetch(`/issues/${issue.id}/rank`, {
                    method: 'PATCH',
                    headers: buildJsonHeaders(),
                    body: JSON.stringify({ position }),
                });
                if (!res.ok) {
                    const err = (await res.json().catch(() => ({}))) as unknown;
                    toast.error(extractApiError(err, t('views.table.cellUpdateFailed')));
                    return;
                }
                const updated = (await res.json().catch(() => ({}))) as { rank?: string };
                if (typeof updated.rank === 'string') {
                    const nextRank = updated.rank;
                    setRows((prev) => prev.map((r) => (r.id === issue.id ? { ...r, rank: nextRank } : r)));
                }
                toast.success(
                    t(position === 'top' ? 'issues.rankedTopToast' : 'issues.rankedBottomToast', { key: issue.key }),
                );
            } catch {
                toast.error(t('views.table.cellUpdateFailed'));
            } finally {
                setRowActionBusyId(null);
            }
        },
        [rowActionBusyId, t],
    );

    const handleArchiveIssue = useCallback(
        async (issue: TableIssueRowDto) => {
            if (rowActionBusyId !== null) return;
            setRowActionBusyId(issue.id);
            try {
                const res = await fetch(`/issues/${issue.id}/archive`, {
                    method: 'POST',
                    headers: buildJsonHeaders(),
                });
                if (!res.ok) {
                    const err = (await res.json().catch(() => ({}))) as unknown;
                    toast.error(extractApiError(err, t('views.table.cellUpdateFailed')));
                    return;
                }
                setRows((prev) => prev.filter((r) => r.id !== issue.id));
                setSelectedIds((prev) => {
                    if (!prev.has(issue.id)) return prev;
                    const next = new Set(prev);
                    next.delete(issue.id);
                    return next;
                });
                toast.success(t('issues.archivedToast', { key: issue.key }));
            } catch {
                toast.error(t('views.table.cellUpdateFailed'));
            } finally {
                setRowActionBusyId(null);
            }
        },
        [rowActionBusyId, t],
    );

    const openCloneDialog = useCallback((issue: TableIssueRowDto) => {
        setCloneTarget(issue);
        setCloneSummary(`CLONE - ${issue.summary}`.slice(0, 500));
        setCloneLinkToSource(true);
        setCloneIncludeSubtasks(false);
        setCloneIncludeLinks(false);
        setCloneError('');
    }, []);

    const handleSubmitClone = async (event: React.FormEvent) => {
        event.preventDefault();
        if (!cloneTarget || cloneSubmitting) return;
        const trimmed = cloneSummary.trim();
        if (!trimmed) {
            setCloneError(t('issues.cloneFailed'));
            return;
        }
        setCloneSubmitting(true);
        setCloneError('');
        try {
            const res = await fetch(`/issues/${cloneTarget.id}/clone`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    summary: trimmed,
                    link_to_source: cloneLinkToSource,
                    include_subtasks: cloneIncludeSubtasks,
                    include_links: cloneIncludeLinks,
                }),
            });
            const body = (await res.json().catch(() => ({}))) as { key?: string };
            if (!res.ok || !body.key) {
                setCloneError(extractApiError(body, t('issues.cloneFailed')));
                return;
            }
            toast.success(t('issues.clonedToast', { key: body.key }));
            setCloneTarget(null);
            router.reload({ only: ['issues', 'totalCount', 'hasMore', 'epics'] });
        } catch {
            setCloneError(t('issues.cloneFailed'));
        } finally {
            setCloneSubmitting(false);
        }
    };

    const openWebLinkDialog = useCallback((issue: TableIssueRowDto) => {
        setWebLinkTarget(issue);
        setWebLinkUrl('');
        setWebLinkTitle('');
        setWebLinkError('');
    }, []);

    const handleSubmitWebLink = async (event: React.FormEvent) => {
        event.preventDefault();
        if (!webLinkTarget || webLinkSubmitting) return;
        const trimmedUrl = webLinkUrl.trim();
        try {
            const parsed = new URL(trimmedUrl);
            if ((parsed.protocol !== 'http:' && parsed.protocol !== 'https:') || !parsed.hostname) {
                setWebLinkError(t('issues.webLinkInvalidUrl'));
                return;
            }
        } catch {
            setWebLinkError(t('issues.webLinkInvalidUrl'));
            return;
        }
        setWebLinkSubmitting(true);
        setWebLinkError('');
        try {
            const res = await fetch(`/issues/${webLinkTarget.id}/web-links`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    url: trimmedUrl,
                    title: webLinkTitle.trim() || undefined,
                }),
            });
            const body = (await res.json().catch(() => ({}))) as unknown;
            if (!res.ok) {
                setWebLinkError(extractApiError(body, t('issues.webLinkFailed')));
                return;
            }
            toast.success(t('issues.webLinkAdded'));
            setWebLinkTarget(null);
        } catch {
            setWebLinkError(t('issues.webLinkFailed'));
        } finally {
            setWebLinkSubmitting(false);
        }
    };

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
        const q = filters.text.trim().toLowerCase();
        const structured = countActiveFilters(filters) > 0;
        if (!q && !structured && !hideDone) return rows;
        const fields = { ...filters, text: '' };
        const parents = filters.subtasks === 'has_subtasks' ? new Set(rows.map((row) => row.parent_id)) : null;
        return rows.filter((r) => {
            if (hideDone && r.status?.category === 'done') return false;
            if (structured && !matchesFilters(parents ? { ...r, subtask_count: parents.has(r.id) ? 1 : 0 } : r, fields))
                return false;
            if (!q) return true;
            if (r.key.toLowerCase().includes(q)) return true;
            if (r.summary.toLowerCase().includes(q)) return true;
            if (r.assignee?.name.toLowerCase().includes(q)) return true;
            if (r.status?.name.toLowerCase().includes(q)) return true;
            if (r.labels?.some((l) => l.name.toLowerCase().includes(q))) return true;
            return false;
        });
    }, [rows, filters, hideDone]);

    useEffect(() => {
        const stopDragging = () => {
            draggingRange.current = false;
        };
        window.addEventListener('mouseup', stopDragging);
        return () => window.removeEventListener('mouseup', stopDragging);
    }, []);

    const runBulkOperation = async (
        selected: TableIssueRowDto[],
        payload: Record<string, unknown>,
        onSucceeded?: (updated: Set<number>) => void,
    ) => {
        if (!selected.length || batchPending.current) return false;
        if (inlinePending.current.size) {
            toast.error(t('listCells.wait'));
            return false;
        }
        batchPending.current = true;
        setBulkBusy(true);
        try {
            const response = await fetch('/issues/bulk', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    ...payload,
                    issue_ids: selected.map((row) => row.id),
                }),
            });
            const body = await response.json();
            if (!response.ok || !Array.isArray(body.succeeded_ids)) {
                toast.error(body.message ?? body.error ?? t('views.table.cellUpdateFailed'));
                return false;
            }
            const updated = new Set<number>(body.succeeded_ids);
            const failed = selected.filter((row) => !updated.has(row.id));
            onSucceeded?.(updated);
            setSelectedIds(new Set(failed.map((row) => row.id)));
            const message = t('search.bulk.resultSummary', {
                ok: updated.size,
                total: selected.length,
                failed: failed.length,
            });
            if (failed.length) toast.error(message);
            else toast.success(message);
            return failed.length === 0;
        } catch {
            toast.error(t('views.table.cellUpdateFailed'));
            return false;
        } finally {
            batchPending.current = false;
            setBulkBusy(false);
        }
    };

    const updateSelected = async (selected: TableIssueRowDto[]) => {
        const priority = priorities.find((p) => String(p.id) === bulkPriority);
        const assignee = users.find((person) => String(person.id) === bulkAssignee) ?? null;
        const changeAssignee = canAssign && (assignee !== null || bulkAssignee === 'none');
        const sprint = sprints.find((s) => String(s.id) === bulkSprint) ?? null;
        const changeSprint = sprint !== null || bulkSprint === 'none';
        const team = teams.find((tm) => String(tm.id) === bulkTeam) ?? null;
        const changeTeam = team !== null || bulkTeam === 'none';
        const targetStatus = statuses.find((st) => String(st.id) === bulkStatus);

        const hasEdit = Boolean(priority || changeAssignee || changeSprint || changeTeam);
        if (!hasEdit && !targetStatus) return;

        if (hasEdit && canEdit) {
            const ok = await runBulkOperation(
                selected,
                {
                    operation: 'edit',
                    edit: {
                        ...(priority ? { priority_id: priority.id } : {}),
                        ...(changeAssignee ? { assignee_id: assignee?.id ?? null } : {}),
                        ...(changeSprint ? { sprint_id: sprint?.id ?? null } : {}),
                        ...(changeTeam ? { team_id: team?.id ?? null } : {}),
                    },
                },
                (updated) => {
                    setRows((prev) =>
                        prev.map((row) =>
                            updated.has(row.id)
                                ? {
                                      ...row,
                                      ...(priority ? { priority_id: priority.id, priority } : {}),
                                      ...(changeAssignee ? { assignee_id: assignee?.id ?? null, assignee } : {}),
                                      ...(changeSprint
                                          ? {
                                                sprint_id: sprint?.id ?? null,
                                                sprint: sprint ?? null,
                                            }
                                          : {}),
                                      ...(changeTeam ? { team_id: team?.id ?? null, team } : {}),
                                  }
                                : row,
                        ),
                    );
                },
            );
            if (ok) {
                setBulkPriority('');
                setBulkAssignee('');
                setBulkSprint('');
                setBulkTeam('');
            }
        }

        if (targetStatus && canTransition) {
            const ok = await runBulkOperation(
                selected,
                {
                    operation: 'transition',
                    transition: { to_status_id: targetStatus.id },
                },
                (updated) => {
                    setRows((prev) =>
                        prev.map((row) =>
                            updated.has(row.id) ? { ...row, status_id: targetStatus.id, status: targetStatus } : row,
                        ),
                    );
                },
            );
            if (ok) setBulkStatus('');
        }
    };

    const confirmBulkDelete = async () => {
        if (!bulkDeleteConfirm || !bulkDeleteConfirm.length) return;
        const targetRows = rows.filter((r) => bulkDeleteConfirm.includes(r.id));
        const ok = await runBulkOperation(targetRows, { operation: 'delete' }, (deletedIds) => {
            setRows((prev) => prev.filter((row) => !deletedIds.has(row.id)));
        });
        if (ok) setBulkDeleteConfirm(null);
    };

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
            if (batchPending.current || inlinePending.current.has(issue.id)) {
                toast.error(t('listCells.wait'));
                return;
            }
            inlinePending.current.add(issue.id);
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
            } finally {
                inlinePending.current.delete(issue.id);
            }
        },
        [t],
    );

    const handleCommitCustomField = useCallback(
        async (issue: TableIssueRowDto, fieldKey: string, nextValue: unknown) => {
            if (batchPending.current || inlinePending.current.has(issue.id)) {
                toast.error(t('listCells.wait'));
                return;
            }
            inlinePending.current.add(issue.id);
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
            } finally {
                inlinePending.current.delete(issue.id);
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
            if (batchPending.current || inlinePending.current.has(issue.id)) {
                if (isModalSubmit) setTransitionError(t('listCells.wait'));
                else toast.error(t('listCells.wait'));
                return;
            }
            inlinePending.current.add(issue.id);
            const snapshot = issue;
            const rollbackStatus = () =>
                setRows((prev) =>
                    prev.map((row) =>
                        row.id === issue.id ? { ...row, status_id: snapshot.status_id, status: snapshot.status } : row,
                    ),
                );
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
                                      assignee:
                                          updated.assignee_id !== undefined && updated.assignee_id !== r.assignee_id
                                              ? (users.find(({ id }) => id === updated.assignee_id) ?? null)
                                              : r.assignee,
                                      priority_id: updated.priority_id ?? r.priority_id,
                                      priority: priorities.find(({ id }) => id === updated.priority_id) ?? r.priority,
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
                    rollbackStatus();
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
                    rollbackStatus();
                    toast.error(t('views.table.cellUpdateFailed'));
                } else {
                    setTransitionError(t('views.table.cellUpdateFailed'));
                }
            } finally {
                inlinePending.current.delete(issue.id);
                if (isModalSubmit) {
                    setTransitionSubmitting(false);
                }
            }
        },
        [priorities, t, users],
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
                id: 'summary',
                accessorKey: 'summary',
                header: t('views.table.columnsWork'),
                size: 400,
                minSize: 180,
                cell: ({ row }) => (
                    <div className="flex min-w-0 items-center gap-1.5">
                        <IssueTypeIcon
                            slug={row.original.issue_type.slug}
                            icon={row.original.issue_type.icon}
                            color={row.original.issue_type.color}
                            size={14}
                            className="shrink-0"
                        />
                        <Link
                            href={`/browse/${row.original.key}`}
                            data-issue-preview={row.original.id}
                            className="shrink-0 font-mono text-xs font-semibold whitespace-nowrap text-[var(--accent-fg)] hover:underline"
                        >
                            {row.original.key}
                        </Link>
                        {row.original.is_flagged && (
                            <span
                                title={t('issues.flaggedBadge')}
                                aria-label={t('issues.flaggedBadge')}
                                className="inline-flex shrink-0 items-center text-amber-500"
                            >
                                <Flag className="size-3 fill-current" aria-hidden="true" />
                            </span>
                        )}
                        <div className="min-w-0 flex-1">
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
                        </div>
                    </div>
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
                            <Select
                                value={String(row.original.issue_type_id)}
                                onValueChange={(value) => {
                                    const type = issueTypes.find((item) => item.id === Number(value));
                                    if (!type || type.id === row.original.issue_type_id) return;
                                    void handleCommitStandard(row.original, { issue_type_id: type.id }, (issue) => ({
                                        ...issue,
                                        issue_type_id: type.id,
                                        issue_type: type,
                                    }));
                                }}
                            >
                                <SelectTrigger
                                    aria-label={`${row.original.key} ${t('views.table.columnsType')}`}
                                    className="h-6 min-w-0 border-0 bg-transparent px-1 py-0 text-xs shadow-none hover:bg-[var(--bg-subtle)] focus:ring-1"
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {issueTypes
                                        .filter(
                                            (type) =>
                                                type.hierarchy_level === row.original.issue_type.hierarchy_level &&
                                                type.is_subtask === row.original.issue_type.is_subtask,
                                        )
                                        .map((type) => (
                                            <SelectItem key={type.id} value={String(type.id)} className="text-xs">
                                                {type.name}
                                            </SelectItem>
                                        ))}
                                </SelectContent>
                            </Select>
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
            columnSizing,
            columnOrder,
            columnPinning,
        },
        defaultColumn: { minSize: 80, maxSize: 800 },
        columnResizeMode: 'onChange',
        onColumnSizingChange: setColumnSizing,
        onColumnOrderChange: setColumnOrder,
        onColumnPinningChange: setColumnPinning,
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

    const groupedItems = useMemo<FlatTableItem[]>(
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

    const flatItems = useMemo(
        () =>
            showHierarchy
                ? buildTableHierarchy(groupedItems, collapsedIssues)
                : groupedItems.map((item) => (item.kind === 'row' ? { ...item, depth: 0, toggleKey: null } : item)),
        [groupedItems, collapsedIssues, showHierarchy],
    );
    const checkboxColumnWidth = 40;
    const actionsColumnWidth = 40;
    const hasHierarchy = useMemo(
        () => flatItems.some((item) => item.kind === 'row' && (item.depth > 0 || item.toggleKey !== null)),
        [flatItems],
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
    const totalColSpan = visibleLeafColumns.length + 2;
    const treeColumnId =
        visibleLeafColumns.find((col) => col.id === 'summary')?.id ?? visibleLeafColumns[0]?.id ?? null;
    const totalTableWidth = visibleLeafColumns.reduce(
        (sum, col) => sum + col.getSize(),
        checkboxColumnWidth + actionsColumnWidth,
    );
    const allColumns = table.getAllLeafColumns();
    const layoutColumns = [
        ...table.getStartLeafColumns(),
        ...table.getCenterLeafColumns(),
        ...table.getEndLeafColumns(),
    ];
    const clipboardColumns = layoutColumns
        .map(({ id }) => id)
        .filter(isListColumn)
        .filter((id) => columnVisibility[id] !== false);
    const clipboardRows = useMemo(() => flatItems.filter((item) => item.kind === 'row'), [flatItems]);
    const visibleIssues = useMemo(() => visibleListIssues(clipboardRows), [clipboardRows]);
    const previewItems = useMemo(
        () => visibleIssues.map((issue) => ({ id: issue.id, fullUrl: `/browse/${issue.key}` })),
        [visibleIssues],
    );
    useRegisterIssuePreviewList(previewItems);
    const selected = visibleIssues.filter(({ id }) => selectedIds.has(id));
    const allSelected = selected.length > 0 && selected.length === visibleIssues.length;
    const selection = cellRange ? listCellRange(clipboardRows, clipboardColumns, cellRange) : null;
    const selectedOccurrences = new Set(selection?.rows);
    const cellLabels: Record<ListColumn, string> = {
        summary: t('views.table.columnsSummary'),
        priority_id: t('views.table.columnsPriority'),
        assignee_id: t('views.table.columnsAssignee'),
        sprint_id: t('views.table.columnsSprint'),
        team_id: t('issues.team'),
        story_points: t('views.table.columnsPoints'),
        start_date: t('views.table.columnsStartDate'),
        due_date: t('views.table.columnsDueDate'),
    };

    function startCellEdit(range: CellRange, paste?: string, editSelection = true) {
        if (!canEdit || batchPending.current) return;
        const area = listCellRange(clipboardRows, clipboardColumns, range);
        if (!area) return;
        const editRows = area.rows.map(({ issue }) => issue);
        if (editSelection && editRows.length > 100) {
            toast.error(t('listCells.invalidRange'));
            return;
        }
        if (editSelection && new Set(editRows.map(({ id }) => id)).size !== editRows.length) {
            toast.error(t('listCells.duplicateRange'));
            return;
        }
        setCellError('');
        setCellEditor(
            editSelection
                ? {
                      mode: 'grid',
                      rows: editRows,
                      columns: area.columns,
                      values: editRows.map((row) => area.columns.map((column) => listCellValue(row, column))),
                  }
                : {
                      mode: 'paste',
                      rows: clipboardRows.slice(area.firstRow, area.firstRow + 100).map(({ issue }) => issue),
                      columns: clipboardColumns.slice(area.firstColumn),
                      text: paste ?? '',
                  },
        );
    }

    async function saveCellEdits() {
        if (!cellEditor || !canEdit || batchPending.current) return;
        if (inlinePending.current.size) {
            setCellError(t('listCells.wait'));
            return;
        }
        const data = cellEditor.mode === 'paste' ? readListCells(cellEditor.text) : cellEditor.values;
        if (!data || data.length > 100 || data.length > cellEditor.rows.length) {
            setCellError(t('listCells.invalidRange'));
            return;
        }
        const current = new Map(rows.map((row) => [row.id, row]));
        const changes = buildListPatches({
            data,
            columns: cellEditor.columns,
            rows: cellEditor.rows.map((row) => current.get(row.id) ?? row),
            originalRows: cellEditor.rows,
            keepUnchanged: cellEditor.mode === 'grid',
            appliedValues: cellEditor.appliedValues,
            priorities,
            users,
            sprints,
            teams,
            canAssign,
        });
        if (!Array.isArray(changes)) {
            setCellError(
                changes.duplicate
                    ? t('listCells.duplicateRange')
                    : changes.column && changes.row !== undefined
                      ? t('listCells.invalidCell', {
                            row: cellEditor.rows[changes.row].key,
                            field: cellLabels[changes.column],
                        })
                      : t('listCells.invalidRange'),
            );
            return;
        }
        batchPending.current = true;
        setBulkBusy(true);
        setCellError('');
        const results = new Map<number, ListRowPatch['display']>();
        let firstFailure = '';
        try {
            for (const { row, patch, display } of changes) {
                try {
                    const response = await fetch(`/issues/${row.id}`, {
                        method: 'PATCH',
                        headers: buildJsonHeaders(),
                        body: JSON.stringify(patch),
                    });
                    const body: Partial<TableIssueRowDto> = await response.json();
                    if (!response.ok) throw new Error(extractApiError(body, t('views.table.cellUpdateFailed')));
                    results.set(row.id, {
                        ...display,
                        start_date:
                            body.start_date === undefined
                                ? display.start_date === undefined
                                    ? row.start_date
                                    : display.start_date
                                : body.start_date,
                        due_date:
                            body.due_date === undefined
                                ? display.due_date === undefined
                                    ? row.due_date
                                    : display.due_date
                                : body.due_date,
                        updated_at: body.updated_at ?? row.updated_at,
                    });
                } catch (error) {
                    firstFailure ||= `${row.key}: ${error instanceof Error ? error.message : t('views.table.cellUpdateFailed')}`;
                }
            }
            setRows((prev) => prev.map((row) => (results.has(row.id) ? { ...row, ...results.get(row.id) } : row)));
            const message = t('search.bulk.resultSummary', {
                ok: results.size,
                total: changes.length,
                failed: changes.length - results.size,
            });
            if (firstFailure) {
                const appliedValues = new Map(cellEditor.appliedValues);
                const updatedBaselines = cellEditor.rows.map((row, index) => {
                    const result = results.get(row.id);
                    if (!result) return row;
                    appliedValues.set(row.id, data[index]);
                    return { ...row, ...result };
                });
                setCellEditor({ ...cellEditor, rows: updatedBaselines, appliedValues });
                setCellError(`${message} ${firstFailure}`);
            } else {
                if (changes.length) toast.success(message);
                setCellEditor(null);
            }
        } finally {
            batchPending.current = false;
            setBulkBusy(false);
        }
    }
    const stickyStyle = (column: (typeof allColumns)[number]) => {
        const pinned = column.getIsPinned();
        if (!pinned) return {};
        return {
            position: 'sticky' as const,
            zIndex: 1,
            left: pinned === 'start' ? column.getStart('start') : undefined,
            right: pinned === 'end' ? column.getAfter('end') : undefined,
            backgroundColor: 'var(--bg-surface)',
        };
    };
    const moveColumn = (id: string, neighbor: string, pinned: false | 'start' | 'end') => {
        if (pinned) {
            setColumnPinning((prev) => ({ ...prev, [pinned]: swapColumns(prev[pinned], id, neighbor) }));
        } else {
            setColumnOrder(
                swapColumns(
                    allColumns.map((column) => column.id),
                    id,
                    neighbor,
                ),
            );
        }
    };

    const toggleCollapsed = (key: string) => (prev: Set<string>) => {
        const next = new Set(prev);
        if (next.has(key)) next.delete(key);
        else next.add(key);
        return next;
    };

    const serializeColumnsConfig = (): TableColumnConfig[] =>
        layoutColumns.map((col, idx) => ({
            key: col.id,
            visible: col.getIsVisible(),
            pinned: col.getIsPinned() === 'start' ? 'left' : col.getIsPinned() === 'end' ? 'right' : null,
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
                    filters_config: { ...criteria, q: searchQuery },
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
                    filters_config: { ...criteria, q: searchQuery },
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
        if (pinnedLists.includes(activeView.id))
            void savePreferences({ pinnedLists: pinnedLists.filter((id) => id !== activeView.id) });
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

    const handleTogglePinActiveView = async () => {
        if (!activeView) return;
        const pinned = pinnedLists.includes(activeView.id);
        if (!pinned && pinnedLists.length >= 12) {
            toast.error(t('projectUi.pinLimit'));
            return;
        }
        setPinningList(true);
        await savePreferences({
            pinnedLists: pinned ? pinnedLists.filter((id) => id !== activeView.id) : [...pinnedLists, activeView.id],
        });
        setPinningList(false);
    };

    const renderColumnsPopover = (withLabel: boolean) => {
        const triggerButton = (
            <Button
                type="button"
                variant="outline"
                size={withLabel ? 'sm' : 'icon'}
                className={withLabel ? 'h-8 w-full justify-start gap-2 text-xs' : 'size-8 shrink-0'}
                aria-label={t('views.table.columns')}
            >
                <Columns className="h-3.5 w-3.5 shrink-0" />
                {withLabel && <span>{t('views.table.columns')}</span>}
            </Button>
        );
        return (
            <Popover>
                {withLabel ? (
                    <PopoverTrigger asChild>{triggerButton}</PopoverTrigger>
                ) : (
                    <Tooltip delayDuration={200}>
                        <TooltipTrigger asChild>
                            <PopoverTrigger asChild>{triggerButton}</PopoverTrigger>
                        </TooltipTrigger>
                        <TooltipContent>{t('views.table.columns')}</TooltipContent>
                    </Tooltip>
                )}
                <PopoverContent align="end" className="w-80 space-y-2 p-3">
                    <div className="text-xs font-semibold">{t('views.table.columns')}</div>
                    <div className="max-h-64 space-y-1.5 overflow-y-auto">
                        {layoutColumns.map((col, index) => {
                            const name = typeof col.columnDef.header === 'string' ? col.columnDef.header : col.id;
                            const pinned = col.getIsPinned();
                            const PinIcon = pinned ? PinOff : Pin;
                            return (
                                <div key={col.id} className="flex items-center gap-1 text-xs">
                                    <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-2">
                                        <Checkbox
                                            aria-label={name}
                                            checked={col.getIsVisible()}
                                            onCheckedChange={(checked) => col.toggleVisibility(Boolean(checked))}
                                            disabled={col.id === 'summary'}
                                        />
                                        <span className="truncate">{name}</span>
                                    </label>
                                    {([-1, 1] as const).map((direction) => {
                                        const neighbor = layoutColumns[index + direction];
                                        const Icon = direction === -1 ? ArrowLeft : ArrowRight;
                                        const label =
                                            direction === -1
                                                ? t('projects.tabActions.moveLeft')
                                                : t('projects.tabActions.moveRight');
                                        return (
                                            <Button
                                                key={direction}
                                                type="button"
                                                variant="ghost"
                                                size="icon"
                                                className="size-6"
                                                aria-label={`${label}: ${name}`}
                                                title={label}
                                                disabled={neighbor?.getIsPinned() !== pinned}
                                                onClick={() => moveColumn(col.id, neighbor.id, pinned)}
                                            >
                                                <Icon className="size-3.5" />
                                            </Button>
                                        );
                                    })}
                                    <Button
                                        type="button"
                                        variant={pinned ? 'secondary' : 'ghost'}
                                        size="icon"
                                        className="size-6"
                                        aria-label={`${pinned ? t('projectUi.unpin') : t('projectUi.pin')}: ${name}`}
                                        aria-pressed={Boolean(pinned)}
                                        onClick={() => col.pin(pinned ? false : 'start')}
                                    >
                                        <PinIcon className="size-3.5" />
                                    </Button>
                                </div>
                            );
                        })}
                    </div>
                </PopoverContent>
            </Popover>
        );
    };

    const renderSavedViewsSelect = (fullWidth: boolean) => (
        <Select
            value={activeViewId ? String(activeViewId) : '__default__'}
            disabled={bulkBusy}
            onValueChange={(val) => {
                if (val === '__default__') {
                    applyViewConfig(null);
                } else {
                    const found = views.find((v) => v.id === Number(val)) ?? null;
                    applyViewConfig(found);
                }
            }}
        >
            <SelectTrigger
                className={
                    fullWidth
                        ? 'h-8 w-full whitespace-nowrap text-xs'
                        : 'h-8 w-auto min-w-[148px] max-w-[220px] shrink-0 whitespace-nowrap text-xs'
                }
                data-testid="saved-views-select"
            >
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
    );

    const hasHiddenActiveIndicator =
        (toolbarTier >= 1 && activeConditionalCount > 0) ||
        (toolbarTier >= 2 && activeView !== null) ||
        (toolbarTier >= 4 && groupBy !== 'none') ||
        hideDone ||
        !showHierarchy;

    const sharedExportJql = sharedFilterJql(project.id, filters, false);
    const hasLocalOnlyExportFilters = sharedExportJql === null;
    const listExportJql = (() => {
        const base = sharedExportJql ?? `project = ${project.id} ORDER BY updated DESC`;
        if (!hideDone) return base;
        return base.replace(/ ORDER BY /i, ' AND statusCategory != "Done" ORDER BY ');
    })();
    const buildExportHref = (format: 'excel_csv' | 'csv' | 'json', visibleOnly = false) => {
        const params = new URLSearchParams();
        params.set('jql', listExportJql);
        params.set('format', format);
        if (visibleOnly) {
            const visibleCols = table
                .getVisibleLeafColumns()
                .map((col) => col.id)
                .filter((id) => !id.startsWith('formula_') && !id.startsWith('rollup_'));
            params.set('columns', ['key', ...visibleCols].join(','));
        }
        return `/issues/export?${params.toString()}`;
    };

    return (
        <div className="flex min-h-0 flex-1 flex-col gap-3" data-testid="dynamic-table-lens">
            {/* Toolbar (single row; overflows into right-side More button on narrow viewports) */}
            <div
                ref={toolbarRef}
                data-testid="dynamic-table-toolbar"
                className="-my-1 flex shrink-0 flex-nowrap items-center justify-between gap-2 overflow-hidden py-1 print:hidden"
            >
                <fieldset
                    disabled={bulkBusy}
                    className={
                        toolbarTier >= 4 ? 'flex min-w-0 flex-1 items-center' : 'flex min-w-0 shrink-0 items-center'
                    }
                >
                    <BoardToolbar
                        scope="table"
                        singleLine
                        compactSearch={toolbarTier >= 4}
                        hideAssignees={toolbarTier >= 4}
                        hideSecondary={toolbarTier >= 3}
                        hideGrouping={toolbarTier >= 4}
                        projectId={project.id}
                        currentUserId={currentUserId}
                        issues={rows}
                        metadata={{ issueTypes, statuses, priorities, users, teams, labels, epics }}
                        filters={filters}
                        onFiltersChange={changeFilters}
                        onClearAll={() => changeFilters(EMPTY_FILTERS)}
                        grouping={
                            <TableGrouping
                                key={project.id}
                                projectId={project.id}
                                options={groupByOptions}
                                value={groupBy}
                                onChange={setGroupBy}
                            />
                        }
                    />
                </fieldset>

                <div className="flex shrink-0 flex-nowrap items-center gap-1.5">
                    {toolbarTier < 2 && renderColumnsPopover(false)}

                    {toolbarTier === 0 && (
                        <>
                            <TableAction
                                label={t('views.table.addFormulaColumn')}
                                onClick={() => {
                                    setEditingFormula(null);
                                    setFormulaModalOpen(true);
                                }}
                                data-testid="add-formula-btn"
                            >
                                <Calculator className="h-3.5 w-3.5" />
                            </TableAction>

                            <TableAction
                                label={t('views.table.addRollupColumn')}
                                onClick={() => {
                                    setEditingRollup(null);
                                    setRollupModalOpen(true);
                                }}
                                data-testid="add-rollup-btn"
                            >
                                <Sigma className="h-3.5 w-3.5" />
                            </TableAction>

                            <TableAction
                                label={t('views.table.conditionalFormatting')}
                                onClick={() => setFormattingModalOpen(true)}
                                data-testid="conditional-formatting-btn"
                            >
                                <Paintbrush className="h-3.5 w-3.5" />
                                {activeConditionalCount > 0 && (
                                    <Badge variant="default" className="absolute -top-1 -right-1 h-4 px-1 text-[10px]">
                                        {activeConditionalCount}
                                    </Badge>
                                )}
                            </TableAction>
                        </>
                    )}

                    {toolbarTier < 2 && renderSavedViewsSelect(false)}

                    {toolbarTier === 0 && (
                        <>
                            {activeView && (
                                <TableAction
                                    label={t(
                                        pinnedLists.includes(activeView.id) ? 'projectUi.remove' : 'projectUi.add',
                                    )}
                                    disabled={pinningList || bulkBusy}
                                    aria-pressed={pinnedLists.includes(activeView.id)}
                                    onClick={() => void handleTogglePinActiveView()}
                                >
                                    {pinnedLists.includes(activeView.id) ? (
                                        <PinOff className="size-4" />
                                    ) : (
                                        <Pin className="size-4" />
                                    )}
                                </TableAction>
                            )}
                            <TableAction
                                label={t('projectUi.reset')}
                                disabled={bulkBusy}
                                onClick={() => applyViewConfig(activeView)}
                            >
                                <RotateCcw className="size-4" />
                            </TableAction>
                            {activeView && activeView.can_edit !== false && (
                                <TableAction
                                    label={t('views.table.saveView')}
                                    disabled={savingView}
                                    onClick={handleSaveExistingView}
                                    data-testid="save-view-btn"
                                >
                                    <Save className="h-3.5 w-3.5" />
                                </TableAction>
                            )}

                            <TableAction
                                label={t('views.table.saveAsNewView')}
                                onClick={() => {
                                    setNewViewName('');
                                    setSaveViewOpen(true);
                                }}
                                data-testid="save-new-view-btn"
                            >
                                <FolderPlus className="h-3.5 w-3.5" />
                            </TableAction>

                            {activeView && activeView.can_edit !== false && (
                                <TableAction
                                    label={t('views.table.deleteView')}
                                    onClick={() => setDeleteViewOpen(true)}
                                    data-testid="delete-view-btn"
                                >
                                    <Trash2 className="size-3.5 text-[var(--danger-fg)]" />
                                </TableAction>
                            )}
                        </>
                    )}

                    <Popover
                        open={toolbarMoreOpen}
                        onOpenChange={(open) => {
                            setToolbarMoreOpen(open);
                            if (!open) setToolbarExportOpen(false);
                        }}
                    >
                        <Tooltip delayDuration={200}>
                            <TooltipTrigger asChild>
                                <PopoverTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="icon"
                                        className="relative size-8 shrink-0"
                                        aria-label={t('agile.board.moreActions')}
                                        data-testid="table-toolbar-more-btn"
                                    >
                                        <Ellipsis className="size-4" />
                                        {hasHiddenActiveIndicator && (
                                            <span
                                                aria-hidden="true"
                                                className="absolute top-1 right-1 size-1.5 rounded-full bg-[var(--accent-primary)]"
                                            />
                                        )}
                                    </Button>
                                </PopoverTrigger>
                            </TooltipTrigger>
                            <TooltipContent>{t('agile.board.moreActions')}</TooltipContent>
                        </Tooltip>
                        <PopoverContent
                            align="end"
                            className="max-h-[calc(100vh-8rem)] w-64 space-y-2 overflow-y-auto p-2"
                        >
                            {toolbarTier >= 3 && (
                                <div className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border-subtle)] pb-2">
                                    <SavedFiltersPicker
                                        currentJql={sharedFilterJql(project.id, filters, false) || undefined}
                                    />
                                    <IssueModePicker projectId={project.id} showLabel />
                                    {toolbarTier >= 4 && (
                                        <TableGrouping
                                            key={`overflow-${project.id}`}
                                            projectId={project.id}
                                            options={groupByOptions}
                                            value={groupBy}
                                            onChange={setGroupBy}
                                        />
                                    )}
                                </div>
                            )}

                            {toolbarTier >= 2 && (
                                <div className="space-y-1.5 border-b border-[var(--border-subtle)] pb-2">
                                    {renderColumnsPopover(true)}
                                    {renderSavedViewsSelect(true)}
                                </div>
                            )}

                            {toolbarTier >= 1 && (
                                <>
                                    <div className="space-y-0.5">
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            className="h-8 w-full justify-start gap-2 text-xs"
                                            data-testid="add-formula-btn"
                                            onClick={() => {
                                                setToolbarMoreOpen(false);
                                                setEditingFormula(null);
                                                setFormulaModalOpen(true);
                                            }}
                                        >
                                            <Calculator className="size-3.5 shrink-0" />
                                            <span className="truncate">{t('views.table.addFormulaColumn')}</span>
                                        </Button>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            className="h-8 w-full justify-start gap-2 text-xs"
                                            data-testid="add-rollup-btn"
                                            onClick={() => {
                                                setToolbarMoreOpen(false);
                                                setEditingRollup(null);
                                                setRollupModalOpen(true);
                                            }}
                                        >
                                            <Sigma className="size-3.5 shrink-0" />
                                            <span className="truncate">{t('views.table.addRollupColumn')}</span>
                                        </Button>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            className="h-8 w-full justify-start gap-2 text-xs"
                                            data-testid="conditional-formatting-btn"
                                            onClick={() => {
                                                setToolbarMoreOpen(false);
                                                setFormattingModalOpen(true);
                                            }}
                                        >
                                            <Paintbrush className="size-3.5 shrink-0" />
                                            <span className="truncate">{t('views.table.conditionalFormatting')}</span>
                                            {activeConditionalCount > 0 && (
                                                <Badge variant="default" className="ml-auto h-4 px-1 text-[10px]">
                                                    {activeConditionalCount}
                                                </Badge>
                                            )}
                                        </Button>
                                    </div>

                                    <div className="space-y-0.5 border-t border-[var(--border-subtle)] pt-1.5">
                                        {activeView && (
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                disabled={pinningList || bulkBusy}
                                                aria-pressed={pinnedLists.includes(activeView.id)}
                                                className="h-8 w-full justify-start gap-2 text-xs"
                                                onClick={() => void handleTogglePinActiveView()}
                                            >
                                                {pinnedLists.includes(activeView.id) ? (
                                                    <PinOff className="size-3.5 shrink-0" />
                                                ) : (
                                                    <Pin className="size-3.5 shrink-0" />
                                                )}
                                                <span className="truncate">
                                                    {t(
                                                        pinnedLists.includes(activeView.id)
                                                            ? 'projectUi.remove'
                                                            : 'projectUi.add',
                                                    )}
                                                </span>
                                            </Button>
                                        )}
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            disabled={bulkBusy}
                                            className="h-8 w-full justify-start gap-2 text-xs"
                                            onClick={() => {
                                                setToolbarMoreOpen(false);
                                                applyViewConfig(activeView);
                                            }}
                                        >
                                            <RotateCcw className="size-3.5 shrink-0" />
                                            <span className="truncate">{t('projectUi.reset')}</span>
                                        </Button>
                                        {activeView && activeView.can_edit !== false && (
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                disabled={savingView}
                                                data-testid="save-view-btn"
                                                className="h-8 w-full justify-start gap-2 text-xs"
                                                onClick={() => {
                                                    setToolbarMoreOpen(false);
                                                    void handleSaveExistingView();
                                                }}
                                            >
                                                <Save className="size-3.5 shrink-0" />
                                                <span className="truncate">{t('views.table.saveView')}</span>
                                            </Button>
                                        )}
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            data-testid="save-new-view-btn"
                                            className="h-8 w-full justify-start gap-2 text-xs"
                                            onClick={() => {
                                                setToolbarMoreOpen(false);
                                                setNewViewName('');
                                                setSaveViewOpen(true);
                                            }}
                                        >
                                            <FolderPlus className="size-3.5 shrink-0" />
                                            <span className="truncate">{t('views.table.saveAsNewView')}</span>
                                        </Button>
                                        {activeView && activeView.can_edit !== false && (
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                data-testid="delete-view-btn"
                                                className="h-8 w-full justify-start gap-2 text-xs text-[var(--danger-fg)] hover:text-[var(--danger-fg)]"
                                                onClick={() => {
                                                    setToolbarMoreOpen(false);
                                                    setDeleteViewOpen(true);
                                                }}
                                            >
                                                <Trash2 className="size-3.5 shrink-0" />
                                                <span className="truncate">{t('views.table.deleteView')}</span>
                                            </Button>
                                        )}
                                    </div>
                                </>
                            )}

                            <div
                                className={
                                    toolbarTier >= 1
                                        ? 'space-y-0.5 border-t border-[var(--border-subtle)] pt-1.5'
                                        : 'space-y-0.5'
                                }
                            >
                                <label className="flex h-8 cursor-pointer items-center gap-2 rounded-md px-2 text-xs hover:bg-[var(--bg-hover)]">
                                    <Checkbox
                                        checked={hideDone}
                                        onCheckedChange={(checked) => setHideDone(checked === true)}
                                        data-testid="table-more-hide-done"
                                    />
                                    <span className="truncate">{t('views.table.hideDoneItems')}</span>
                                </label>
                                <label className="flex h-8 cursor-pointer items-center gap-2 rounded-md px-2 text-xs hover:bg-[var(--bg-hover)]">
                                    <Checkbox
                                        checked={showHierarchy}
                                        onCheckedChange={(checked) => setShowHierarchy(checked === true)}
                                        data-testid="table-more-show-hierarchy"
                                    />
                                    <span className="truncate">{t('views.table.showHierarchy')}</span>
                                </label>
                            </div>

                            <div className="space-y-0.5 border-t border-[var(--border-subtle)] pt-1.5">
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    aria-expanded={toolbarExportOpen}
                                    data-testid="table-more-export-toggle"
                                    className="h-8 w-full justify-start gap-2 text-xs"
                                    onClick={() => setToolbarExportOpen((prev) => !prev)}
                                >
                                    <Download className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                    <span className="truncate">{t('issues.exportTo')}</span>
                                    {toolbarExportOpen ? (
                                        <ChevronDown className="ml-auto size-3.5 shrink-0 text-[var(--text-muted)]" />
                                    ) : (
                                        <ChevronRight className="ml-auto size-3.5 shrink-0 text-[var(--text-muted)]" />
                                    )}
                                </Button>
                                {toolbarExportOpen && (
                                    <div className="space-y-0.5 pl-4">
                                        <Button
                                            asChild
                                            variant="ghost"
                                            size="sm"
                                            className="h-7 w-full justify-start gap-2 text-xs font-normal"
                                        >
                                            <a
                                                href={buildExportHref('excel_csv', true)}
                                                data-testid="table-export-excel-visible"
                                                onClick={() => setToolbarMoreOpen(false)}
                                            >
                                                <FileSpreadsheet className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                                <span className="truncate">{t('views.table.exportExcelVisible')}</span>
                                            </a>
                                        </Button>
                                        <Button
                                            asChild
                                            variant="ghost"
                                            size="sm"
                                            className="h-7 w-full justify-start gap-2 text-xs font-normal"
                                        >
                                            <a
                                                href={buildExportHref('excel_csv')}
                                                data-testid="table-export-excel-all"
                                                onClick={() => setToolbarMoreOpen(false)}
                                            >
                                                <FileSpreadsheet className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                                <span className="truncate">{t('views.table.exportExcelAll')}</span>
                                            </a>
                                        </Button>
                                        <Button
                                            asChild
                                            variant="ghost"
                                            size="sm"
                                            className="h-7 w-full justify-start gap-2 text-xs font-normal"
                                        >
                                            <a
                                                href={buildExportHref('csv')}
                                                data-testid="table-export-csv-all"
                                                onClick={() => setToolbarMoreOpen(false)}
                                            >
                                                <Download className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                                <span className="truncate">{t('views.table.exportCsvAll')}</span>
                                            </a>
                                        </Button>
                                        <Button
                                            asChild
                                            variant="ghost"
                                            size="sm"
                                            className="h-7 w-full justify-start gap-2 text-xs font-normal"
                                        >
                                            <a
                                                href={buildExportHref('json')}
                                                data-testid="table-export-json"
                                                onClick={() => setToolbarMoreOpen(false)}
                                            >
                                                <Download className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                                <span className="truncate">{t('views.table.exportJson')}</span>
                                            </a>
                                        </Button>
                                        {hasLocalOnlyExportFilters && (
                                            <p className="px-2 py-1 text-[11px] leading-snug text-[var(--text-muted)]">
                                                {t('views.table.exportLocalFilterHint')}
                                            </p>
                                        )}
                                    </div>
                                )}
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    data-testid="table-more-print"
                                    className="h-8 w-full justify-start gap-2 text-xs"
                                    onClick={() => {
                                        setToolbarMoreOpen(false);
                                        setToolbarExportOpen(false);
                                        window.setTimeout(() => window.print(), 0);
                                    }}
                                >
                                    <Printer className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                    <span className="truncate">{t('views.table.printList')}</span>
                                </Button>
                            </div>

                            <div className="space-y-0.5 border-t border-[var(--border-subtle)] pt-1.5">
                                <Button
                                    asChild
                                    variant="ghost"
                                    size="sm"
                                    className="h-8 w-full justify-start gap-2 text-xs"
                                >
                                    <Link
                                        href={`/issues?${new URLSearchParams({ jql: listExportJql }).toString()}`}
                                        onClick={() => setToolbarMoreOpen(false)}
                                    >
                                        <ExternalLink className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                        <span className="truncate">{t('views.table.goToAllWork')}</span>
                                    </Link>
                                </Button>
                                <Button
                                    asChild
                                    variant="ghost"
                                    size="sm"
                                    className="h-8 w-full justify-start gap-2 text-xs"
                                >
                                    <Link
                                        href={`/projects/${project.id}/reports`}
                                        onClick={() => setToolbarMoreOpen(false)}
                                    >
                                        <BarChart3 className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                        <span className="truncate">{t('views.table.viewReports')}</span>
                                    </Link>
                                </Button>
                                <Button
                                    asChild
                                    variant="ghost"
                                    size="sm"
                                    className="h-8 w-full justify-start gap-2 text-xs"
                                >
                                    <Link
                                        href={`/projects/${project.id}/archived`}
                                        onClick={() => setToolbarMoreOpen(false)}
                                    >
                                        <Archive className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                        <span className="truncate">{t('projects.archivedPage.title')}</span>
                                    </Link>
                                </Button>
                                {canAccessAdmin && (
                                    <Button
                                        asChild
                                        variant="ghost"
                                        size="sm"
                                        className="h-8 w-full justify-start gap-2 text-xs"
                                    >
                                        <Link
                                            href="/admin/integrations?tab=sync"
                                            onClick={() => setToolbarMoreOpen(false)}
                                        >
                                            <FileUp className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                            <span className="truncate">{t('views.table.importCsv')}</span>
                                        </Link>
                                    </Button>
                                )}
                            </div>
                        </PopoverContent>
                    </Popover>
                </div>
            </div>

            {/* Virtualized Table */}
            <p id={`list-cell-help-${project.id}`} className="sr-only">
                {t('listCells.help')}
            </p>
            <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] print:overflow-visible print:border-0">
                <div
                    ref={scrollContainerRef}
                    className="min-h-0 flex-1 overflow-auto [overflow-anchor:none] print:overflow-visible"
                    data-testid="table-virtual-scroll"
                >
                    <table
                        aria-describedby={`list-cell-help-${project.id}`}
                        className="table-fixed border-collapse text-left text-xs"
                        style={{ width: totalTableWidth }}
                    >
                        <thead className="sticky top-0 z-20 border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                            {table.getHeaderGroups().map((hg) => (
                                <tr key={hg.id}>
                                    <th
                                        style={{ width: checkboxColumnWidth }}
                                        className="border-r border-[var(--border-subtle)] bg-[var(--bg-surface)] px-0 text-center"
                                    >
                                        <div className="flex items-center justify-center">
                                            <Checkbox
                                                aria-label={t('views.table.selectMatching')}
                                                disabled={bulkBusy || !visibleIssues.length}
                                                checked={allSelected ? true : selected.length ? 'indeterminate' : false}
                                                onCheckedChange={(checked) =>
                                                    setSelectedIds(
                                                        new Set(checked ? visibleIssues.map((row) => row.id) : []),
                                                    )
                                                }
                                            />
                                        </div>
                                    </th>
                                    {hg.headers.map((header) => {
                                        const canSort = header.column.getCanSort();
                                        const sorted = header.column.getIsSorted();
                                        const minSize = header.column.columnDef.minSize ?? 80;
                                        const SortIcon =
                                            sorted === 'asc' ? ArrowUp : sorted === 'desc' ? ArrowDown : ArrowUpDown;
                                        return (
                                            <th
                                                key={header.id}
                                                aria-sort={
                                                    sorted === 'asc'
                                                        ? 'ascending'
                                                        : sorted === 'desc'
                                                          ? 'descending'
                                                          : undefined
                                                }
                                                style={{ width: header.getSize(), ...stickyStyle(header.column) }}
                                                className="relative border-r border-[var(--border-subtle)] px-2.5 py-2 select-none last:border-r-0"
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
                                                        <SortIcon
                                                            className={cn(
                                                                'size-3 shrink-0',
                                                                sorted ? 'text-[var(--accent-fg)]' : 'opacity-60',
                                                            )}
                                                        />
                                                    </button>
                                                ) : (
                                                    flexRender(header.column.columnDef.header, header.getContext())
                                                )}
                                                <div
                                                    role="separator"
                                                    aria-orientation="vertical"
                                                    tabIndex={0}
                                                    aria-label={`${t('agile.board.columnWidthMode')}: ${typeof header.column.columnDef.header === 'string' ? header.column.columnDef.header : header.column.id}`}
                                                    aria-valuenow={header.getSize()}
                                                    aria-valuemin={minSize}
                                                    aria-valuemax={800}
                                                    className="absolute inset-y-0 right-0 w-1.5 cursor-col-resize touch-none hover:bg-[var(--accent-fg)] focus:bg-[var(--accent-fg)]"
                                                    onMouseDown={header.getResizeHandler()}
                                                    onTouchStart={header.getResizeHandler()}
                                                    onDoubleClick={() => header.column.resetSize()}
                                                    onKeyDown={(event) => {
                                                        if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight')
                                                            return;
                                                        event.preventDefault();
                                                        const width =
                                                            header.getSize() + (event.key === 'ArrowLeft' ? -10 : 10);
                                                        setColumnSizing((prev) => ({
                                                            ...prev,
                                                            [header.column.id]: Math.max(minSize, Math.min(800, width)),
                                                        }));
                                                    }}
                                                />
                                            </th>
                                        );
                                    })}
                                    <th
                                        aria-label={t('listCells.actions')}
                                        data-testid="table-actions-header"
                                        style={{ width: actionsColumnWidth }}
                                        className="border-l border-[var(--border-subtle)] bg-[var(--bg-surface)] px-0 text-center"
                                    />
                                </tr>
                            ))}
                        </thead>

                        <tbody>
                            {flatItems.length === 0 ? (
                                <tr>
                                    <td
                                        colSpan={totalColSpan}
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
                                                colSpan={totalColSpan}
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
                                                    <td colSpan={totalColSpan} className="px-3">
                                                        <button
                                                            type="button"
                                                            aria-expanded={!item.collapsed}
                                                            onClick={() =>
                                                                setCollapsedGroups(toggleCollapsed(item.groupKey))
                                                            }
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
                                        const { toggleKey } = item;
                                        const collapsed = toggleKey !== null && collapsedIssues.has(toggleKey);

                                        const styles = evaluateConditionalFormatting(
                                            item.issue,
                                            conditionalRules,
                                            formulaResultsByIssue.get(item.issue.id),
                                            rollupValuesByIssue.get(item.issue.id),
                                        );
                                        const isSelected = selectedIds.has(item.issue.id);
                                        const isSubtaskRow =
                                            item.issue.issue_type.is_subtask ||
                                            item.issue.issue_type.hierarchy_level === 0;
                                        const isEpicRow = item.issue.issue_type.hierarchy_level >= 2;
                                        const canAddChild =
                                            Boolean(onOpenCreate) &&
                                            !isSubtaskRow &&
                                            Boolean(isEpicRow ? defaultChildIssueType : subtaskIssueType);
                                        const menuOpen = openRowMenuId === item.issue.id;
                                        const rowBusy = bulkBusy || rowActionBusyId === item.issue.id;

                                        return (
                                            <tr
                                                key={`${item.groupKey}-${item.issue.id}`}
                                                aria-selected={selectedIds.has(item.issue.id)}
                                                style={{
                                                    height: rowHeight,
                                                    backgroundColor: selectedIds.has(item.issue.id)
                                                        ? 'var(--accent-subtle)'
                                                        : (styles.rowStyle?.bgColor ?? undefined),
                                                    color: styles.rowStyle?.textColor ?? undefined,
                                                }}
                                                className={cn(
                                                    'group/row border-b border-[var(--border-subtle)] transition-colors hover:bg-[var(--bg-surface)]',
                                                    styles.rowStyle?.className,
                                                )}
                                            >
                                                <td
                                                    style={{ width: checkboxColumnWidth }}
                                                    className="border-r border-[var(--border-subtle)] px-0 text-center align-middle"
                                                >
                                                    <div className="flex items-center justify-center">
                                                        <Checkbox
                                                            aria-label={t('ui.selectIssue', { key: item.issue.key })}
                                                            disabled={bulkBusy}
                                                            checked={selectedIds.has(item.issue.id)}
                                                            onCheckedChange={(checked) =>
                                                                setSelectedIds((prev) => {
                                                                    const next = new Set(prev);
                                                                    if (checked) next.add(item.issue.id);
                                                                    else next.delete(item.issue.id);
                                                                    return next;
                                                                })
                                                            }
                                                        />
                                                    </div>
                                                </td>
                                                {rowModel.getVisibleCells().map((cell) => {
                                                    const colId = cell.column.id;
                                                    const address: CellAddress | null = isListColumn(colId)
                                                        ? { id: item.issue.id, groupKey: item.groupKey, column: colId }
                                                        : null;
                                                    const inRange =
                                                        address &&
                                                        selectedOccurrences.has(item) &&
                                                        selection?.columns.includes(address.column);
                                                    const cellRule =
                                                        styles.cellStyles[colId] ??
                                                        styles.cellStyles[colId.replace(/_id$/, '')];
                                                    return (
                                                        <td
                                                            key={cell.id}
                                                            tabIndex={address ? 0 : undefined}
                                                            onPointerDownCapture={
                                                                address
                                                                    ? (event) => {
                                                                          if (event.button !== 0 || bulkBusy) return;
                                                                          if (
                                                                              (event.target as HTMLElement).closest(
                                                                                  '[data-tree-toggle], [data-row-action], a[data-issue-preview]',
                                                                              )
                                                                          )
                                                                              return;
                                                                          if (event.shiftKey) {
                                                                              event.preventDefault();
                                                                              event.stopPropagation();
                                                                              setCellRange({
                                                                                  anchor: cellRange?.anchor ?? address,
                                                                                  end: address,
                                                                              });
                                                                              event.currentTarget.focus();
                                                                          } else
                                                                              setCellRange({
                                                                                  anchor: address,
                                                                                  end: address,
                                                                              });
                                                                      }
                                                                    : undefined
                                                            }
                                                            onClickCapture={
                                                                address
                                                                    ? (event) => {
                                                                          if (!event.shiftKey || bulkBusy) return;
                                                                          event.preventDefault();
                                                                          event.stopPropagation();
                                                                          event.currentTarget.focus();
                                                                          setCellRange({
                                                                              anchor: cellRange?.anchor ?? address,
                                                                              end: address,
                                                                          });
                                                                      }
                                                                    : undefined
                                                            }
                                                            onClick={
                                                                address
                                                                    ? (event) => {
                                                                          if (bulkBusy) return;
                                                                          if (
                                                                              (event.target as HTMLElement).closest(
                                                                                  'button, a, input, select, textarea, [contenteditable]',
                                                                              )
                                                                          )
                                                                              return;
                                                                          event.currentTarget.focus();
                                                                          draggingRange.current = true;
                                                                          setCellRange({
                                                                              anchor: address,
                                                                              end: address,
                                                                          });
                                                                      }
                                                                    : undefined
                                                            }
                                                            onMouseEnter={
                                                                address
                                                                    ? () => {
                                                                          if (!draggingRange.current || bulkBusy)
                                                                              return;
                                                                          setCellRange((prev) =>
                                                                              prev
                                                                                  ? { ...prev, end: address }
                                                                                  : { anchor: address, end: address },
                                                                          );
                                                                      }
                                                                    : undefined
                                                            }
                                                            onKeyDown={
                                                                address
                                                                    ? (event) => {
                                                                          if (
                                                                              event.target !== event.currentTarget ||
                                                                              bulkBusy
                                                                          )
                                                                              return;
                                                                          if (event.key === 'Escape')
                                                                              setCellRange(null);
                                                                          if (
                                                                              event.key === ' ' ||
                                                                              event.key === 'Enter'
                                                                          ) {
                                                                              event.preventDefault();
                                                                              const range =
                                                                                  event.shiftKey && cellRange
                                                                                      ? { ...cellRange, end: address }
                                                                                      : {
                                                                                            anchor: address,
                                                                                            end: address,
                                                                                        };
                                                                              setCellRange(range);
                                                                              if (
                                                                                  event.key === 'Enter' &&
                                                                                  !event.shiftKey
                                                                              )
                                                                                  startCellEdit(range);
                                                                          }
                                                                      }
                                                                    : undefined
                                                            }
                                                            onCopy={
                                                                address
                                                                    ? (event) => {
                                                                          if (
                                                                              (event.target as HTMLElement).closest(
                                                                                  'input, textarea, [contenteditable]',
                                                                              )
                                                                          )
                                                                              return;
                                                                          event.preventDefault();
                                                                          event.clipboardData.setData(
                                                                              'text/plain',
                                                                              inRange && selection
                                                                                  ? copyListCells(
                                                                                        selection.rows.map(
                                                                                            ({ issue }) => issue,
                                                                                        ),
                                                                                        selection.columns,
                                                                                    )
                                                                                  : copyListCells(
                                                                                        [item.issue],
                                                                                        [address.column],
                                                                                    ),
                                                                          );
                                                                      }
                                                                    : undefined
                                                            }
                                                            onPaste={
                                                                address && canEdit
                                                                    ? (event) => {
                                                                          if (
                                                                              bulkBusy ||
                                                                              (event.target as HTMLElement).closest(
                                                                                  'input, textarea, [contenteditable]',
                                                                              )
                                                                          )
                                                                              return;
                                                                          event.preventDefault();
                                                                          startCellEdit(
                                                                              inRange && cellRange
                                                                                  ? cellRange
                                                                                  : { anchor: address, end: address },
                                                                              event.clipboardData.getData('text/plain'),
                                                                              false,
                                                                          );
                                                                      }
                                                                    : undefined
                                                            }
                                                            onContextMenu={(event) => {
                                                                if (
                                                                    bulkBusy ||
                                                                    (event.target as HTMLElement).closest(
                                                                        'input, textarea, [contenteditable]',
                                                                    )
                                                                )
                                                                    return;
                                                                event.preventDefault();
                                                                const range = address
                                                                    ? inRange && cellRange
                                                                        ? cellRange
                                                                        : { anchor: address, end: address }
                                                                    : null;
                                                                if (range) setCellRange(range);
                                                                menuCell.current = event.currentTarget;
                                                                const rect =
                                                                    event.currentTarget.getBoundingClientRect();
                                                                setCellMenu({
                                                                    row: item.issue,
                                                                    range,
                                                                    x: event.clientX || rect.left,
                                                                    y: event.clientY || rect.bottom,
                                                                });
                                                            }}
                                                            style={{
                                                                width: cell.column.getSize(),
                                                                ...stickyStyle(cell.column),
                                                                backgroundColor:
                                                                    cellRule?.bgColor ??
                                                                    (cell.column.getIsPinned()
                                                                        ? selectedIds.has(item.issue.id)
                                                                            ? 'var(--accent-subtle)'
                                                                            : (styles.rowStyle?.bgColor ??
                                                                              'var(--bg-canvas)')
                                                                        : undefined),
                                                                color: cellRule?.textColor ?? undefined,
                                                            }}
                                                            className={cn(
                                                                'border-r border-[var(--border-subtle)] px-2 align-middle last:border-r-0',
                                                                colId === 'summary' &&
                                                                    !cell.column.getIsPinned() &&
                                                                    'group/cell relative',
                                                                colId === 'summary' &&
                                                                    Boolean(cell.column.getIsPinned()) &&
                                                                    'group/cell',
                                                                cellRule?.className,
                                                                inRange &&
                                                                    'relative outline -outline-offset-1 outline-[var(--accent-primary)]',
                                                            )}
                                                        >
                                                            {colId === treeColumnId && hasHierarchy ? (
                                                                <div
                                                                    className="flex min-w-0 items-center gap-1"
                                                                    style={
                                                                        item.depth > 0
                                                                            ? {
                                                                                  paddingLeft:
                                                                                      Math.min(item.depth, 6) * 20,
                                                                              }
                                                                            : undefined
                                                                    }
                                                                >
                                                                    {toggleKey ? (
                                                                        <button
                                                                            type="button"
                                                                            data-tree-toggle=""
                                                                            className="grid size-5 shrink-0 place-items-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]"
                                                                            aria-label={`${collapsed ? t('docs.editor.expand') : t('docs.editor.collapse')} ${item.issue.key}`}
                                                                            aria-expanded={!collapsed}
                                                                            onClick={() =>
                                                                                setCollapsedIssues(
                                                                                    toggleCollapsed(toggleKey),
                                                                                )
                                                                            }
                                                                        >
                                                                            {collapsed ? (
                                                                                <ChevronRight className="size-3.5" />
                                                                            ) : (
                                                                                <ChevronDown className="size-3.5" />
                                                                            )}
                                                                        </button>
                                                                    ) : (
                                                                        <span
                                                                            className="size-5 shrink-0"
                                                                            aria-hidden="true"
                                                                        />
                                                                    )}
                                                                    <div className="min-w-0 flex-1">
                                                                        {flexRender(
                                                                            cell.column.columnDef.cell,
                                                                            cell.getContext(),
                                                                        )}
                                                                    </div>
                                                                </div>
                                                            ) : (
                                                                flexRender(
                                                                    cell.column.columnDef.cell,
                                                                    cell.getContext(),
                                                                )
                                                            )}
                                                            {colId === 'summary' && (
                                                                <div
                                                                    data-row-action=""
                                                                    className={cn(
                                                                        'pointer-events-none absolute top-1/2 right-1.5 flex -translate-y-1/2 items-center gap-0.5 rounded-md pl-1 opacity-0 transition-opacity group-hover/row:pointer-events-auto group-hover/row:opacity-100 focus-within:pointer-events-auto focus-within:opacity-100',
                                                                        'group-has-[input:focus]/cell:hidden',
                                                                        isSelected
                                                                            ? 'bg-[var(--accent-subtle)]'
                                                                            : 'bg-[var(--bg-surface)]',
                                                                    )}
                                                                >
                                                                    <Tooltip delayDuration={300}>
                                                                        <TooltipTrigger asChild>
                                                                            <Link
                                                                                href={`/browse/${item.issue.key}`}
                                                                                data-issue-preview={item.issue.id}
                                                                                data-issue-preview-mode="modal"
                                                                                data-testid={`row-open-modal-${item.issue.id}`}
                                                                                aria-label={`${t('listCells.openIssue')} ${item.issue.key}`}
                                                                                className="grid size-6 place-items-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                                                            >
                                                                                <ArrowUpRight className="size-3.5" />
                                                                            </Link>
                                                                        </TooltipTrigger>
                                                                        <TooltipContent>
                                                                            {t('listCells.openIssue')}
                                                                        </TooltipContent>
                                                                    </Tooltip>
                                                                    {canAddChild && (
                                                                        <Tooltip delayDuration={300}>
                                                                            <TooltipTrigger asChild>
                                                                                <button
                                                                                    type="button"
                                                                                    disabled={rowBusy}
                                                                                    data-testid={`row-add-subtask-${item.issue.id}`}
                                                                                    aria-label={`${t('issues.addSubtask')} ${item.issue.key}`}
                                                                                    onClick={() =>
                                                                                        openAddChildIssue(
                                                                                            item.issue,
                                                                                            toggleKey,
                                                                                        )
                                                                                    }
                                                                                    className="grid size-6 cursor-pointer place-items-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:pointer-events-none disabled:opacity-50"
                                                                                >
                                                                                    <Plus className="size-3.5" />
                                                                                </button>
                                                                            </TooltipTrigger>
                                                                            <TooltipContent>
                                                                                {t('issues.addSubtask')}
                                                                            </TooltipContent>
                                                                        </Tooltip>
                                                                    )}
                                                                </div>
                                                            )}
                                                        </td>
                                                    );
                                                })}
                                                <td
                                                    style={{ width: actionsColumnWidth }}
                                                    className="border-l border-[var(--border-subtle)] px-0 text-center align-middle"
                                                >
                                                    <div
                                                        className="flex items-center justify-center"
                                                        data-row-action=""
                                                    >
                                                        <DropdownMenu
                                                            open={menuOpen}
                                                            onOpenChange={(open) =>
                                                                setOpenRowMenuId((prev) =>
                                                                    open
                                                                        ? item.issue.id
                                                                        : prev === item.issue.id
                                                                          ? null
                                                                          : prev,
                                                                )
                                                            }
                                                        >
                                                            <DropdownMenuTrigger asChild>
                                                                <button
                                                                    type="button"
                                                                    disabled={rowBusy}
                                                                    data-testid={`row-more-btn-${item.issue.id}`}
                                                                    aria-label={`${t('listCells.actions')} ${item.issue.key}`}
                                                                    className={cn(
                                                                        'grid size-7 cursor-pointer place-items-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:pointer-events-none disabled:opacity-50',
                                                                        menuOpen &&
                                                                            'bg-[var(--bg-hover)] text-[var(--text-primary)]',
                                                                    )}
                                                                >
                                                                    {rowActionBusyId === item.issue.id ? (
                                                                        <Loader2 className="size-3.5 animate-spin" />
                                                                    ) : (
                                                                        <Ellipsis className="size-3.5" />
                                                                    )}
                                                                </button>
                                                            </DropdownMenuTrigger>
                                                            <DropdownMenuContent
                                                                align="end"
                                                                className="w-56 text-xs"
                                                                data-testid={`row-more-menu-${item.issue.id}`}
                                                            >
                                                                <DropdownMenuItem
                                                                    onSelect={() =>
                                                                        openIssuePreview({
                                                                            id: item.issue.id,
                                                                            fullUrl: `/browse/${item.issue.key}`,
                                                                            mode: 'modal',
                                                                        })
                                                                    }
                                                                >
                                                                    <ArrowUpRight className="size-3.5 text-[var(--text-muted)]" />
                                                                    {t('listCells.openIssue')}
                                                                </DropdownMenuItem>
                                                                <DropdownMenuItem
                                                                    onSelect={() =>
                                                                        void handleCopyIssueKey(item.issue.key)
                                                                    }
                                                                >
                                                                    <Copy className="size-3.5 text-[var(--text-muted)]" />
                                                                    {t('issues.copyKey')}
                                                                </DropdownMenuItem>
                                                                <DropdownMenuItem
                                                                    onSelect={() =>
                                                                        void handleCopyIssueLink(item.issue.key)
                                                                    }
                                                                >
                                                                    <Link2 className="size-3.5 text-[var(--text-muted)]" />
                                                                    {t('agile.board.copyLink')}
                                                                </DropdownMenuItem>
                                                                <DropdownMenuItem asChild>
                                                                    <Link
                                                                        href={`/projects/${project.id}/board?q=${encodeURIComponent(item.issue.key)}`}
                                                                    >
                                                                        <KanbanSquare className="size-3.5 text-[var(--text-muted)]" />
                                                                        {t('issues.openOnBoard')}
                                                                    </Link>
                                                                </DropdownMenuItem>

                                                                {(canComment || canWork || canEdit || canLink) && (
                                                                    <DropdownMenuSeparator />
                                                                )}
                                                                {canComment && (
                                                                    <DropdownMenuItem
                                                                        onSelect={() =>
                                                                            openIssuePreview({
                                                                                id: item.issue.id,
                                                                                fullUrl: `/browse/${item.issue.key}`,
                                                                                mode: 'modal',
                                                                                action: 'comment',
                                                                            })
                                                                        }
                                                                    >
                                                                        <MessageSquare className="size-3.5 text-[var(--text-muted)]" />
                                                                        {t('issues.tabComments')}
                                                                    </DropdownMenuItem>
                                                                )}
                                                                {canWork && (
                                                                    <DropdownMenuItem
                                                                        onSelect={() =>
                                                                            openIssuePreview({
                                                                                id: item.issue.id,
                                                                                fullUrl: `/browse/${item.issue.key}`,
                                                                                mode: 'modal',
                                                                                action: 'worklog',
                                                                            })
                                                                        }
                                                                    >
                                                                        <Clock className="size-3.5 text-[var(--text-muted)]" />
                                                                        {t('issues.logWorkTitle')}
                                                                    </DropdownMenuItem>
                                                                )}
                                                                {canEdit && (
                                                                    <DropdownMenuItem
                                                                        onSelect={() =>
                                                                            openIssuePreview({
                                                                                id: item.issue.id,
                                                                                fullUrl: `/browse/${item.issue.key}`,
                                                                                mode: 'modal',
                                                                                action: 'attachment',
                                                                            })
                                                                        }
                                                                    >
                                                                        <Paperclip className="size-3.5 text-[var(--text-muted)]" />
                                                                        {t('issues.uploadFile')}
                                                                    </DropdownMenuItem>
                                                                )}
                                                                {canLink && (
                                                                    <>
                                                                        <DropdownMenuItem
                                                                            onSelect={() =>
                                                                                openIssuePreview({
                                                                                    id: item.issue.id,
                                                                                    fullUrl: `/browse/${item.issue.key}`,
                                                                                    mode: 'modal',
                                                                                    action: 'link',
                                                                                })
                                                                            }
                                                                        >
                                                                            <Link2 className="size-3.5 text-[var(--text-muted)]" />
                                                                            {t('issues.addLink')}
                                                                        </DropdownMenuItem>
                                                                        <DropdownMenuItem
                                                                            data-testid={`row-add-weblink-${item.issue.id}`}
                                                                            onSelect={() =>
                                                                                openWebLinkDialog(item.issue)
                                                                            }
                                                                        >
                                                                            <Globe className="size-3.5 text-[var(--text-muted)]" />
                                                                            {t('issues.addWebLink')}
                                                                        </DropdownMenuItem>
                                                                    </>
                                                                )}

                                                                {(canAddChild || Boolean(onOpenCreate) || canEdit) && (
                                                                    <DropdownMenuSeparator />
                                                                )}
                                                                {canAddChild && (
                                                                    <DropdownMenuItem
                                                                        onSelect={() =>
                                                                            openAddChildIssue(item.issue, toggleKey)
                                                                        }
                                                                    >
                                                                        <Plus className="size-3.5 text-[var(--text-muted)]" />
                                                                        {t('issues.addSubtask')}
                                                                    </DropdownMenuItem>
                                                                )}
                                                                {Boolean(onOpenCreate) && (
                                                                    <DropdownMenuItem
                                                                        data-testid={`row-clone-${item.issue.id}`}
                                                                        onSelect={() => openCloneDialog(item.issue)}
                                                                    >
                                                                        <CopyPlus className="size-3.5 text-[var(--text-muted)]" />
                                                                        {t('issues.cloneIssue')}
                                                                    </DropdownMenuItem>
                                                                )}
                                                                {canEdit && (
                                                                    <>
                                                                        <DropdownMenuItem
                                                                            onSelect={() =>
                                                                                openIssuePreview({
                                                                                    id: item.issue.id,
                                                                                    fullUrl: `/browse/${item.issue.key}`,
                                                                                    mode: 'modal',
                                                                                    action: 'move',
                                                                                })
                                                                            }
                                                                        >
                                                                            <ArrowRightLeft className="size-3.5 text-[var(--text-muted)]" />
                                                                            {t('issues.moveIssue')}
                                                                        </DropdownMenuItem>
                                                                        <DropdownMenuItem
                                                                            onSelect={() =>
                                                                                void handleRankIssue(item.issue, 'top')
                                                                            }
                                                                        >
                                                                            <ArrowUpToLine className="size-3.5 text-[var(--text-muted)]" />
                                                                            {t('issues.rankToTop')}
                                                                        </DropdownMenuItem>
                                                                        <DropdownMenuItem
                                                                            onSelect={() =>
                                                                                void handleRankIssue(
                                                                                    item.issue,
                                                                                    'bottom',
                                                                                )
                                                                            }
                                                                        >
                                                                            <ArrowDownToLine className="size-3.5 text-[var(--text-muted)]" />
                                                                            {t('issues.rankToBottom')}
                                                                        </DropdownMenuItem>
                                                                    </>
                                                                )}

                                                                <DropdownMenuSeparator />
                                                                <DropdownMenuItem
                                                                    onSelect={() => void handleToggleWatch(item.issue)}
                                                                >
                                                                    {item.issue.is_watching ? (
                                                                        <EyeOff className="size-3.5 text-[var(--text-muted)]" />
                                                                    ) : (
                                                                        <Eye className="size-3.5 text-[var(--text-muted)]" />
                                                                    )}
                                                                    {t(
                                                                        item.issue.is_watching
                                                                            ? 'issues.unwatch'
                                                                            : 'issues.watch',
                                                                    )}
                                                                </DropdownMenuItem>
                                                                <DropdownMenuItem
                                                                    onSelect={() => void handleToggleVote(item.issue)}
                                                                >
                                                                    <ThumbsUp className="size-3.5 text-[var(--text-muted)]" />
                                                                    {t(
                                                                        item.issue.has_voted
                                                                            ? 'issues.unvote'
                                                                            : 'issues.vote',
                                                                    )}
                                                                </DropdownMenuItem>
                                                                {canEdit && (
                                                                    <DropdownMenuItem
                                                                        onSelect={() =>
                                                                            void handleToggleFlag(item.issue)
                                                                        }
                                                                    >
                                                                        <Flag
                                                                            className={`size-3.5 ${
                                                                                item.issue.is_flagged
                                                                                    ? 'fill-current text-amber-500'
                                                                                    : 'text-[var(--text-muted)]'
                                                                            }`}
                                                                        />
                                                                        {t(
                                                                            item.issue.is_flagged
                                                                                ? 'agile.board.removeFlag'
                                                                                : 'agile.board.addFlag',
                                                                        )}
                                                                    </DropdownMenuItem>
                                                                )}

                                                                {(canEdit || canDelete) && <DropdownMenuSeparator />}
                                                                {canEdit && (
                                                                    <DropdownMenuItem
                                                                        onSelect={() =>
                                                                            void handleArchiveIssue(item.issue)
                                                                        }
                                                                    >
                                                                        <Archive className="size-3.5 text-[var(--text-muted)]" />
                                                                        {t('issues.archive')}
                                                                    </DropdownMenuItem>
                                                                )}
                                                                {canDelete && (
                                                                    <DropdownMenuItem
                                                                        className="text-[var(--danger-fg)] focus:text-[var(--danger-fg)]"
                                                                        onSelect={() =>
                                                                            setBulkDeleteConfirm([item.issue.id])
                                                                        }
                                                                    >
                                                                        <Trash2 className="size-3.5" />
                                                                        {t('issues.deleteIssue')}
                                                                    </DropdownMenuItem>
                                                                )}
                                                            </DropdownMenuContent>
                                                        </DropdownMenu>
                                                    </div>
                                                </td>
                                            </tr>
                                        );
                                    })}

                                    {paddingBottom > 0 && (
                                        <tr>
                                            <td
                                                colSpan={totalColSpan}
                                                style={{ height: paddingBottom, padding: 0, border: 0 }}
                                            />
                                        </tr>
                                    )}
                                </>
                            )}
                        </tbody>
                    </table>
                </div>
                {onOpenCreate && inlineCreateOpen ? (
                    <TableCreateRow
                        key={project.id}
                        projectId={project.id}
                        issueTypes={issueTypes}
                        disabled={bulkBusy}
                        open
                        onClose={() => setInlineCreateOpen(false)}
                    />
                ) : (
                    <footer className="flex shrink-0 flex-wrap items-center gap-2 border-t border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-1.5 text-xs text-[var(--text-secondary)] print:hidden">
                        {onOpenCreate && (
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="h-7 text-xs"
                                onClick={() => setInlineCreateOpen(true)}
                                data-testid="project-create-issue-btn"
                            >
                                <Plus className="size-3.5" />
                                {t('projects.createIssue')}
                            </Button>
                        )}
                        {selected.length > 0 && (
                            <>
                                <span aria-live="polite" className="font-medium text-[var(--accent-fg)]">
                                    {t('search.navigator.selectedCount', { count: selected.length })}
                                </span>
                                {(canEdit || canTransition) && (
                                    <>
                                        {canTransition && (
                                            <Select
                                                value={bulkStatus || 'unchanged'}
                                                onValueChange={(value) =>
                                                    setBulkStatus(value === 'unchanged' ? '' : value)
                                                }
                                                disabled={bulkBusy}
                                            >
                                                <SelectTrigger
                                                    className="h-7 w-36 text-xs"
                                                    aria-label={t('search.bulk.transitionTo')}
                                                >
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="unchanged">{t('issues.status')}</SelectItem>
                                                    {statuses.map((st) => (
                                                        <SelectItem key={st.id} value={String(st.id)}>
                                                            {st.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        )}
                                        {canEdit && (
                                            <Select
                                                value={bulkPriority || 'unchanged'}
                                                onValueChange={(value) =>
                                                    setBulkPriority(value === 'unchanged' ? '' : value)
                                                }
                                                disabled={bulkBusy}
                                            >
                                                <SelectTrigger
                                                    className="h-7 w-32 text-xs"
                                                    aria-label={t('search.bulk.setPriority')}
                                                >
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="unchanged">
                                                        {t('search.bulk.setPriority')}
                                                    </SelectItem>
                                                    {priorities.map((p) => (
                                                        <SelectItem key={p.id} value={String(p.id)}>
                                                            {p.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        )}
                                        {canEdit && canAssign && (
                                            <Select
                                                value={bulkAssignee || 'unchanged'}
                                                onValueChange={(value) =>
                                                    setBulkAssignee(value === 'unchanged' ? '' : value)
                                                }
                                                disabled={bulkBusy}
                                            >
                                                <SelectTrigger
                                                    className="h-7 w-32 text-xs"
                                                    aria-label={t('search.bulk.setAssignee')}
                                                >
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="unchanged">
                                                        {t('search.bulk.setAssignee')}
                                                    </SelectItem>
                                                    <SelectItem value="none">{t('search.bulk.unassigned')}</SelectItem>
                                                    {users.map((person) => (
                                                        <SelectItem key={person.id} value={String(person.id)}>
                                                            {person.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        )}
                                        {canEdit && sprints.length > 0 && (
                                            <Select
                                                value={bulkSprint || 'unchanged'}
                                                onValueChange={(value) =>
                                                    setBulkSprint(value === 'unchanged' ? '' : value)
                                                }
                                                disabled={bulkBusy}
                                            >
                                                <SelectTrigger
                                                    className="h-7 w-32 text-xs"
                                                    aria-label={t('views.table.columnsSprint')}
                                                >
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="unchanged">
                                                        {t('views.table.columnsSprint')}
                                                    </SelectItem>
                                                    <SelectItem value="none">
                                                        {t('agile.backlog.backlogSection')}
                                                    </SelectItem>
                                                    {sprints.map((sp) => (
                                                        <SelectItem key={sp.id} value={String(sp.id)}>
                                                            {sp.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        )}
                                        {canEdit && teams.length > 0 && (
                                            <Select
                                                value={bulkTeam || 'unchanged'}
                                                onValueChange={(value) =>
                                                    setBulkTeam(value === 'unchanged' ? '' : value)
                                                }
                                                disabled={bulkBusy}
                                            >
                                                <SelectTrigger
                                                    className="h-7 w-32 text-xs"
                                                    aria-label={t('issues.team')}
                                                >
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="unchanged">{t('issues.team')}</SelectItem>
                                                    <SelectItem value="none">{t('common.none')}</SelectItem>
                                                    {teams.map((tm) => (
                                                        <SelectItem key={tm.id} value={String(tm.id)}>
                                                            {tm.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        )}
                                        <Button
                                            type="button"
                                            size="sm"
                                            className="h-7 text-xs"
                                            onClick={() => void updateSelected(selected)}
                                            disabled={
                                                bulkBusy ||
                                                (!bulkPriority &&
                                                    !bulkAssignee &&
                                                    !bulkStatus &&
                                                    !bulkSprint &&
                                                    !bulkTeam)
                                            }
                                        >
                                            {t('search.bulk.runAction')}
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            className="h-7 text-xs"
                                            disabled={bulkBusy}
                                            onClick={() => void runBulkOperation(selected, { operation: 'watch' })}
                                        >
                                            {t('search.bulk.watch')}
                                        </Button>
                                        {canDelete && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="h-7 text-xs text-[var(--danger-fg)]"
                                                disabled={bulkBusy}
                                                onClick={() => setBulkDeleteConfirm(selected.map((r) => r.id))}
                                            >
                                                <Trash2 className="size-3.5" />
                                                {t('common.delete')}
                                            </Button>
                                        )}
                                    </>
                                )}
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    className="h-7 text-xs"
                                    disabled={bulkBusy}
                                    onClick={() => {
                                        setSelectedIds(new Set());
                                        setBulkPriority('');
                                        setBulkAssignee('');
                                        setBulkStatus('');
                                        setBulkSprint('');
                                        setBulkTeam('');
                                    }}
                                >
                                    {t('search.navigator.clearBtn')}
                                </Button>
                            </>
                        )}
                        {selection && cellRange && canEdit && (
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={bulkBusy}
                                onClick={() => startCellEdit(cellRange)}
                            >
                                {t('listCells.edit')}
                            </Button>
                        )}
                        <span className="ml-auto flex items-center gap-1.5 tabular-nums">
                            {isLoadingMore && <Loader2 className="size-3 animate-spin" />}
                            {isLoadingMore
                                ? t('views.table.loadingMore', {
                                      loaded: loadedCount.toLocaleString(),
                                      total: totalCount.toLocaleString(),
                                  })
                                : filteredRows.length !== totalCount
                                  ? t('views.table.filteredCount', {
                                        count: filteredRows.length.toLocaleString(),
                                        total: totalCount.toLocaleString(),
                                    })
                                  : t('views.table.rowsCount', { count: filteredRows.length.toLocaleString() })}
                        </span>
                    </footer>
                )}
            </div>

            <DropdownMenu open={cellMenu !== null} onOpenChange={(open) => !open && setCellMenu(null)}>
                <DropdownMenuTrigger asChild>
                    <button
                        type="button"
                        aria-hidden="true"
                        tabIndex={-1}
                        className="pointer-events-none fixed size-px opacity-0"
                        style={{ left: cellMenu?.x ?? 0, top: cellMenu?.y ?? 0 }}
                    />
                </DropdownMenuTrigger>
                <DropdownMenuContent
                    aria-label={t('listCells.actions')}
                    align="start"
                    sideOffset={0}
                    onCloseAutoFocus={(event) => {
                        event.preventDefault();
                        if (!cellEditor) menuCell.current?.focus();
                    }}
                >
                    {cellMenu && (
                        <>
                            <DropdownMenuItem asChild>
                                <Link href={`/browse/${cellMenu.row.key}`}>{t('listCells.openIssue')}</Link>
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                onSelect={() => {
                                    const area = cellMenu.range
                                        ? listCellRange(clipboardRows, clipboardColumns, cellMenu.range)
                                        : null;
                                    if (navigator.clipboard) {
                                        void navigator.clipboard
                                            .writeText(
                                                area
                                                    ? copyListCells(
                                                          area.rows.map(({ issue }) => issue),
                                                          area.columns,
                                                      )
                                                    : cellMenu.row.key,
                                            )
                                            .catch(() => toast.error(t('listCells.clipboardFailed')));
                                    } else toast.error(t('listCells.clipboardFailed'));
                                }}
                            >
                                {t('listCells.copy')}
                            </DropdownMenuItem>
                            {cellMenu.range && canEdit && (
                                <>
                                    <DropdownMenuItem
                                        onSelect={() => {
                                            if (cellMenu.range) startCellEdit(cellMenu.range);
                                        }}
                                    >
                                        {t('listCells.edit')}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() => {
                                            if (cellMenu.range) startCellEdit(cellMenu.range, '', false);
                                        }}
                                    >
                                        {t('listCells.paste')}
                                    </DropdownMenuItem>
                                </>
                            )}
                            <DropdownMenuItem
                                onSelect={() =>
                                    setSelectedIds((prev) => {
                                        const next = new Set(prev);
                                        if (next.has(cellMenu.row.id)) next.delete(cellMenu.row.id);
                                        else next.add(cellMenu.row.id);
                                        return next;
                                    })
                                }
                            >
                                {t(
                                    selectedIds.has(cellMenu.row.id)
                                        ? 'listCells.unselectIssue'
                                        : 'listCells.selectIssue',
                                )}
                            </DropdownMenuItem>
                            {(canEdit || canAssign || canDelete) && <DropdownMenuSeparator />}
                            {canEdit && (
                                <DropdownMenuSub>
                                    <DropdownMenuSubTrigger>{t('search.bulk.setPriority')}</DropdownMenuSubTrigger>
                                    <DropdownMenuSubContent>
                                        {priorities.map((p) => (
                                            <DropdownMenuItem
                                                key={p.id}
                                                onSelect={() =>
                                                    void runBulkOperation(
                                                        [cellMenu.row],
                                                        { operation: 'edit', edit: { priority_id: p.id } },
                                                        (updated) => {
                                                            setRows((prev) =>
                                                                prev.map((r) =>
                                                                    updated.has(r.id)
                                                                        ? { ...r, priority_id: p.id, priority: p }
                                                                        : r,
                                                                ),
                                                            );
                                                        },
                                                    )
                                                }
                                            >
                                                {p.name}
                                            </DropdownMenuItem>
                                        ))}
                                    </DropdownMenuSubContent>
                                </DropdownMenuSub>
                            )}
                            {canEdit && canAssign && (
                                <DropdownMenuSub>
                                    <DropdownMenuSubTrigger>{t('search.bulk.setAssignee')}</DropdownMenuSubTrigger>
                                    <DropdownMenuSubContent>
                                        <DropdownMenuItem
                                            onSelect={() =>
                                                void runBulkOperation(
                                                    [cellMenu.row],
                                                    { operation: 'edit', edit: { assignee_id: null } },
                                                    (updated) => {
                                                        setRows((prev) =>
                                                            prev.map((r) =>
                                                                updated.has(r.id)
                                                                    ? { ...r, assignee_id: null, assignee: null }
                                                                    : r,
                                                            ),
                                                        );
                                                    },
                                                )
                                            }
                                        >
                                            {t('search.bulk.unassigned')}
                                        </DropdownMenuItem>
                                        {users.map((u) => (
                                            <DropdownMenuItem
                                                key={u.id}
                                                onSelect={() =>
                                                    void runBulkOperation(
                                                        [cellMenu.row],
                                                        { operation: 'edit', edit: { assignee_id: u.id } },
                                                        (updated) => {
                                                            setRows((prev) =>
                                                                prev.map((r) =>
                                                                    updated.has(r.id)
                                                                        ? { ...r, assignee_id: u.id, assignee: u }
                                                                        : r,
                                                                ),
                                                            );
                                                        },
                                                    )
                                                }
                                            >
                                                {u.name}
                                            </DropdownMenuItem>
                                        ))}
                                    </DropdownMenuSubContent>
                                </DropdownMenuSub>
                            )}
                            {canEdit && sprints.length > 0 && (
                                <DropdownMenuSub>
                                    <DropdownMenuSubTrigger>{t('views.table.columnsSprint')}</DropdownMenuSubTrigger>
                                    <DropdownMenuSubContent>
                                        <DropdownMenuItem
                                            onSelect={() =>
                                                void runBulkOperation(
                                                    [cellMenu.row],
                                                    { operation: 'edit', edit: { sprint_id: null } },
                                                    (updated) => {
                                                        setRows((prev) =>
                                                            prev.map((r) =>
                                                                updated.has(r.id)
                                                                    ? { ...r, sprint_id: null, sprint: null }
                                                                    : r,
                                                            ),
                                                        );
                                                    },
                                                )
                                            }
                                        >
                                            {t('agile.backlog.backlogSection')}
                                        </DropdownMenuItem>
                                        {sprints.map((sp) => (
                                            <DropdownMenuItem
                                                key={sp.id}
                                                onSelect={() =>
                                                    void runBulkOperation(
                                                        [cellMenu.row],
                                                        { operation: 'edit', edit: { sprint_id: sp.id } },
                                                        (updated) => {
                                                            setRows((prev) =>
                                                                prev.map((r) =>
                                                                    updated.has(r.id)
                                                                        ? {
                                                                              ...r,
                                                                              sprint_id: sp.id,
                                                                              sprint: sp,
                                                                          }
                                                                        : r,
                                                                ),
                                                            );
                                                        },
                                                    )
                                                }
                                            >
                                                {sp.name}
                                            </DropdownMenuItem>
                                        ))}
                                    </DropdownMenuSubContent>
                                </DropdownMenuSub>
                            )}
                            {canDelete && (
                                <DropdownMenuItem
                                    className="text-[var(--danger-fg)]"
                                    onSelect={() => setBulkDeleteConfirm([cellMenu.row.id])}
                                >
                                    {t('common.delete')}
                                </DropdownMenuItem>
                            )}
                        </>
                    )}
                </DropdownMenuContent>
            </DropdownMenu>

            <Dialog
                open={cellEditor !== null}
                onOpenChange={(open) => !open && !batchPending.current && setCellEditor(null)}
            >
                <DialogContent className="max-w-2xl" aria-describedby="list-cell-edit-help">
                    <DialogHeader>
                        <DialogTitle>{t('listCells.edit')}</DialogTitle>
                    </DialogHeader>
                    {cellEditor && (
                        <>
                            <p id="list-cell-edit-help" className="text-sm text-[var(--text-muted)]">
                                {cellEditor.mode === 'paste'
                                    ? t('listCells.editHelp', {
                                          issue: cellEditor.rows[0].key,
                                          columns: cellEditor.columns.map((column) => cellLabels[column]).join(', '),
                                      })
                                    : t('listCells.gridHelp')}
                            </p>
                            {cellEditor.mode === 'paste' ? (
                                <textarea
                                    aria-label={t('listCells.values')}
                                    className="min-h-40 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-2 font-mono text-sm"
                                    value={cellEditor.text}
                                    onChange={(event) => setCellEditor({ ...cellEditor, text: event.target.value })}
                                    disabled={bulkBusy}
                                    spellCheck={false}
                                />
                            ) : (
                                <div className="max-h-[50vh] overflow-auto">
                                    <table className="w-full text-left text-sm">
                                        <thead>
                                            <tr>
                                                <th>{t('views.table.columnsKey')}</th>
                                                {cellEditor.columns.map((column) => (
                                                    <th key={column} scope="col" className="p-1">
                                                        {cellLabels[column]}
                                                    </th>
                                                ))}
                                            </tr>
                                            {cellEditor.rows.length > 1 && (
                                                <tr className="border-b border-[var(--border-subtle)] bg-[var(--bg-subtle)]/50">
                                                    <th
                                                        scope="row"
                                                        className="whitespace-nowrap p-1 text-xs font-medium text-[var(--text-muted)]"
                                                    >
                                                        {t('listCells.applyAll')}
                                                    </th>
                                                    {cellEditor.columns.map((column, columnIndex) => {
                                                        const applyValue = (nextVal: string) => {
                                                            setFillColumnValues((prev) => ({
                                                                ...prev,
                                                                [column]: nextVal,
                                                            }));
                                                            setCellEditor((prev) =>
                                                                prev && prev.mode === 'grid'
                                                                    ? {
                                                                          ...prev,
                                                                          values: prev.values.map((rowVals) =>
                                                                              rowVals.map((v, idx) =>
                                                                                  idx === columnIndex ? nextVal : v,
                                                                              ),
                                                                          ),
                                                                      }
                                                                    : prev,
                                                            );
                                                        };
                                                        return (
                                                            <td key={`fill-${column}`} className="min-w-32 p-1">
                                                                {column === 'priority_id' ? (
                                                                    <Select
                                                                        value={fillColumnValues[column] ?? '__keep__'}
                                                                        onValueChange={(v) =>
                                                                            v !== '__keep__' && applyValue(v)
                                                                        }
                                                                        disabled={bulkBusy}
                                                                    >
                                                                        <SelectTrigger className="h-7 text-xs">
                                                                            <SelectValue
                                                                                placeholder={t('listCells.applyAll')}
                                                                            />
                                                                        </SelectTrigger>
                                                                        <SelectContent>
                                                                            <SelectItem value="__keep__">
                                                                                {t('listCells.applyAll')}
                                                                            </SelectItem>
                                                                            {priorities.map((p) => (
                                                                                <SelectItem key={p.id} value={p.name}>
                                                                                    {p.name}
                                                                                </SelectItem>
                                                                            ))}
                                                                        </SelectContent>
                                                                    </Select>
                                                                ) : column === 'assignee_id' ? (
                                                                    <Select
                                                                        value={fillColumnValues[column] ?? '__keep__'}
                                                                        onValueChange={(v) =>
                                                                            v !== '__keep__' &&
                                                                            applyValue(v === '__empty__' ? '' : v)
                                                                        }
                                                                        disabled={bulkBusy || !canAssign}
                                                                    >
                                                                        <SelectTrigger className="h-7 text-xs">
                                                                            <SelectValue
                                                                                placeholder={t('listCells.applyAll')}
                                                                            />
                                                                        </SelectTrigger>
                                                                        <SelectContent>
                                                                            <SelectItem value="__keep__">
                                                                                {t('listCells.applyAll')}
                                                                            </SelectItem>
                                                                            <SelectItem value="__empty__">
                                                                                {t('globalCreate.unassigned')}
                                                                            </SelectItem>
                                                                            {users.map((u) => (
                                                                                <SelectItem
                                                                                    key={u.id}
                                                                                    value={u.email || u.name}
                                                                                >
                                                                                    {u.name}
                                                                                </SelectItem>
                                                                            ))}
                                                                        </SelectContent>
                                                                    </Select>
                                                                ) : column === 'sprint_id' ? (
                                                                    <Select
                                                                        value={fillColumnValues[column] ?? '__keep__'}
                                                                        onValueChange={(v) =>
                                                                            v !== '__keep__' &&
                                                                            applyValue(v === '__empty__' ? '' : v)
                                                                        }
                                                                        disabled={bulkBusy}
                                                                    >
                                                                        <SelectTrigger className="h-7 text-xs">
                                                                            <SelectValue
                                                                                placeholder={t('listCells.applyAll')}
                                                                            />
                                                                        </SelectTrigger>
                                                                        <SelectContent>
                                                                            <SelectItem value="__keep__">
                                                                                {t('listCells.applyAll')}
                                                                            </SelectItem>
                                                                            <SelectItem value="__empty__">
                                                                                {t('agile.backlog.backlogSection')}
                                                                            </SelectItem>
                                                                            {sprints.map((sp) => (
                                                                                <SelectItem key={sp.id} value={sp.name}>
                                                                                    {sp.name}
                                                                                </SelectItem>
                                                                            ))}
                                                                        </SelectContent>
                                                                    </Select>
                                                                ) : column === 'team_id' ? (
                                                                    <Select
                                                                        value={fillColumnValues[column] ?? '__keep__'}
                                                                        onValueChange={(v) =>
                                                                            v !== '__keep__' &&
                                                                            applyValue(v === '__empty__' ? '' : v)
                                                                        }
                                                                        disabled={bulkBusy}
                                                                    >
                                                                        <SelectTrigger className="h-7 text-xs">
                                                                            <SelectValue
                                                                                placeholder={t('listCells.applyAll')}
                                                                            />
                                                                        </SelectTrigger>
                                                                        <SelectContent>
                                                                            <SelectItem value="__keep__">
                                                                                {t('listCells.applyAll')}
                                                                            </SelectItem>
                                                                            <SelectItem value="__empty__">
                                                                                {t('common.none')}
                                                                            </SelectItem>
                                                                            {teams.map((tm) => (
                                                                                <SelectItem key={tm.id} value={tm.name}>
                                                                                    {tm.name}
                                                                                </SelectItem>
                                                                            ))}
                                                                        </SelectContent>
                                                                    </Select>
                                                                ) : (
                                                                    <Input
                                                                        type={
                                                                            column === 'start_date' ||
                                                                            column === 'due_date'
                                                                                ? 'date'
                                                                                : 'text'
                                                                        }
                                                                        className="h-7 text-xs"
                                                                        placeholder={t('listCells.applyAll')}
                                                                        value={fillColumnValues[column] ?? ''}
                                                                        disabled={bulkBusy}
                                                                        onChange={(e) => applyValue(e.target.value)}
                                                                    />
                                                                )}
                                                            </td>
                                                        );
                                                    })}
                                                </tr>
                                            )}
                                        </thead>
                                        <tbody>
                                            {cellEditor.rows.map((row, rowIndex) => (
                                                <tr key={row.id}>
                                                    <th scope="row" className="whitespace-nowrap p-1 font-normal">
                                                        {row.key}
                                                    </th>
                                                    {cellEditor.columns.map((column, columnIndex) => {
                                                        const cellVal = cellEditor.values[rowIndex][columnIndex];
                                                        const setCellVal = (nextVal: string) =>
                                                            setCellEditor({
                                                                ...cellEditor,
                                                                values: cellEditor.values.map((values, index) =>
                                                                    index === rowIndex
                                                                        ? values.map((value, cellIndex) =>
                                                                              cellIndex === columnIndex
                                                                                  ? nextVal
                                                                                  : value,
                                                                          )
                                                                        : values,
                                                                ),
                                                            });
                                                        return (
                                                            <td key={column} className="min-w-32 p-1">
                                                                {column === 'priority_id' ? (
                                                                    <Select
                                                                        value={cellVal}
                                                                        onValueChange={setCellVal}
                                                                        disabled={bulkBusy}
                                                                    >
                                                                        <SelectTrigger
                                                                            className="h-8 text-xs"
                                                                            aria-label={`${row.key} ${cellLabels[column]}`}
                                                                        >
                                                                            <SelectValue />
                                                                        </SelectTrigger>
                                                                        <SelectContent>
                                                                            {priorities.map((p) => (
                                                                                <SelectItem key={p.id} value={p.name}>
                                                                                    {p.name}
                                                                                </SelectItem>
                                                                            ))}
                                                                        </SelectContent>
                                                                    </Select>
                                                                ) : column === 'assignee_id' ? (
                                                                    <Select
                                                                        value={cellVal || '__empty__'}
                                                                        onValueChange={(v) =>
                                                                            setCellVal(v === '__empty__' ? '' : v)
                                                                        }
                                                                        disabled={bulkBusy || !canAssign}
                                                                    >
                                                                        <SelectTrigger
                                                                            className="h-8 text-xs"
                                                                            aria-label={`${row.key} ${cellLabels[column]}`}
                                                                        >
                                                                            <SelectValue />
                                                                        </SelectTrigger>
                                                                        <SelectContent>
                                                                            <SelectItem value="__empty__">
                                                                                {t('globalCreate.unassigned')}
                                                                            </SelectItem>
                                                                            {users.map((u) => (
                                                                                <SelectItem
                                                                                    key={u.id}
                                                                                    value={u.email || u.name}
                                                                                >
                                                                                    {u.name}
                                                                                </SelectItem>
                                                                            ))}
                                                                        </SelectContent>
                                                                    </Select>
                                                                ) : column === 'sprint_id' ? (
                                                                    <Select
                                                                        value={cellVal || '__empty__'}
                                                                        onValueChange={(v) =>
                                                                            setCellVal(v === '__empty__' ? '' : v)
                                                                        }
                                                                        disabled={bulkBusy}
                                                                    >
                                                                        <SelectTrigger
                                                                            className="h-8 text-xs"
                                                                            aria-label={`${row.key} ${cellLabels[column]}`}
                                                                        >
                                                                            <SelectValue />
                                                                        </SelectTrigger>
                                                                        <SelectContent>
                                                                            <SelectItem value="__empty__">
                                                                                {t('agile.backlog.backlogSection')}
                                                                            </SelectItem>
                                                                            {sprints.map((sp) => (
                                                                                <SelectItem key={sp.id} value={sp.name}>
                                                                                    {sp.name}
                                                                                </SelectItem>
                                                                            ))}
                                                                        </SelectContent>
                                                                    </Select>
                                                                ) : column === 'team_id' ? (
                                                                    <Select
                                                                        value={cellVal || '__empty__'}
                                                                        onValueChange={(v) =>
                                                                            setCellVal(v === '__empty__' ? '' : v)
                                                                        }
                                                                        disabled={bulkBusy}
                                                                    >
                                                                        <SelectTrigger
                                                                            className="h-8 text-xs"
                                                                            aria-label={`${row.key} ${cellLabels[column]}`}
                                                                        >
                                                                            <SelectValue />
                                                                        </SelectTrigger>
                                                                        <SelectContent>
                                                                            <SelectItem value="__empty__">
                                                                                {t('common.none')}
                                                                            </SelectItem>
                                                                            {teams.map((tm) => (
                                                                                <SelectItem key={tm.id} value={tm.name}>
                                                                                    {tm.name}
                                                                                </SelectItem>
                                                                            ))}
                                                                        </SelectContent>
                                                                    </Select>
                                                                ) : (
                                                                    <Input
                                                                        type={
                                                                            column === 'start_date' ||
                                                                            column === 'due_date'
                                                                                ? 'date'
                                                                                : 'text'
                                                                        }
                                                                        aria-label={`${row.key} ${cellLabels[column]}`}
                                                                        value={cellVal}
                                                                        disabled={bulkBusy}
                                                                        onChange={(event) =>
                                                                            setCellVal(event.target.value)
                                                                        }
                                                                    />
                                                                )}
                                                            </td>
                                                        );
                                                    })}
                                                </tr>
                                            ))}
                                        </tbody>
                                    </table>
                                </div>
                            )}
                            {cellError && (
                                <p role="alert" className="text-sm text-[var(--danger-fg)]">
                                    {cellError}
                                </p>
                            )}
                            <div className="flex justify-end gap-2">
                                <Button variant="ghost" disabled={bulkBusy} onClick={() => setCellEditor(null)}>
                                    {t('common.cancel')}
                                </Button>
                                <Button disabled={bulkBusy} onClick={saveCellEdits}>
                                    {bulkBusy ? t('common.saving') : t('common.save')}
                                </Button>
                            </div>
                        </>
                    )}
                </DialogContent>
            </Dialog>

            <AlertDialog
                open={bulkDeleteConfirm !== null}
                onOpenChange={(open) => !open && !bulkBusy && setBulkDeleteConfirm(null)}
            >
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('search.bulk.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('search.bulk.deleteConfirm', { count: bulkDeleteConfirm?.length ?? 0 })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={bulkBusy}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            disabled={bulkBusy}
                            onClick={(e) => {
                                e.preventDefault();
                                void confirmBulkDelete();
                            }}
                        >
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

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

            {/* Clone Issue Dialog */}
            <Dialog
                open={cloneTarget !== null}
                onOpenChange={(open) => !open && !cloneSubmitting && setCloneTarget(null)}
            >
                <DialogContent className="max-w-md" data-testid="clone-issue-dialog" aria-describedby={undefined}>
                    <DialogHeader>
                        <DialogTitle>
                            {cloneTarget ? t('issues.cloneDialogTitle', { key: cloneTarget.key }) : ''}
                        </DialogTitle>
                    </DialogHeader>
                    <form className="space-y-4" onSubmit={(event) => void handleSubmitClone(event)}>
                        <div className="space-y-1.5">
                            <Label htmlFor="clone-issue-summary">{t('issues.cloneSummaryLabel')}</Label>
                            <Input
                                id="clone-issue-summary"
                                autoFocus
                                maxLength={500}
                                value={cloneSummary}
                                onChange={(e) => setCloneSummary(e.target.value)}
                                disabled={cloneSubmitting}
                                data-testid="clone-summary-input"
                                required
                            />
                        </div>
                        <div className="space-y-2.5 text-xs">
                            {canLink && (
                                <label className="flex cursor-pointer items-center gap-2">
                                    <Checkbox
                                        checked={cloneLinkToSource}
                                        disabled={cloneSubmitting}
                                        onCheckedChange={(checked) => setCloneLinkToSource(Boolean(checked))}
                                    />
                                    <span>{t('issues.cloneLinkToSource')}</span>
                                </label>
                            )}
                            {cloneTarget &&
                                !cloneTarget.issue_type.is_subtask &&
                                cloneTarget.issue_type.hierarchy_level !== 0 && (
                                    <label className="flex cursor-pointer items-center gap-2">
                                        <Checkbox
                                            checked={cloneIncludeSubtasks}
                                            disabled={cloneSubmitting}
                                            onCheckedChange={(checked) => setCloneIncludeSubtasks(Boolean(checked))}
                                        />
                                        <span>{t('issues.cloneIncludeSubtasks')}</span>
                                    </label>
                                )}
                            {canLink && (
                                <label className="flex cursor-pointer items-center gap-2">
                                    <Checkbox
                                        checked={cloneIncludeLinks}
                                        disabled={cloneSubmitting}
                                        onCheckedChange={(checked) => setCloneIncludeLinks(Boolean(checked))}
                                    />
                                    <span>{t('issues.cloneIncludeLinks')}</span>
                                </label>
                            )}
                        </div>
                        {cloneError && (
                            <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                {cloneError}
                            </p>
                        )}
                        <div className="flex justify-end gap-2 pt-1">
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={cloneSubmitting}
                                onClick={() => setCloneTarget(null)}
                            >
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                size="sm"
                                disabled={cloneSubmitting || !cloneSummary.trim()}
                                data-testid="clone-submit-btn"
                            >
                                {cloneSubmitting && <Loader2 className="size-3.5 animate-spin" />}
                                {cloneSubmitting ? t('issues.cloning') : t('issues.cloneButton')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Add Web Link Dialog */}
            <Dialog
                open={webLinkTarget !== null}
                onOpenChange={(open) => !open && !webLinkSubmitting && setWebLinkTarget(null)}
            >
                <DialogContent className="max-w-md" data-testid="add-web-link-dialog" aria-describedby={undefined}>
                    <DialogHeader>
                        <DialogTitle>
                            {t('issues.addWebLink')}
                            {webLinkTarget ? ` · ${webLinkTarget.key}` : ''}
                        </DialogTitle>
                    </DialogHeader>
                    <form className="space-y-4" onSubmit={(event) => void handleSubmitWebLink(event)}>
                        <div className="space-y-1.5">
                            <Label htmlFor="web-link-url">{t('issues.webLinkUrlLabel')}</Label>
                            <Input
                                id="web-link-url"
                                type="url"
                                autoFocus
                                maxLength={2048}
                                placeholder="https://example.com/spec"
                                value={webLinkUrl}
                                onChange={(e) => setWebLinkUrl(e.target.value)}
                                disabled={webLinkSubmitting}
                                data-testid="dialog-web-link-url"
                                required
                            />
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="web-link-title">{t('issues.webLinkTitleLabel')}</Label>
                            <Input
                                id="web-link-title"
                                maxLength={255}
                                placeholder={t('issues.webLinkTitlePlaceholder')}
                                value={webLinkTitle}
                                onChange={(e) => setWebLinkTitle(e.target.value)}
                                disabled={webLinkSubmitting}
                                data-testid="dialog-web-link-title"
                            />
                        </div>
                        {webLinkError && (
                            <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                {webLinkError}
                            </p>
                        )}
                        <div className="flex justify-end gap-2 pt-1">
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={webLinkSubmitting}
                                onClick={() => setWebLinkTarget(null)}
                            >
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                size="sm"
                                disabled={webLinkSubmitting || !webLinkUrl.trim()}
                                data-testid="dialog-web-link-submit"
                            >
                                {webLinkSubmitting && <Loader2 className="size-3.5 animate-spin" />}
                                {t('common.add')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );
}
