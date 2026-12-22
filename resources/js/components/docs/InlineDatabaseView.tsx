import { Link, router } from '@inertiajs/react';
import { echoIsConfigured, useEcho } from '@laravel/echo-react';
import {
    CalendarDays,
    GanttChart,
    LayoutGrid,
    ArrowUpDown,
    Columns3,
    Database,
    ExternalLink,
    FilePlus2,
    Filter,
    Kanban,
    Lock,
    Plus,
    RefreshCw,
    Table as TableIcon,
    Trash2,
} from 'lucide-react';
import { type ReactNode, useCallback, useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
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
import {
    type ColumnSource,
    columnSourceReady,
    DatabaseColumnSourceFields,
} from '@/components/docs/DatabaseColumnSourceFields';
import { DatabaseCalendar, DatabaseGallery, DatabaseTimeline } from '@/components/docs/DatabaseLayouts';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { UserSummary } from '@/types/auth';
import type { DocIssuePreview } from '@/types/docs';

export type DatabaseColumnType =
    | 'text'
    | 'number'
    | 'select'
    | 'status'
    | 'date'
    | 'person'
    | 'issue_link'
    | 'checkbox'
    | 'relation'
    | 'rollup'
    | 'formula';

export interface DatabaseColumnDef {
    id: string;
    name: string;
    type: DatabaseColumnType;
    options?: string[];
    width?: number;
    database_id?: number;
    relation_column_id?: string;
    target_column_id?: string;
    aggregate?: string;
    expression?: string;
}

export interface DatabaseRelation {
    rows: { id: number; title: string }[];
    columns: { id: string; name: string }[];
}

export interface DatabaseViewFilter {
    column_id: string;
    op: 'eq' | 'neq' | 'contains' | 'not_contains' | 'gt' | 'lt' | 'is_empty' | 'is_not_empty';
    value?: unknown;
}

export interface DatabaseViewSort {
    column_id: string;
    direction: 'asc' | 'desc';
}

export interface PageDatabaseDto {
    id: number;
    organization_id: number;
    space_id: number;
    source_page_id: number | null;
    title: string;
    description: string | null;
    columns_schema: DatabaseColumnDef[];
}

export interface PageDatabaseViewDto {
    id: number;
    database_id: number;
    page_id: number | null;
    name: string;
    layout: 'table' | 'board' | 'calendar' | 'gallery' | 'timeline';
    group_by_column_id: string | null;
    filters: DatabaseViewFilter[];
    sorts: DatabaseViewSort[];
    visible_column_ids: string[];
}

export interface PageDatabaseRowDto {
    id: number;
    database_id: number;
    sort_order: string;
    cells: Record<string, unknown>;
    linked_page_id: number | null;
}

export interface PageDatabasePayload {
    database: PageDatabaseDto;
    view: PageDatabaseViewDto;
    views: PageDatabaseViewDto[];
    rows: PageDatabaseRowDto[];
    issue_previews: Record<string, DocIssuePreview>;
    relations?: Record<string, DatabaseRelation>;
    person_users: Record<string, UserSummary>;
    can_edit: boolean;
}

function DatabaseEchoSubscriber({
    spaceId,
    databaseId,
    onRefresh,
}: {
    spaceId: number;
    databaseId: number;
    onRefresh: () => void;
}) {
    useEcho<{ database_id?: number }>(
        `spaces.${spaceId}`,
        'PageDatabaseUpdated',
        (event) => {
            if (!event || event.database_id === databaseId) {
                onRefresh();
            }
        },
        [databaseId, onRefresh],
    );
    return null;
}

const COLUMN_TYPES: DatabaseColumnType[] = [
    'text',
    'number',
    'select',
    'status',
    'date',
    'person',
    'issue_link',
    'checkbox',
    'relation',
    'rollup',
    'formula',
];

const NONE_VALUE = '__none__';

const LAYOUTS = [
    { layout: 'table', icon: TableIcon, label: 'docs.database.layoutTable' },
    { layout: 'board', icon: Kanban, label: 'docs.database.layoutBoard' },
    { layout: 'calendar', icon: CalendarDays, label: 'docs.database.layoutCalendar' },
    { layout: 'gallery', icon: LayoutGrid, label: 'docs.database.layoutGallery' },
    { layout: 'timeline', icon: GanttChart, label: 'docs.database.layoutTimeline' },
] as const;

export function InlineDatabaseView({
    databaseId,
    viewId = null,
    isEditable = false,
    onViewChange,
    headerActions,
}: {
    databaseId: number;
    viewId?: number | null;
    isEditable?: boolean;
    onViewChange?: (nextViewId: number) => void;
    headerActions?: ReactNode;
}) {
    const { t } = useTranslation();
    const [data, setData] = useState<PageDatabasePayload | null>(null);
    const [loading, setLoading] = useState(true);
    const [error, setError] = useState<string | null>(null);
    const [revision, setRevision] = useState(0);
    const [pendingDeleteRowId, setPendingDeleteRowId] = useState<number | null>(null);
    const [expandingRowId, setExpandingRowId] = useState<number | null>(null);

    // Add column popover state
    const [colOpen, setColOpen] = useState(false);
    const [newColName, setNewColName] = useState('');
    const [newColType, setNewColType] = useState<DatabaseColumnType>('text');
    const [newColOptions, setNewColOptions] = useState('Todo, In Progress, Done');
    const [newColSource, setNewColSource] = useState<ColumnSource>({});

    // Add filter state
    const [filterOpen, setFilterOpen] = useState(false);
    const [filterColId, setFilterColId] = useState('');
    const [filterOp, setFilterOp] = useState<DatabaseViewFilter['op']>('contains');
    const [filterValue, setFilterValue] = useState('');

    // Sort state
    const [sortOpen, setSortOpen] = useState(false);
    const [sortColId, setSortColId] = useState('');
    const [sortDir, setSortDir] = useState<'asc' | 'desc'>('asc');

    const refresh = useCallback(() => {
        setRevision((r) => r + 1);
    }, []);

    const fetchDatabase = useCallback(async () => {
        setLoading(true);
        setError(null);
        const qs = viewId ? `?view_id=${viewId}` : '';
        const res = await docsRequest<PageDatabasePayload>('GET', `/docs/databases/${databaseId}${qs}`);
        setLoading(false);
        if (res.ok && res.data) {
            setData(res.data);
        } else {
            setError(res.message ?? t('docs.database.loadFailed'));
        }
    }, [databaseId, viewId, t]);

    useEffect(() => {
        void fetchDatabase();
    }, [fetchDatabase, revision]);

    useEffect(() => {
        const timer = window.setInterval(() => {
            if (!document.hidden) refresh();
        }, 30_000);
        window.addEventListener('focus', refresh);
        return () => {
            window.clearInterval(timer);
            window.removeEventListener('focus', refresh);
        };
    }, [refresh]);

    const canEdit = Boolean(isEditable && data?.can_edit);
    const columns = useMemo(() => data?.database.columns_schema ?? [], [data]);
    const activeView = data?.view ?? null;
    const rows = data?.rows ?? [];

    const visibleColumns = useMemo(() => {
        if (
            !activeView ||
            !Array.isArray(activeView.visible_column_ids) ||
            activeView.visible_column_ids.length === 0
        ) {
            return columns;
        }
        const visibleSet = new Set(activeView.visible_column_ids);
        const filtered = columns.filter((c) => visibleSet.has(c.id));
        return filtered.length > 0 ? filtered : columns;
    }, [columns, activeView]);

    const handlePatchView = async (patch: Partial<PageDatabaseViewDto>) => {
        if (!activeView || !canEdit) return;
        const res = await docsRequest<{ view: PageDatabaseViewDto }>(
            'PATCH',
            `/docs/database-views/${activeView.id}`,
            patch,
        );
        if (res.ok) {
            refresh();
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleCreateLinkedView = async () => {
        if (!data || !canEdit) return;
        const res = await docsRequest<{ view: PageDatabaseViewDto }>(
            'POST',
            `/docs/databases/${data.database.id}/views`,
            {
                name: `${t('docs.database.viewLabel')} ${data.views.length + 1}`,
                layout: 'table',
            },
        );
        if (res.ok && res.data?.view) {
            onViewChange?.(res.data.view.id);
            refresh();
            toast.success(t('docs.database.viewCreated'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleAddColumn = async () => {
        if (!data || !canEdit) return;
        const cleanName = newColName.trim();
        if (!cleanName || !columnSourceReady(newColType, newColSource)) return;
        const slug = cleanName
            .toLowerCase()
            .replace(/[^a-z0-9]+/g, '_')
            .replace(/^_+|_+$/g, '')
            .slice(0, 40);
        const colId = `${slug || 'col'}_${Date.now().toString(36).slice(-4)}`;
        const options =
            newColType === 'select' || newColType === 'status'
                ? newColOptions
                      .split(',')
                      .map((s) => s.trim())
                      .filter(Boolean)
                : [];
        const nextSchema: DatabaseColumnDef[] = [
            ...columns,
            {
                id: colId,
                name: cleanName,
                type: newColType,
                ...(options.length > 0 ? { options } : {}),
                ...newColSource,
            },
        ];
        const res = await docsRequest('PATCH', `/docs/databases/${data.database.id}`, {
            columns_schema: nextSchema,
        });
        if (res.ok) {
            setNewColName('');
            setNewColSource({});
            setColOpen(false);
            refresh();
            toast.success(t('docs.database.columnAdded'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleAddRow = async (cells: Record<string, unknown> = {}) => {
        if (!data || !canEdit) return;
        const res = await docsRequest('POST', `/docs/databases/${data.database.id}/rows`, {
            cells,
        });
        if (res.ok) {
            refresh();
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleUpdateCell = async (rowId: number, colId: string, value: unknown) => {
        if (!canEdit) return;
        const res = await docsRequest('PATCH', `/docs/database-rows/${rowId}`, {
            cells: { [colId]: value === '' ? null : value },
        });
        if (res.ok) {
            refresh();
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleDeleteRow = async (rowId: number) => {
        if (!canEdit) return;
        const res = await docsRequest('DELETE', `/docs/database-rows/${rowId}`);
        setPendingDeleteRowId(null);
        if (res.ok) {
            refresh();
            toast.success(t('docs.database.rowDeleted'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleExpandRow = async (row: PageDatabaseRowDto) => {
        if (row.linked_page_id) {
            router.visit(`/docs/${row.linked_page_id}`);
            return;
        }
        if (!canEdit) return;
        setExpandingRowId(row.id);
        const res = await docsRequest<{ page_id: number; url: string }>(
            'POST',
            `/docs/database-rows/${row.id}/expand`,
            {},
        );
        setExpandingRowId(null);
        if (res.ok && res.data) {
            refresh();
            toast.success(t('docs.database.rowExpanded'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleAddFilter = () => {
        if (!activeView || !filterColId) return;
        const nextFilters: DatabaseViewFilter[] = [
            ...(activeView.filters ?? []),
            {
                column_id: filterColId,
                op: filterOp,
                value: filterValue,
            },
        ];
        void handlePatchView({ filters: nextFilters });
        setFilterValue('');
        setFilterOpen(false);
    };

    const handleClearFilters = () => {
        if (!activeView) return;
        void handlePatchView({ filters: [] });
        setFilterOpen(false);
    };

    const handleApplySort = () => {
        if (!activeView || !sortColId) return;
        void handlePatchView({ sorts: [{ column_id: sortColId, direction: sortDir }] });
        setSortOpen(false);
    };

    const handleClearSorts = () => {
        if (!activeView) return;
        void handlePatchView({ sorts: [] });
        setSortOpen(false);
    };

    const boardGroupColumn = useMemo(() => {
        if (activeView?.group_by_column_id) {
            const found = columns.find((c) => c.id === activeView.group_by_column_id);
            if (found) return found;
        }
        return columns.find((c) => c.type === 'status' || c.type === 'select') ?? columns[0] ?? null;
    }, [activeView, columns]);

    const cellText = (v: unknown): string => {
        if (typeof v === 'string') return v;
        if (typeof v === 'number' || typeof v === 'boolean') return String(v);
        return '';
    };

    const boardColumns = useMemo(() => {
        if (!boardGroupColumn) return [];
        const groups = new Map<string, PageDatabaseRowDto[]>();
        for (const opt of boardGroupColumn.options ?? []) {
            groups.set(opt, []);
        }
        for (const row of rows) {
            const key = cellText(row.cells?.[boardGroupColumn.id]);
            if (!groups.has(key)) groups.set(key, []);
            groups.get(key)!.push(row);
        }
        return Array.from(groups.entries());
    }, [boardGroupColumn, rows]);

    // Calendar and timeline run along a date column; the timeline ends on the next one, if any.
    const dateColumns = columns.filter((c) => c.type === 'date');
    const dateColumn = dateColumns.find((c) => c.id === activeView?.group_by_column_id) ?? dateColumns[0] ?? null;
    const endColumn = dateColumn ? (dateColumns[dateColumns.indexOf(dateColumn) + 1] ?? null) : null;

    const cellLabel = (column: DatabaseColumnDef, value: unknown): string => {
        if (column.type === 'person') return data?.person_users[String(value)]?.name ?? '';
        if (column.type === 'checkbox') return value ? '✓' : '';
        if (column.type === 'relation') return relationTitles(data?.relations?.[column.id], value).join(', ');
        return cellText(value);
    };

    const rowTitle = (row: PageDatabaseRowDto) => {
        const titleColumn = columns.find((c) => c.type === 'text') ?? columns[0];
        const text = (titleColumn && cellText(row.cells?.[titleColumn.id])) || `${t('docs.database.row')} #${row.id}`;
        return row.linked_page_id ? (
            <Link href={`/docs/${row.linked_page_id}`} className="hover:underline">
                {text}
            </Link>
        ) : (
            text
        );
    };

    if (loading && !data) {
        return (
            <div
                data-testid="inline-database-loading"
                className="my-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4 text-xs text-[var(--text-muted)]"
            >
                {t('common.loading')}
            </div>
        );
    }

    if (error && !data) {
        return (
            <div
                data-testid="inline-database-error"
                className="my-3 flex items-center justify-between gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-subtle)] px-3.5 py-2.5 text-xs text-[var(--text-muted)]"
            >
                <span className="inline-flex items-center gap-1.5">
                    <Lock className="h-3.5 w-3.5 shrink-0" />
                    <span>{error}</span>
                </span>
                {headerActions}
            </div>
        );
    }

    if (!data || !activeView) return null;

    const echoReady = typeof window !== 'undefined' && echoIsConfigured();

    return (
        <div
            data-testid={`inline-database-${data.database.id}`}
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            {echoReady && data.database.space_id > 0 && (
                <DatabaseEchoSubscriber
                    spaceId={data.database.space_id}
                    databaseId={data.database.id}
                    onRefresh={refresh}
                />
            )}

            {/* Header toolbar */}
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2">
                <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <Database className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                    <span className="truncate text-sm font-semibold text-[var(--text-primary)]">
                        {data.database.title}
                    </span>

                    {data.views.length > 0 && (
                        <Select value={String(activeView.id)} onValueChange={(val) => onViewChange?.(Number(val))}>
                            <SelectTrigger
                                className="h-7 w-auto min-w-[120px] text-xs"
                                aria-label={t('docs.database.viewLabel')}
                            >
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {data.views.map((v) => (
                                    <SelectItem key={v.id} value={String(v.id)} className="text-xs">
                                        {v.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    )}

                    {canEdit && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-7 gap-1 px-2 text-xs text-[var(--text-secondary)]"
                            onClick={handleCreateLinkedView}
                        >
                            <Plus className="h-3 w-3" />
                            <span className="hidden sm:inline">{t('docs.database.newView')}</span>
                        </Button>
                    )}
                </div>

                <div className="flex flex-wrap items-center gap-1">
                    {canEdit && (
                        <div className="inline-flex items-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-0.5">
                            {LAYOUTS.map(({ layout, icon: Icon, label }) => (
                                <button
                                    key={layout}
                                    type="button"
                                    onClick={() => void handlePatchView({ layout })}
                                    title={t(label)}
                                    aria-label={t(label)}
                                    aria-pressed={activeView.layout === layout}
                                    className={`inline-flex cursor-pointer items-center gap-1 rounded px-2 py-0.5 text-[11px] font-medium ${
                                        activeView.layout === layout
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <Icon className="h-3 w-3" />
                                    {activeView.layout === layout && <span>{t(label)}</span>}
                                </button>
                            ))}
                            {(activeView.layout === 'calendar' || activeView.layout === 'timeline') &&
                                dateColumns.length > 1 && (
                                    <Select
                                        value={dateColumn?.id ?? ''}
                                        onValueChange={(id) => void handlePatchView({ group_by_column_id: id })}
                                    >
                                        <SelectTrigger
                                            className="h-6 w-auto text-[11px]"
                                            aria-label={t('docs.database.dateColumn')}
                                        >
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {dateColumns.map((c) => (
                                                <SelectItem key={c.id} value={c.id} className="text-xs">
                                                    {c.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                )}
                        </div>
                    )}

                    {canEdit && (
                        <Popover open={filterOpen} onOpenChange={setFilterOpen}>
                            <PopoverTrigger asChild>
                                <Button type="button" variant="ghost" size="sm" className="h-7 gap-1 px-2 text-xs">
                                    <Filter className="h-3 w-3" />
                                    <span className="hidden sm:inline">{t('docs.database.filter')}</span>
                                    {(activeView.filters?.length ?? 0) > 0 && (
                                        <Badge variant="primary" className="px-1 text-[10px]">
                                            {activeView.filters.length}
                                        </Badge>
                                    )}
                                </Button>
                            </PopoverTrigger>
                            <PopoverContent align="end" className="w-72 space-y-2.5 p-3">
                                <div className="text-xs font-semibold text-[var(--text-primary)]">
                                    {t('docs.database.filter')}
                                </div>
                                <Select value={filterColId || columns[0]?.id || ''} onValueChange={setFilterColId}>
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue placeholder={t('docs.database.column')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {columns.map((c) => (
                                            <SelectItem key={c.id} value={c.id} className="text-xs">
                                                {c.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Select
                                    value={filterOp}
                                    onValueChange={(v) => setFilterOp(v as DatabaseViewFilter['op'])}
                                >
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="contains" className="text-xs">
                                            {t('docs.database.opContains')}
                                        </SelectItem>
                                        <SelectItem value="eq" className="text-xs">
                                            {t('docs.database.opEquals')}
                                        </SelectItem>
                                        <SelectItem value="neq" className="text-xs">
                                            {t('docs.database.opNotEquals')}
                                        </SelectItem>
                                        <SelectItem value="is_empty" className="text-xs">
                                            {t('docs.database.opEmpty')}
                                        </SelectItem>
                                        <SelectItem value="is_not_empty" className="text-xs">
                                            {t('docs.database.opNotEmpty')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                                {filterOp !== 'is_empty' && filterOp !== 'is_not_empty' && (
                                    <Input
                                        value={filterValue}
                                        onChange={(e) => setFilterValue(e.target.value)}
                                        placeholder={t('docs.database.filterValue')}
                                        className="h-7 text-xs"
                                    />
                                )}
                                <div className="flex items-center justify-between gap-2">
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="h-7 text-xs"
                                        onClick={handleClearFilters}
                                    >
                                        {t('docs.database.clear')}
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        className="h-7 text-xs"
                                        onClick={() => {
                                            if (!filterColId && columns[0]) setFilterColId(columns[0].id);
                                            handleAddFilter();
                                        }}
                                    >
                                        {t('docs.database.apply')}
                                    </Button>
                                </div>
                            </PopoverContent>
                        </Popover>
                    )}

                    {canEdit && (
                        <Popover open={sortOpen} onOpenChange={setSortOpen}>
                            <PopoverTrigger asChild>
                                <Button type="button" variant="ghost" size="sm" className="h-7 gap-1 px-2 text-xs">
                                    <ArrowUpDown className="h-3 w-3" />
                                    <span className="hidden sm:inline">{t('docs.database.sort')}</span>
                                </Button>
                            </PopoverTrigger>
                            <PopoverContent align="end" className="w-64 space-y-2.5 p-3">
                                <div className="text-xs font-semibold text-[var(--text-primary)]">
                                    {t('docs.database.sort')}
                                </div>
                                <Select value={sortColId || columns[0]?.id || ''} onValueChange={setSortColId}>
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue placeholder={t('docs.database.column')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {columns.map((c) => (
                                            <SelectItem key={c.id} value={c.id} className="text-xs">
                                                {c.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Select value={sortDir} onValueChange={(v) => setSortDir(v as 'asc' | 'desc')}>
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="asc" className="text-xs">
                                            {t('docs.database.sortAsc')}
                                        </SelectItem>
                                        <SelectItem value="desc" className="text-xs">
                                            {t('docs.database.sortDesc')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                                <div className="flex items-center justify-between gap-2">
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="h-7 text-xs"
                                        onClick={handleClearSorts}
                                    >
                                        {t('docs.database.clear')}
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        className="h-7 text-xs"
                                        onClick={() => {
                                            if (!sortColId && columns[0]) setSortColId(columns[0].id);
                                            handleApplySort();
                                        }}
                                    >
                                        {t('docs.database.apply')}
                                    </Button>
                                </div>
                            </PopoverContent>
                        </Popover>
                    )}

                    {canEdit && (
                        <Popover open={colOpen} onOpenChange={setColOpen}>
                            <PopoverTrigger asChild>
                                <Button type="button" variant="ghost" size="sm" className="h-7 gap-1 px-2 text-xs">
                                    <Columns3 className="h-3 w-3" />
                                    <span className="hidden sm:inline">{t('docs.database.addColumn')}</span>
                                </Button>
                            </PopoverTrigger>
                            <PopoverContent align="end" className="w-72 space-y-2.5 p-3">
                                <div className="text-xs font-semibold text-[var(--text-primary)]">
                                    {t('docs.database.addColumn')}
                                </div>
                                <Input
                                    value={newColName}
                                    onChange={(e) => setNewColName(e.target.value)}
                                    placeholder={t('docs.database.columnNamePlaceholder')}
                                    className="h-7 text-xs"
                                />
                                <Select
                                    value={newColType}
                                    onValueChange={(v) => {
                                        setNewColType(v as DatabaseColumnType);
                                        setNewColSource({});
                                    }}
                                >
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {COLUMN_TYPES.map((ct) => (
                                            <SelectItem
                                                key={t(`docs.database.type_${ct}`)}
                                                value={ct}
                                                className="text-xs"
                                            >
                                                {ct}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <DatabaseColumnSourceFields
                                    type={newColType}
                                    source={newColSource}
                                    onChange={setNewColSource}
                                    spaceId={data.database.space_id}
                                    databaseId={data.database.id}
                                    columns={columns}
                                    relations={data.relations ?? {}}
                                />
                                {(newColType === 'select' || newColType === 'status') && (
                                    <Input
                                        value={newColOptions}
                                        onChange={(e) => setNewColOptions(e.target.value)}
                                        placeholder={t('docs.database.optionsPlaceholder')}
                                        className="h-7 text-xs"
                                    />
                                )}
                                <Button
                                    type="button"
                                    size="sm"
                                    className="h-7 w-full text-xs"
                                    onClick={handleAddColumn}
                                >
                                    {t('docs.database.addColumn')}
                                </Button>
                            </PopoverContent>
                        </Popover>
                    )}

                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-7 w-7 text-[var(--text-muted)]"
                        onClick={refresh}
                        aria-label={t('common.actions')}
                    >
                        <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
                    </Button>
                    {headerActions}
                </div>
            </div>

            {/* Body */}
            {activeView.layout === 'calendar' ? (
                <DatabaseCalendar
                    rows={rows}
                    title={rowTitle}
                    dateColumn={dateColumn}
                    onAdd={canEdit && dateColumn ? (date) => void handleAddRow({ [dateColumn.id]: date }) : undefined}
                />
            ) : activeView.layout === 'timeline' ? (
                <DatabaseTimeline rows={rows} title={rowTitle} startColumn={dateColumn} endColumn={endColumn} />
            ) : activeView.layout === 'gallery' ? (
                <DatabaseGallery rows={rows} title={rowTitle} columns={visibleColumns} cellLabel={cellLabel} />
            ) : activeView.layout === 'board' && boardGroupColumn ? (
                <div className="flex gap-3 overflow-x-auto p-3" data-testid="inline-database-board">
                    {boardColumns.map(([groupVal, groupRows]) => (
                        <div
                            key={groupVal || '__ungrouped__'}
                            className="w-64 shrink-0 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2"
                        >
                            <div className="mb-2 flex items-center justify-between px-1">
                                <Badge variant="default" className="text-[11px]">
                                    {groupVal || t('docs.database.ungrouped')}
                                </Badge>
                                <span className="text-[11px] text-[var(--text-muted)]">{groupRows.length}</span>
                            </div>
                            <div className="space-y-2">
                                {groupRows.map((row) => {
                                    const titleCol = columns.find((c) => c.type === 'text') ?? columns[0];
                                    const titleText = titleCol ? cellText(row.cells?.[titleCol.id]) : '';
                                    return (
                                        <div
                                            key={row.id}
                                            className="space-y-1.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-2.5 text-xs shadow-2xs"
                                        >
                                            <div className="flex items-start justify-between gap-2 font-medium text-[var(--text-primary)]">
                                                <span className="line-clamp-2">
                                                    {titleText || `${t('docs.database.row')} #${row.id}`}
                                                </span>
                                                {row.linked_page_id ? (
                                                    <Link
                                                        href={`/docs/${row.linked_page_id}`}
                                                        className="shrink-0 text-[var(--accent-fg)] hover:underline"
                                                        aria-label={t('docs.database.openSubpage')}
                                                    >
                                                        <ExternalLink className="h-3.5 w-3.5" />
                                                    </Link>
                                                ) : (
                                                    canEdit && (
                                                        <button
                                                            type="button"
                                                            onClick={() => void handleExpandRow(row)}
                                                            className="shrink-0 cursor-pointer text-[var(--text-muted)] hover:text-[var(--accent-fg)]"
                                                            title={t('docs.database.expandToPage')}
                                                        >
                                                            <FilePlus2 className="h-3.5 w-3.5" />
                                                        </button>
                                                    )
                                                )}
                                            </div>

                                            {canEdit && (boardGroupColumn.options?.length ?? 0) > 0 && (
                                                <Select
                                                    value={groupVal || NONE_VALUE}
                                                    onValueChange={(nextVal) =>
                                                        void handleUpdateCell(
                                                            row.id,
                                                            boardGroupColumn.id,
                                                            nextVal === NONE_VALUE ? null : nextVal,
                                                        )
                                                    }
                                                >
                                                    <SelectTrigger className="h-6 text-[11px]">
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value={NONE_VALUE} className="text-xs">
                                                            —
                                                        </SelectItem>
                                                        {(boardGroupColumn.options ?? []).map((opt) => (
                                                            <SelectItem key={opt} value={opt} className="text-xs">
                                                                {opt}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            )}
                                        </div>
                                    );
                                })}
                            </div>
                        </div>
                    ))}
                </div>
            ) : (
                <div className="overflow-x-auto" data-testid="inline-database-table">
                    <table className="w-full border-collapse text-xs">
                        <thead>
                            <tr className="border-b border-[var(--border-subtle)] bg-[var(--bg-subtle)]/50 text-left text-[11px] font-semibold text-[var(--text-secondary)]">
                                {visibleColumns.map((col) => (
                                    <th
                                        key={col.id}
                                        style={col.width ? { minWidth: `${col.width}px` } : undefined}
                                        className="border-r border-[var(--border-subtle)] px-2.5 py-2 last:border-r-0"
                                    >
                                        {col.name}
                                    </th>
                                ))}
                                <th className="w-20 px-2 py-2 text-right">{t('common.actions')}</th>
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-[var(--border-subtle)]">
                            {rows.length === 0 ? (
                                <tr>
                                    <td
                                        colSpan={visibleColumns.length + 1}
                                        className="px-3 py-4 text-center text-xs text-[var(--text-muted)]"
                                    >
                                        {t('docs.database.emptyRows')}
                                    </td>
                                </tr>
                            ) : (
                                rows.map((row) => (
                                    <tr key={row.id} className="hover:bg-[var(--bg-hover)]/40">
                                        {visibleColumns.map((col) => (
                                            <td
                                                key={col.id}
                                                className="border-r border-[var(--border-subtle)] px-2 py-1.5 align-middle last:border-r-0"
                                            >
                                                <DatabaseCellEditor
                                                    col={col}
                                                    value={row.cells?.[col.id]}
                                                    canEdit={canEdit}
                                                    issuePreviews={data.issue_previews}
                                                    relation={data.relations?.[col.id]}
                                                    personUsers={data.person_users}
                                                    onChange={(val) => void handleUpdateCell(row.id, col.id, val)}
                                                />
                                            </td>
                                        ))}
                                        <td className="px-2 py-1.5 text-right whitespace-nowrap">
                                            <div className="inline-flex items-center gap-1">
                                                {row.linked_page_id ? (
                                                    <Link
                                                        href={`/docs/${row.linked_page_id}`}
                                                        className="inline-flex h-6 items-center gap-1 rounded px-1.5 text-[11px] font-medium text-[var(--accent-fg)] hover:bg-[var(--bg-hover)]"
                                                    >
                                                        <ExternalLink className="h-3 w-3" />
                                                        <span>{t('docs.database.openSubpage')}</span>
                                                    </Link>
                                                ) : (
                                                    canEdit && (
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon"
                                                            className="h-6 w-6 text-[var(--text-muted)] hover:text-[var(--accent-fg)]"
                                                            disabled={expandingRowId === row.id}
                                                            onClick={() => void handleExpandRow(row)}
                                                            aria-label={t('docs.database.expandToPage')}
                                                            title={t('docs.database.expandToPage')}
                                                        >
                                                            <FilePlus2 className="h-3.5 w-3.5" />
                                                        </Button>
                                                    )
                                                )}
                                                {canEdit && (
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon"
                                                        className="h-6 w-6 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                        onClick={() => setPendingDeleteRowId(row.id)}
                                                        aria-label={t('docs.database.deleteRow')}
                                                    >
                                                        <Trash2 className="h-3.5 w-3.5" />
                                                    </Button>
                                                )}
                                            </div>
                                        </td>
                                    </tr>
                                ))
                            )}
                        </tbody>
                    </table>
                </div>
            )}

            {canEdit && (
                <div className="border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-1.5">
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="h-7 gap-1 px-2 text-xs text-[var(--text-secondary)]"
                        onClick={() => void handleAddRow()}
                    >
                        <Plus className="h-3.5 w-3.5" />
                        <span>{t('docs.database.addRow')}</span>
                    </Button>
                </div>
            )}

            <AlertDialog
                open={pendingDeleteRowId !== null}
                onOpenChange={(open) => {
                    if (!open) setPendingDeleteRowId(null);
                }}
            >
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.database.deleteRowTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('docs.database.deleteRowDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            onClick={() => {
                                if (pendingDeleteRowId !== null) {
                                    void handleDeleteRow(pendingDeleteRowId);
                                }
                            }}
                        >
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}

function formatCellString(v: unknown): string {
    if (typeof v === 'string') return v;
    if (typeof v === 'number' || typeof v === 'boolean') return String(v);
    return '';
}

function relationTitles(relation: DatabaseRelation | undefined, value: unknown): string[] {
    if (!Array.isArray(value)) return [];
    return value.flatMap((id) => relation?.rows.find((row) => row.id === id)?.title ?? []);
}

function DatabaseCellEditor({
    col,
    value,
    canEdit,
    issuePreviews,
    personUsers,
    relation,
    onChange,
}: {
    col: DatabaseColumnDef;
    value: unknown;
    canEdit: boolean;
    issuePreviews: Record<string, DocIssuePreview>;
    personUsers: Record<string, UserSummary>;
    relation?: DatabaseRelation;
    onChange: (next: unknown) => void;
}) {
    const { t } = useTranslation();
    const [draft, setDraft] = useState<string>(() => formatCellString(value));

    useEffect(() => {
        setDraft(formatCellString(value));
    }, [value]);

    if (col.type === 'relation') {
        const ids = Array.isArray(value) ? (value as number[]) : [];
        const titles = relationTitles(relation, ids).join(', ');
        if (!canEdit) return <span>{titles}</span>;
        return (
            <Popover>
                <PopoverTrigger asChild>
                    <button
                        type="button"
                        className="min-h-6 w-full cursor-pointer truncate text-left"
                        aria-label={col.name}
                    >
                        {titles || <span className="text-[var(--text-muted)]">—</span>}
                    </button>
                </PopoverTrigger>
                <PopoverContent align="start" className="max-h-64 w-64 space-y-1 overflow-y-auto p-2">
                    {(relation?.rows ?? []).map((row) => (
                        <label key={row.id} className="flex cursor-pointer items-center gap-2 text-xs">
                            <Checkbox
                                checked={ids.includes(row.id)}
                                onCheckedChange={(on) => {
                                    const next = on ? [...ids, row.id] : ids.filter((id) => id !== row.id);
                                    onChange(next.length > 0 ? next : null);
                                }}
                            />
                            <span className="truncate">{row.title}</span>
                        </label>
                    ))}
                </PopoverContent>
            </Popover>
        );
    }

    if (col.type === 'rollup' || col.type === 'formula') {
        const shown = typeof value === 'number' ? Math.round(value * 100) / 100 : value;
        return (
            <span className="text-[var(--text-secondary)]">
                {typeof shown === 'string' || typeof shown === 'number' || typeof shown === 'boolean'
                    ? String(shown)
                    : ''}
            </span>
        );
    }

    if (col.type === 'checkbox') {
        const checked = Boolean(value);
        return (
            <div className="flex justify-center">
                <Checkbox
                    checked={checked}
                    disabled={!canEdit}
                    onCheckedChange={(next) => onChange(Boolean(next))}
                    aria-label={col.name}
                />
            </div>
        );
    }

    if (col.type === 'select' || col.type === 'status') {
        const current = typeof value === 'string' ? value : '';
        const options = col.options ?? [];
        if (!canEdit || options.length === 0) {
            return current ? (
                <Badge variant={col.type === 'status' ? 'primary' : 'default'} className="text-[11px]">
                    {current}
                </Badge>
            ) : (
                <span className="text-[var(--text-muted)]">—</span>
            );
        }
        return (
            <Select value={current || NONE_VALUE} onValueChange={(val) => onChange(val === NONE_VALUE ? null : val)}>
                <SelectTrigger className="h-7 border-transparent bg-transparent px-1.5 text-xs hover:border-[var(--border-subtle)]">
                    <SelectValue placeholder="—" />
                </SelectTrigger>
                <SelectContent>
                    <SelectItem value={NONE_VALUE} className="text-xs">
                        —
                    </SelectItem>
                    {options.map((opt) => (
                        <SelectItem key={opt} value={opt} className="text-xs">
                            {opt}
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
        );
    }

    if (col.type === 'issue_link') {
        const key = typeof value === 'string' ? value.trim().toUpperCase() : '';
        const preview = key ? issuePreviews[key] : undefined;
        return (
            <div className="flex items-center gap-1.5">
                {key &&
                    preview &&
                    (preview.restricted ? (
                        <span
                            data-restricted="true"
                            className="inline-flex items-center gap-1 rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-muted)]"
                        >
                            <Lock className="h-2.5 w-2.5" />[{key}] ({t('docs.issueEmbed.restricted')})
                        </span>
                    ) : (
                        <Link
                            href={preview.url}
                            className="inline-flex max-w-[14rem] items-center gap-1 truncate rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                        >
                            <span className="font-mono font-semibold">{preview.key}</span>
                            <span className="truncate text-[var(--text-primary)]">{preview.summary}</span>
                        </Link>
                    ))}
                {canEdit && (
                    <Input
                        value={draft}
                        onChange={(e) => setDraft(e.target.value)}
                        onBlur={() => {
                            const norm = draft.trim().toUpperCase();
                            if (norm !== key) onChange(norm || null);
                        }}
                        placeholder="ENG-1"
                        className="h-6 w-24 border-transparent bg-transparent px-1.5 font-mono text-[11px] hover:border-[var(--border-subtle)] focus:border-[var(--accent-primary)] focus:bg-[var(--bg-canvas)]"
                    />
                )}
                {!canEdit && !key && <span className="text-[var(--text-muted)]">—</span>}
            </div>
        );
    }

    if (col.type === 'person') {
        const uid = typeof value === 'number' ? value : typeof value === 'string' ? Number(value) : 0;
        const user = uid > 0 ? personUsers[String(uid)] : undefined;
        return (
            <div className="flex items-center gap-1.5">
                {user ? (
                    <span className="inline-flex items-center gap-1.5 text-xs text-[var(--text-primary)]">
                        <span className="flex h-4 w-4 items-center justify-center rounded-full bg-[var(--accent-primary)] text-[9px] font-bold text-white">
                            {user.name.slice(0, 1).toUpperCase()}
                        </span>
                        <span className="truncate">{user.name}</span>
                    </span>
                ) : uid > 0 ? (
                    <span className="text-xs text-[var(--text-secondary)]">#{uid}</span>
                ) : (
                    !canEdit && <span className="text-[var(--text-muted)]">—</span>
                )}
                {canEdit && (
                    <Input
                        type="number"
                        min={1}
                        value={draft}
                        onChange={(e) => setDraft(e.target.value)}
                        onBlur={() => {
                            const num = Number(draft.trim());
                            const cur = uid > 0 ? uid : 0;
                            if (draft.trim() === '' && cur !== 0) onChange(null);
                            else if (Number.isInteger(num) && num > 0 && num !== cur) onChange(num);
                        }}
                        placeholder="User ID"
                        className="h-6 w-20 border-transparent bg-transparent px-1.5 text-[11px] hover:border-[var(--border-subtle)] focus:border-[var(--accent-primary)] focus:bg-[var(--bg-canvas)]"
                    />
                )}
            </div>
        );
    }

    if (!canEdit) {
        return <span className="text-[var(--text-primary)]">{draft || '—'}</span>;
    }

    return (
        <Input
            type={col.type === 'number' ? 'number' : col.type === 'date' ? 'date' : 'text'}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={() => {
                const prev = formatCellString(value);
                if (draft !== prev) {
                    if (col.type === 'number') {
                        const n = Number(draft);
                        onChange(draft.trim() === '' ? null : Number.isFinite(n) ? n : prev);
                    } else {
                        onChange(draft.trim() || null);
                    }
                }
            }}
            className="h-7 border-transparent bg-transparent px-1.5 text-xs hover:border-[var(--border-subtle)] focus:border-[var(--accent-primary)] focus:bg-[var(--bg-canvas)]"
        />
    );
}
