import { Head, Link, router, usePage } from '@inertiajs/react';
import { flexRender } from '@tanstack/react-table';
import { type LegacyColumnDef, getCoreRowModel, getSortedRowModel, useLegacyTable } from '@tanstack/react-table/legacy';
import {
    BookmarkPlus,
    Columns,
    Download,
    Ellipsis,
    ExternalLink,
    FileSpreadsheet,
    FileUp,
    LayoutList,
    Link2,
    Lock,
    PanelRight,
    Printer,
    SlidersHorizontal,
    Sparkles,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { formatCustomFieldDisplay } from '@/components/issues/CustomFieldRenderer';
import { CqlSearchBar } from '@/components/cql/CqlSearchBar';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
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
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { Organization } from '@/types/org';
import type {
    AutocompleteSchemaDto,
    NavigatorIssueDto,
    NavigatorMetadataDto,
    PaginatedResult,
    SavedFilterDto,
} from '@/types/search';

interface NavigatorProps extends SharedPageProps {
    organization: Organization;
    cql: string;
    cqlError: string | null;
    viewMode: string;
    selectedKey: string | null;
    activeFilter: SavedFilterDto | null;
    savedFilters: SavedFilterDto[];
    favoriteFilterIds: number[];
    results: PaginatedResult<NavigatorIssueDto>;
    autocompleteSchema: AutocompleteSchemaDto;
    metadata: NavigatorMetadataDto;
}

type BulkOp = 'edit' | 'transition' | 'move' | 'watch' | 'unwatch' | 'delete';

export default function IssuesNavigator() {
    const { t } = useTranslation();
    const {
        cql: initialCql,
        cqlError,
        viewMode: initialViewMode,
        selectedKey: initialSelectedKey,
        activeFilter,
        savedFilters,
        results,
        autocompleteSchema,
        metadata,
        canAccessAdmin,
    } = usePage<NavigatorProps>().props;

    const [cql, setCql] = useState(initialCql ?? '');
    const [viewMode, setViewMode] = useState<'list' | 'split'>(initialViewMode === 'split' ? 'split' : 'list');
    const [selectedIssueKey, setSelectedIssueKey] = useState<string | null>(
        initialSelectedKey ?? results.data[0]?.key ?? null,
    );
    const [columnVisibility, setColumnVisibility] = useState<Record<string, boolean>>({});
    const [showColumnsMenu, setShowColumnsMenu] = useState(false);
    const [selectedIds, setSelectedIds] = useState<number[]>([]);

    // Save Filter modal state

    // Bulk modal state
    const [bulkOpen, setBulkOpen] = useState(false);
    const bulkParamHandledRef = useRef(false);

    useEffect(() => {
        if (bulkParamHandledRef.current || typeof window === 'undefined') return;
        const params = new URLSearchParams(window.location.search);
        if (params.get('bulk') === '1' && results.data.length > 0) {
            bulkParamHandledRef.current = true;
            setSelectedIds(results.data.map((r) => r.id));
            setBulkOpen(true);
        }
    }, [results.data]);
    const [bulkOp, setBulkOp] = useState<BulkOp>('edit');
    const [bulkBusy, setBulkBusy] = useState(false);
    const [bulkFeedback, setBulkFeedback] = useState<string | null>(null);
    const [bulkPriorityId, setBulkPriorityId] = useState('');
    const [bulkAssigneeId, setBulkAssigneeId] = useState('');
    const [bulkStoryPoints, setBulkStoryPoints] = useState('');
    const [bulkLabels, setBulkLabels] = useState('');
    const [bulkSecurityId, setBulkSecurityId] = useState('');
    const [bulkToStatusId, setBulkToStatusId] = useState('');
    const [bulkResolutionId, setBulkResolutionId] = useState('');
    const [bulkTargetProjectId, setBulkTargetProjectId] = useState('');
    const [bulkTargetTypeId, setBulkTargetTypeId] = useState('');
    const [bulkStatusMap, setBulkStatusMap] = useState<Record<number, string>>({});

    const navigateWithCql = (nextCql: string, page = 1, nextView = viewMode) => {
        router.get(
            '/issues',
            {
                cql: nextCql || undefined,
                page: page > 1 ? page : undefined,
                view: nextView,
            },
            { preserveState: true, preserveScroll: true },
        );
    };

    const toggleRow = (id: number) => {
        setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
    };

    const toggleAllOnPage = () => {
        const pageIds = results.data.map((r) => r.id);
        const allSelected = pageIds.length > 0 && pageIds.every((id) => selectedIds.includes(id));
        if (allSelected) {
            setSelectedIds((prev) => prev.filter((id) => !pageIds.includes(id)));
        } else {
            setSelectedIds((prev) => Array.from(new Set([...prev, ...pageIds])));
        }
    };

    const selectedIssues = useMemo(
        () => results.data.filter((r) => selectedIds.includes(r.id)),
        [results.data, selectedIds],
    );

    const distinctSelectedStatuses = useMemo(() => {
        const map = new Map<number, string>();
        for (const iss of selectedIssues) {
            if (iss.status) map.set(iss.status.id, iss.status.name);
        }
        return Array.from(map.entries()).map(([id, name]) => ({ id, name }));
    }, [selectedIssues]);

    const columns = useMemo<LegacyColumnDef<NavigatorIssueDto>[]>(() => {
        const base: LegacyColumnDef<NavigatorIssueDto>[] = [
            {
                id: 'select',
                header: () => (
                    <input
                        type="checkbox"
                        checked={results.data.length > 0 && results.data.every((item) => selectedIds.includes(item.id))}
                        onChange={toggleAllOnPage}
                        aria-label={t('ui.selectAllIssues')}
                    />
                ),
                cell: ({ row }) => (
                    <input
                        type="checkbox"
                        checked={selectedIds.includes(row.original.id)}
                        onChange={() => toggleRow(row.original.id)}
                        aria-label={t('ui.selectIssue', { key: row.original.key })}
                    />
                ),
            },
            {
                accessorKey: 'key',
                header: t('ui.colKey'),
                cell: ({ row }) => (
                    <div className="flex items-center gap-1.5">
                        <IssueTypeIcon
                            slug={row.original.issue_type?.slug}
                            icon={row.original.issue_type?.icon}
                            color={row.original.issue_type?.color}
                            size={14}
                            title={row.original.issue_type?.name}
                        />
                        <Link
                            href={`/browse/${row.original.key}`}
                            className="font-mono text-xs font-semibold text-[var(--accent-fg)] hover:underline"
                        >
                            {row.original.key}
                        </Link>
                        {row.original.security_level_id && (
                            <span title={row.original.security_level_name ?? t('ui.restrictedIssue')}>
                                <Lock className="h-3 w-3 text-amber-500" />
                            </span>
                        )}
                    </div>
                ),
            },
            {
                accessorKey: 'summary',
                header: t('globalCreate.summaryLabel'),
                cell: ({ row }) => (
                    <button
                        type="button"
                        onClick={() => {
                            if (viewMode === 'split') setSelectedIssueKey(row.original.key);
                            else router.visit(`/browse/${row.original.key}`);
                        }}
                        className="max-w-md truncate text-left text-xs font-medium text-[var(--text-primary)] hover:underline cursor-pointer"
                    >
                        {row.original.summary}
                    </button>
                ),
            },
            {
                id: 'issue_type',
                header: t('globalCreate.issueTypeLabel'),
                accessorFn: (row) => row.issue_type?.name ?? '',
                cell: ({ row }) => (
                    <span className="inline-flex items-center gap-1.5 text-xs text-[var(--text-secondary)]">
                        <IssueTypeIcon
                            slug={row.original.issue_type?.slug}
                            icon={row.original.issue_type?.icon}
                            color={row.original.issue_type?.color}
                            size={13}
                        />
                        <span>{row.original.issue_type?.name}</span>
                    </span>
                ),
            },
            {
                id: 'status',
                header: t('issues.status'),
                accessorFn: (row) => row.status?.name ?? '',
                cell: ({ row }) =>
                    row.original.status ? (
                        <StatusBadge
                            name={row.original.status.name}
                            category={row.original.status.category}
                            className="text-[10px]"
                        />
                    ) : null,
            },
            {
                id: 'priority',
                header: t('issues.priority'),
                accessorFn: (row) => row.priority?.name ?? '',
                cell: ({ row }) => (
                    <span className="inline-flex items-center gap-1.5 text-xs text-[var(--text-secondary)]">
                        <PriorityIcon
                            slug={row.original.priority?.slug}
                            color={row.original.priority?.color}
                            size={13}
                        />
                        <span>{row.original.priority?.name}</span>
                    </span>
                ),
            },
            {
                id: 'assignee',
                header: t('issues.assignee'),
                accessorFn: (row) => row.assignee?.name ?? t('search.bulk.unassigned'),
                cell: ({ row }) => (
                    <span className="text-xs text-[var(--text-secondary)]">
                        {row.original.assignee?.name ?? t('search.bulk.unassigned')}
                    </span>
                ),
            },
            {
                accessorKey: 'story_points',
                header: t('issues.storyPoints'),
                cell: ({ row }) => (
                    <span className="font-mono text-xs text-[var(--text-muted)]">
                        {row.original.story_points ?? '—'}
                    </span>
                ),
            },
            {
                accessorKey: 'updated_at',
                header: t('issues.updated'),
                cell: ({ row }) => (
                    <span className="text-xs text-[var(--text-muted)]">
                        {String(row.original.updated_at).slice(0, 10)}
                    </span>
                ),
            },
        ];

        for (const cf of metadata.customFields.slice(0, 6)) {
            base.push({
                id: `cf_${cf.id}`,
                header: cf.name,
                accessorFn: (row) => row.custom_fields?.[`cf_${cf.id}`] ?? null,
                cell: ({ row }) => (
                    <span className="text-xs text-[var(--text-secondary)]">
                        {formatCustomFieldDisplay(cf, row.original.custom_fields?.[`cf_${cf.id}`], metadata.users, {
                            yes: t('ui.yes'),
                            no: t('ui.no'),
                        })}
                    </span>
                ),
            });
        }
        return base;
    }, [results.data, selectedIds, viewMode, metadata.customFields, metadata.users, t]);

    const table = useLegacyTable({
        data: results.data,
        columns,
        state: { columnVisibility },
        onColumnVisibilityChange: setColumnVisibility,
        getCoreRowModel: getCoreRowModel(),
        getSortedRowModel: getSortedRowModel(),
    });

    const activeSplitIssue = useMemo(
        () => results.data.find((i) => i.key === selectedIssueKey) ?? results.data[0] ?? null,
        [results.data, selectedIssueKey],
    );

    const handleExecuteBulk = async () => {
        if (selectedIds.length === 0) return;
        setBulkBusy(true);
        setBulkFeedback(null);
        try {
            const payload: Record<string, unknown> = {
                operation: bulkOp,
                issue_ids: selectedIds,
            };

            if (bulkOp === 'edit') {
                const edit: Record<string, unknown> = {};
                if (bulkPriorityId) edit.priority_id = Number(bulkPriorityId);
                if (bulkAssigneeId === '__unassigned__') edit.assignee_id = null;
                else if (bulkAssigneeId) edit.assignee_id = Number(bulkAssigneeId);
                if (bulkStoryPoints !== '') edit.story_points = Number(bulkStoryPoints);
                if (bulkLabels.trim()) {
                    edit.labels = bulkLabels
                        .split(',')
                        .map((s) => s.trim())
                        .filter(Boolean);
                }
                if (bulkSecurityId === '__clear__') edit.security_level_id = null;
                else if (bulkSecurityId) edit.security_level_id = Number(bulkSecurityId);
                payload.edit = edit;
            } else if (bulkOp === 'transition') {
                payload.transition = {
                    to_status_id: bulkToStatusId ? Number(bulkToStatusId) : null,
                    resolution_id: bulkResolutionId ? Number(bulkResolutionId) : null,
                };
            } else if (bulkOp === 'move') {
                const mapping: Record<number, number> = {};
                for (const [srcId, dstId] of Object.entries(bulkStatusMap)) {
                    if (dstId) mapping[Number(srcId)] = Number(dstId);
                }
                payload.move = {
                    target_project_id: Number(bulkTargetProjectId),
                    target_issue_type_id: bulkTargetTypeId ? Number(bulkTargetTypeId) : null,
                    status_mapping: mapping,
                };
            }

            const res = await fetch('/issues/bulk', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify(payload),
            });
            const body = (await res.json().catch(() => ({}))) as {
                succeeded_ids?: number[];
                requested?: number;
                failed?: { issue_id: number; reason: string }[];
                error?: string;
                message?: string;
            };
            if (!res.ok) {
                setBulkFeedback(body.error ?? body.message ?? t('ui.bulkOperationFailed', { status: res.status }));
                return;
            }
            const okCount = body.succeeded_ids?.length ?? 0;
            const failCount = body.failed?.length ?? 0;
            setBulkFeedback(
                t('search.bulk.resultSummary')
                    .replace('{ok}', String(okCount))
                    .replace('{total}', String(body.requested ?? selectedIds.length))
                    .replace('{failed}', String(failCount)),
            );
            setSelectedIds([]);
            router.reload({ only: ['results'] });
        } finally {
            setBulkBusy(false);
        }
    };

    const exportHref = (format: 'excel_csv' | 'csv' | 'json', visibleOnly = false) => {
        const params = new URLSearchParams();
        if (cql) params.set('cql', cql);
        params.set('format', format);
        if (visibleOnly) {
            const visibleCols = table
                .getVisibleLeafColumns()
                .map((col) => col.id)
                .filter((id) => id !== 'select');
            if (visibleCols.length > 0) params.set('columns', visibleCols.join(','));
        }
        return `/issues/export?${params.toString()}`;
    };

    const handleCopyLink = async () => {
        try {
            await navigator.clipboard.writeText(window.location.href);
            toast.success(t('planning.copied'));
        } catch {
            toast.error(t('listCells.clipboardFailed'));
        }
    };

    return (
        <AppShell>
            <Head title={t('search.navigator.title')} />

            <div className="mx-auto max-w-[1440px] space-y-4 px-4 py-6 sm:px-6">
                {/* Header */}
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-xl font-semibold text-[var(--text-primary)]">
                            {t('search.navigator.title')}
                        </h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('search.navigator.subtitle')}</p>
                    </div>

                    <div className="flex flex-wrap items-center gap-2 print:hidden">
                        {/* Saved Filters quick picker */}
                        {savedFilters.length > 0 && (
                            <Select
                                value={activeFilter?.id ? String(activeFilter.id) : '__none__'}
                                onValueChange={(fid) => {
                                    if (fid === '__none__') return;
                                    const f = savedFilters.find((x) => x.id === Number(fid));
                                    if (f) {
                                        setCql(f.cql);
                                        router.get('/issues', { filter: f.id, view: viewMode });
                                    }
                                }}
                            >
                                <SelectTrigger className="h-8 w-auto min-w-[160px] text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="__none__">{t('search.filters.title')}...</SelectItem>
                                    {savedFilters.map((f) => (
                                        <SelectItem key={f.id} value={String(f.id)}>
                                            {f.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}

                        <Button asChild size="sm" variant="outline" className="h-8 gap-1.5 text-xs">
                            <Link href={`/filters?${new URLSearchParams({ new: '1', cql })}`}>
                                <BookmarkPlus className="h-3.5 w-3.5" />
                                {t('search.navigator.saveFilter')}
                            </Link>
                        </Button>

                        {/* Columns picker */}
                        <div className="relative">
                            <Button
                                size="sm"
                                variant="outline"
                                onClick={() => setShowColumnsMenu((v) => !v)}
                                className="h-8 gap-1.5 text-xs"
                            >
                                <Columns className="h-3.5 w-3.5" />
                                {t('search.navigator.columns')}
                            </Button>
                            {showColumnsMenu && (
                                <div className="absolute right-0 top-full z-40 mt-1 w-52 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2 shadow-lg">
                                    {table
                                        .getAllLeafColumns()
                                        .filter((c) => c.id !== 'select')
                                        .map((col) => (
                                            <label
                                                key={col.id}
                                                className="flex cursor-pointer items-center gap-2 rounded px-2 py-1 text-xs hover:bg-[var(--bg-hover)]"
                                            >
                                                <input
                                                    type="checkbox"
                                                    checked={col.getIsVisible()}
                                                    onChange={col.getToggleVisibilityHandler()}
                                                />
                                                <span className="truncate">
                                                    {String(col.columnDef.header ?? col.id)}
                                                </span>
                                            </label>
                                        ))}
                                </div>
                            )}
                        </div>

                        {/* View mode switch */}
                        <div className="inline-flex rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-0.5">
                            <button
                                type="button"
                                onClick={() => setViewMode('list')}
                                className={`inline-flex items-center gap-1 rounded-md px-2 py-1 text-xs font-medium ${
                                    viewMode === 'list'
                                        ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                                        : 'text-[var(--text-muted)]'
                                }`}
                            >
                                <LayoutList className="h-3.5 w-3.5" />
                                {t('search.navigator.viewList')}
                            </button>
                            <button
                                type="button"
                                onClick={() => setViewMode('split')}
                                className={`inline-flex items-center gap-1 rounded-md px-2 py-1 text-xs font-medium ${
                                    viewMode === 'split'
                                        ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                                        : 'text-[var(--text-muted)]'
                                }`}
                            >
                                <PanelRight className="h-3.5 w-3.5" />
                                {t('search.navigator.viewSplit')}
                            </button>
                        </div>

                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="outline"
                                    aria-label={t('agile.board.moreActions')}
                                    title={t('agile.board.moreActions')}
                                    data-testid="navigator-more-btn"
                                    className="size-8 shrink-0"
                                >
                                    <Ellipsis className="h-4 w-4" />
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end" className="w-56 text-xs">
                                <DropdownMenuItem
                                    onSelect={() => void handleCopyLink()}
                                    data-testid="navigator-more-copy-link"
                                >
                                    <Link2 className="size-3.5 text-[var(--text-muted)]" />
                                    {t('agile.board.copyLink')}
                                </DropdownMenuItem>
                                <DropdownMenuSeparator />
                                <DropdownMenuSub>
                                    <DropdownMenuSubTrigger data-testid="navigator-more-export">
                                        <Download className="size-3.5 text-[var(--text-muted)]" />
                                        {t('issues.exportTo')}
                                    </DropdownMenuSubTrigger>
                                    <DropdownMenuSubContent className="w-56 text-xs">
                                        <DropdownMenuItem asChild>
                                            <a
                                                href={exportHref('excel_csv', true)}
                                                data-testid="navigator-export-excel-visible"
                                            >
                                                <FileSpreadsheet className="size-3.5 text-[var(--text-muted)]" />
                                                {t('views.table.exportExcelVisible')}
                                            </a>
                                        </DropdownMenuItem>
                                        <DropdownMenuItem asChild>
                                            <a href={exportHref('excel_csv')} data-testid="navigator-export-excel-all">
                                                <FileSpreadsheet className="size-3.5 text-[var(--text-muted)]" />
                                                {t('views.table.exportExcelAll')}
                                            </a>
                                        </DropdownMenuItem>
                                        <DropdownMenuItem asChild>
                                            <a href={exportHref('csv')} data-testid="navigator-export-csv-all">
                                                <Download className="size-3.5 text-[var(--text-muted)]" />
                                                {t('views.table.exportCsvAll')}
                                            </a>
                                        </DropdownMenuItem>
                                        <DropdownMenuItem asChild>
                                            <a href={exportHref('json')} data-testid="navigator-export-json">
                                                <Download className="size-3.5 text-[var(--text-muted)]" />
                                                {t('views.table.exportJson')}
                                            </a>
                                        </DropdownMenuItem>
                                    </DropdownMenuSubContent>
                                </DropdownMenuSub>
                                <DropdownMenuItem
                                    onSelect={() => window.setTimeout(() => window.print(), 0)}
                                    data-testid="navigator-more-print"
                                >
                                    <Printer className="size-3.5 text-[var(--text-muted)]" />
                                    {t('views.table.printList')}
                                </DropdownMenuItem>
                                {Boolean(canAccessAdmin) && (
                                    <>
                                        <DropdownMenuSeparator />
                                        <DropdownMenuItem asChild>
                                            <Link href="/admin/integrations?tab=sync">
                                                <FileUp className="size-3.5 text-[var(--text-muted)]" />
                                                {t('views.table.importCsv')}
                                            </Link>
                                        </DropdownMenuItem>
                                    </>
                                )}
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </div>
                </div>

                {/* CQL Search Bar */}
                <CqlSearchBar
                    value={cql}
                    onChange={setCql}
                    onSubmit={(nextCql) => navigateWithCql(nextCql, 1)}
                    metadata={metadata}
                    schema={autocompleteSchema}
                    serverError={cqlError}
                />

                {/* Status / Bulk Action Bar */}
                <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-[var(--text-muted)]">
                    <span>{t('search.navigator.totalResults').replace('{count}', String(results.total))}</span>

                    {selectedIds.length > 0 && (
                        <div className="flex items-center gap-2 rounded-lg border border-[var(--accent-fg)]/30 bg-[var(--accent-subtle)] px-3 py-1.5 text-[var(--accent-fg)]">
                            <span className="font-medium">
                                {t('search.navigator.selectedCount').replace('{count}', String(selectedIds.length))}
                            </span>
                            <Button
                                size="sm"
                                onClick={() => {
                                    setBulkFeedback(null);
                                    setBulkOpen(true);
                                }}
                                className="h-7 gap-1 text-xs"
                            >
                                <SlidersHorizontal className="h-3 w-3" />
                                {t('search.bulk.title')}
                            </Button>
                        </div>
                    )}
                </div>

                {/* Results Table / Split Container */}
                <div className={viewMode === 'split' ? 'grid grid-cols-1 gap-4 lg:grid-cols-12' : ''}>
                    <div
                        className={`max-h-[70vh] overflow-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xs ${
                            viewMode === 'split' ? 'lg:col-span-7' : ''
                        }`}
                    >
                        <table className="w-full border-collapse text-left text-xs">
                            <thead className="sticky top-0 z-10 border-b border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                                {table.getHeaderGroups().map((hg) => (
                                    <tr key={hg.id}>
                                        {hg.headers.map((header) => (
                                            <th
                                                key={header.id}
                                                onClick={header.column.getToggleSortingHandler()}
                                                className="cursor-pointer whitespace-nowrap px-3 py-2.5 font-medium select-none"
                                            >
                                                {header.isPlaceholder
                                                    ? null
                                                    : flexRender(header.column.columnDef.header, header.getContext())}
                                            </th>
                                        ))}
                                    </tr>
                                ))}
                            </thead>
                            <tbody className="divide-y divide-[var(--border-subtle)]">
                                {table.getRowModel().rows.length === 0 ? (
                                    <tr>
                                        <td colSpan={table.getVisibleLeafColumns().length} className="p-4">
                                            <EmptyState
                                                variant="issues"
                                                actionLabel={cql ? t('empty.issues.cta') : undefined}
                                                onAction={
                                                    cql
                                                        ? () => {
                                                              setCql('');
                                                              navigateWithCql('', 1);
                                                          }
                                                        : undefined
                                                }
                                                className="border-0 py-8"
                                            />
                                        </td>
                                    </tr>
                                ) : (
                                    table.getRowModel().rows.map((row) => {
                                        const isActiveSplit =
                                            viewMode === 'split' && activeSplitIssue?.id === row.original.id;
                                        return (
                                            <tr
                                                key={row.id}
                                                className={`transition-colors hover:bg-[var(--bg-hover)] ${
                                                    isActiveSplit ? 'bg-[var(--accent-subtle)]/50' : ''
                                                }`}
                                            >
                                                {row.getVisibleCells().map((cell) => (
                                                    <td
                                                        key={cell.id}
                                                        className="whitespace-nowrap px-3"
                                                        style={{ paddingBlock: 'var(--density-row-py)' }}
                                                    >
                                                        {flexRender(cell.column.columnDef.cell, cell.getContext())}
                                                    </td>
                                                ))}
                                            </tr>
                                        );
                                    })
                                )}
                            </tbody>
                        </table>

                        {/* Pagination */}
                        {results.last_page > 1 && (
                            <div className="flex items-center justify-between border-t border-[var(--border-subtle)] px-3 py-2.5 text-xs">
                                <span className="text-[var(--text-muted)]">
                                    {t('common.pageOf', {
                                        page: results.current_page,
                                        total: results.last_page,
                                        count: results.total,
                                    })}
                                </span>
                                <div className="flex items-center gap-1">
                                    <Button
                                        size="sm"
                                        variant="outline"
                                        disabled={results.current_page <= 1}
                                        onClick={() => navigateWithCql(cql, results.current_page - 1)}
                                        className="h-7 text-xs"
                                    >
                                        {t('common.previous')}
                                    </Button>
                                    <Button
                                        size="sm"
                                        variant="outline"
                                        disabled={results.current_page >= results.last_page}
                                        onClick={() => navigateWithCql(cql, results.current_page + 1)}
                                        className="h-7 text-xs"
                                    >
                                        {t('common.next')}
                                    </Button>
                                </div>
                            </div>
                        )}
                    </div>

                    {viewMode === 'split' && (
                        <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 shadow-xs lg:col-span-5">
                            {activeSplitIssue ? (
                                <div className="space-y-4">
                                    <div className="flex items-start justify-between gap-2">
                                        <div>
                                            <div className="flex items-center gap-2 text-xs text-[var(--text-muted)]">
                                                <span className="font-mono font-semibold text-[var(--accent-fg)]">
                                                    {activeSplitIssue.key}
                                                </span>
                                                <span>·</span>
                                                <span>{activeSplitIssue.project_name}</span>
                                                {activeSplitIssue.security_level_name && (
                                                    <span className="inline-flex items-center gap-1 rounded bg-amber-500/15 px-1.5 py-0.5 text-[11px] font-medium text-amber-600 dark:text-amber-400">
                                                        <Lock className="h-3 w-3" />
                                                        {activeSplitIssue.security_level_name}
                                                    </span>
                                                )}
                                            </div>
                                            <h2 className="mt-1 text-base font-semibold text-[var(--text-primary)]">
                                                {activeSplitIssue.summary}
                                            </h2>
                                        </div>
                                        <Link
                                            href={`/browse/${activeSplitIssue.key}`}
                                            className="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--border-subtle)] px-2.5 py-1 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                                        >
                                            <ExternalLink className="h-3.5 w-3.5" />
                                            {t('search.navigator.openFullIssue')}
                                        </Link>
                                    </div>

                                    {activeSplitIssue.description_text && (
                                        <p className="whitespace-pre-wrap rounded-lg bg-[var(--bg-subtle)] p-3 text-xs text-[var(--text-secondary)]">
                                            {activeSplitIssue.description_text}
                                        </p>
                                    )}

                                    <div className="grid grid-cols-2 gap-3 text-xs">
                                        <div>
                                            <div className="text-[var(--text-muted)]">{t('issues.status')}</div>
                                            <div className="mt-0.5 font-medium">
                                                {activeSplitIssue.status ? (
                                                    <StatusBadge
                                                        name={activeSplitIssue.status.name}
                                                        category={activeSplitIssue.status.category}
                                                        className="text-[10px]"
                                                    />
                                                ) : (
                                                    '—'
                                                )}
                                            </div>
                                        </div>
                                        <div>
                                            <div className="text-[var(--text-muted)]">{t('issues.priority')}</div>
                                            <div className="mt-0.5 inline-flex items-center gap-1.5 font-medium">
                                                <PriorityIcon
                                                    slug={activeSplitIssue.priority?.slug}
                                                    color={activeSplitIssue.priority?.color}
                                                    size={13}
                                                />
                                                <span>{activeSplitIssue.priority?.name}</span>
                                            </div>
                                        </div>
                                        <div>
                                            <div className="text-[var(--text-muted)]">{t('issues.assignee')}</div>
                                            <div className="mt-0.5 font-medium">
                                                {activeSplitIssue.assignee?.name ?? t('search.bulk.unassigned')}
                                            </div>
                                        </div>
                                        <div>
                                            <div className="text-[var(--text-muted)]">{t('issues.reporter')}</div>
                                            <div className="mt-0.5 font-medium">{activeSplitIssue.reporter?.name}</div>
                                        </div>
                                        <div>
                                            <div className="text-[var(--text-muted)]">{t('issues.storyPoints')}</div>
                                            <div className="mt-0.5 font-medium">
                                                {activeSplitIssue.story_points ?? '—'}
                                            </div>
                                        </div>
                                        <div>
                                            <div className="text-[var(--text-muted)]">
                                                {t('agile.reports.selectSprint')}
                                            </div>
                                            <div className="mt-0.5 font-medium">
                                                {activeSplitIssue.sprint?.name ?? '—'}
                                            </div>
                                        </div>
                                    </div>

                                    {metadata.customFields.length > 0 && (
                                        <div className="border-t border-[var(--border-subtle)] pt-3">
                                            <h3 className="mb-2 text-xs font-semibold text-[var(--text-muted)]">
                                                {t('nav.customFields')}
                                            </h3>
                                            <div className="grid grid-cols-2 gap-2 text-xs">
                                                {metadata.customFields.map((cf) => {
                                                    const val = activeSplitIssue.custom_fields?.[`cf_${cf.id}`];
                                                    if (val === undefined || val === null) return null;
                                                    return (
                                                        <div key={cf.id}>
                                                            <div className="text-[var(--text-muted)]">{cf.name}</div>
                                                            <div className="mt-0.5 font-medium">
                                                                {formatCustomFieldDisplay(cf, val, metadata.users, {
                                                                    yes: t('ui.yes'),
                                                                    no: t('ui.no'),
                                                                })}
                                                            </div>
                                                        </div>
                                                    );
                                                })}
                                            </div>
                                        </div>
                                    )}
                                </div>
                            ) : (
                                <p className="py-12 text-center text-xs text-[var(--text-muted)]">
                                    {t('search.navigator.selectIssuePrompt')}
                                </p>
                            )}
                        </div>
                    )}
                </div>
            </div>

            {/* Bulk Operations Wizard Modal */}
            <Dialog open={bulkOpen} onOpenChange={setBulkOpen}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle className="flex items-center gap-2">
                            <Sparkles className="h-4 w-4 text-[var(--accent-fg)]" />
                            {t('search.bulk.title')}
                        </DialogTitle>
                    </DialogHeader>

                    <div className="space-y-3 text-xs">
                        <p className="text-[var(--text-muted)]">
                            {t('search.bulk.subtitle').replace('{count}', String(selectedIds.length))}
                        </p>

                        <div>
                            <label className="mb-1 block font-medium">{t('search.bulk.operation')}</label>
                            <Select value={bulkOp} onValueChange={(v) => setBulkOp(v as BulkOp)}>
                                <SelectTrigger className="h-9 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="edit">{t('search.bulk.opEdit')}</SelectItem>
                                    <SelectItem value="transition">{t('search.bulk.opTransition')}</SelectItem>
                                    <SelectItem value="move">{t('search.bulk.opMove')}</SelectItem>
                                    <SelectItem value="watch">{t('search.bulk.opWatch')}</SelectItem>
                                    <SelectItem value="unwatch">{t('search.bulk.opUnwatch')}</SelectItem>
                                    <SelectItem value="delete">{t('search.bulk.opDelete')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>

                        {bulkOp === 'edit' && (
                            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                                <div>
                                    <label className="mb-1 block font-medium">{t('search.bulk.setPriority')}</label>
                                    <Select
                                        value={bulkPriorityId || '__unchanged__'}
                                        onValueChange={(v) => setBulkPriorityId(v === '__unchanged__' ? '' : v)}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__unchanged__">
                                                {t('search.bulk.leaveUnchanged')}
                                            </SelectItem>
                                            {metadata.priorities.map((p) => (
                                                <SelectItem key={p.id} value={String(p.id)}>
                                                    {p.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div>
                                    <label className="mb-1 block font-medium">{t('search.bulk.setAssignee')}</label>
                                    <Select
                                        value={bulkAssigneeId || '__unchanged__'}
                                        onValueChange={(v) => setBulkAssigneeId(v === '__unchanged__' ? '' : v)}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__unchanged__">
                                                {t('search.bulk.leaveUnchanged')}
                                            </SelectItem>
                                            <SelectItem value="__unassigned__">
                                                {t('search.bulk.unassigned')}
                                            </SelectItem>
                                            {metadata.users.map((u) => (
                                                <SelectItem key={u.id} value={String(u.id)}>
                                                    {u.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div>
                                    <label className="mb-1 block font-medium">{t('search.bulk.setStoryPoints')}</label>
                                    <Input
                                        type="number"
                                        step="any"
                                        value={bulkStoryPoints}
                                        onChange={(e) => setBulkStoryPoints(e.target.value)}
                                        placeholder={t('search.bulk.leaveUnchanged')}
                                        className="h-8 text-xs"
                                    />
                                </div>

                                <div>
                                    <label className="mb-1 block font-medium">
                                        {t('search.bulk.setSecurityLevel')}
                                    </label>
                                    <Select
                                        value={bulkSecurityId || '__unchanged__'}
                                        onValueChange={(v) => setBulkSecurityId(v === '__unchanged__' ? '' : v)}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__unchanged__">
                                                {t('search.bulk.leaveUnchanged')}
                                            </SelectItem>
                                            <SelectItem value="__clear__">
                                                {t('search.bulk.clearSecurityLevel')}
                                            </SelectItem>
                                            {metadata.securityLevels.map((lv) => (
                                                <SelectItem key={lv.id} value={String(lv.id)}>
                                                    {lv.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="sm:col-span-2">
                                    <label className="mb-1 block font-medium">{t('search.bulk.setLabels')}</label>
                                    <Input
                                        value={bulkLabels}
                                        onChange={(e) => setBulkLabels(e.target.value)}
                                        placeholder="backend, urgent"
                                        className="h-8 text-xs"
                                    />
                                </div>
                            </div>
                        )}

                        {bulkOp === 'transition' && (
                            <div className="space-y-2.5">
                                <div>
                                    <label className="mb-1 block font-medium">{t('search.bulk.targetStatus')}</label>
                                    <Select
                                        value={bulkToStatusId || '__none__'}
                                        onValueChange={(v) => setBulkToStatusId(v === '__none__' ? '' : v)}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__none__">{t('common.selectPlaceholder')}</SelectItem>
                                            {metadata.statuses.map((s) => (
                                                <SelectItem key={s.id} value={String(s.id)}>
                                                    {s.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div>
                                    <label className="mb-1 block font-medium">{t('search.bulk.setResolution')}</label>
                                    <Select
                                        value={bulkResolutionId || '__none__'}
                                        onValueChange={(v) => setBulkResolutionId(v === '__none__' ? '' : v)}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__none__">{t('common.none')}</SelectItem>
                                            {metadata.resolutions.map((r) => (
                                                <SelectItem key={r.id} value={String(r.id)}>
                                                    {r.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>
                        )}

                        {bulkOp === 'move' && (
                            <div className="space-y-2.5">
                                <div>
                                    <label className="mb-1 block font-medium">{t('search.bulk.targetProject')}</label>
                                    <Select
                                        value={bulkTargetProjectId || '__none__'}
                                        onValueChange={(v) => setBulkTargetProjectId(v === '__none__' ? '' : v)}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__none__">{t('ui.selectProject')}</SelectItem>
                                            {metadata.projects.map((p) => (
                                                <SelectItem key={p.id} value={String(p.id)}>
                                                    {p.key} — {p.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div>
                                    <label className="mb-1 block font-medium">{t('search.bulk.targetIssueType')}</label>
                                    <Select
                                        value={bulkTargetTypeId || '__unchanged__'}
                                        onValueChange={(v) => setBulkTargetTypeId(v === '__unchanged__' ? '' : v)}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__unchanged__">
                                                {t('search.bulk.leaveUnchanged')}
                                            </SelectItem>
                                            {metadata.issueTypes.map((it) => (
                                                <SelectItem key={it.id} value={String(it.id)}>
                                                    {it.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                {distinctSelectedStatuses.length > 0 && (
                                    <div className="space-y-1.5 rounded-lg bg-[var(--bg-subtle)] p-2.5">
                                        <div className="font-medium">{t('search.bulk.statusMapping')}</div>
                                        {distinctSelectedStatuses.map((src) => (
                                            <div key={src.id} className="flex items-center justify-between gap-2">
                                                <span className="truncate">{src.name} →</span>
                                                <Select
                                                    value={bulkStatusMap[src.id] || '__unchanged__'}
                                                    onValueChange={(v) =>
                                                        setBulkStatusMap((prev) => ({
                                                            ...prev,
                                                            [src.id]: v === '__unchanged__' ? '' : v,
                                                        }))
                                                    }
                                                >
                                                    <SelectTrigger className="h-7 w-44 text-xs">
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value="__unchanged__">
                                                            {t('search.bulk.leaveUnchanged')}
                                                        </SelectItem>
                                                        {metadata.statuses.map((st) => (
                                                            <SelectItem key={st.id} value={String(st.id)}>
                                                                {st.name}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            </div>
                                        ))}
                                    </div>
                                )}
                            </div>
                        )}

                        {bulkOp === 'delete' && (
                            <p className="rounded-lg bg-rose-500/10 p-2.5 text-rose-600 dark:text-rose-400">
                                {t('search.bulk.deleteConfirm')}
                            </p>
                        )}

                        {bulkFeedback && (
                            <p className="rounded-lg bg-[var(--bg-subtle)] p-2.5 font-medium text-[var(--text-primary)]">
                                {bulkFeedback}
                            </p>
                        )}

                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setBulkOpen(false)}>
                                {t('common.close')}
                            </Button>
                            <Button
                                size="sm"
                                variant={bulkOp === 'delete' ? 'destructive' : 'default'}
                                disabled={bulkBusy || (bulkOp === 'move' && !bulkTargetProjectId)}
                                onClick={handleExecuteBulk}
                            >
                                {bulkBusy ? t('search.bulk.running') : t('search.bulk.runAction')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </AppShell>
    );
}
