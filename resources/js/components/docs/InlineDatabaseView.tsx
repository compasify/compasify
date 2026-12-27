import { Link, router } from '@inertiajs/react';
import { echoIsConfigured, useEcho } from '@laravel/echo-react';
import { Database, FilePlus2, FileText, Lock, Plus, Trash2 } from 'lucide-react';
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { formatCellString, relationTitles } from '@/components/docs/DatabaseCell';
import { AddColumnButton, COLUMN_ICONS, ColumnHeader, type SaveColumns } from '@/components/docs/DatabaseColumnForms';
import { ColumnsButton, FilterButton, SortButton } from '@/components/docs/DatabaseFilters';
import { DatabaseBoard, DatabaseCalendar, DatabaseGallery, DatabaseTimeline } from '@/components/docs/DatabaseLayouts';
import { DatabaseStart } from '@/components/docs/DatabaseStart';
import { DatabaseTable, type RowsRequest } from '@/components/docs/DatabaseTable';
import { DatabaseViewTabs, GROUPED_LAYOUTS } from '@/components/docs/DatabaseViewTabs';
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
import { Button } from '@/components/ui/button';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { DatabaseCalculation } from '@/lib/databaseCalculations';
import { hasOptions, newColumnId, titleColumn } from '@/lib/databaseColumns';
import type { DatabaseTemplate } from '@/lib/databaseTemplates';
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

export type DatabaseViewLayout = 'table' | 'board' | 'calendar' | 'gallery' | 'timeline';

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
    project_key: string;
    source_page_id: number | null;
    title: string;
    /** The table is a page of its own and goes by that page's title. */
    is_page?: boolean;
    description: string | null;
    columns_schema: DatabaseColumnDef[];
}

export interface PageDatabaseViewDto {
    id: number;
    database_id: number;
    page_id: number | null;
    name: string;
    layout: DatabaseViewLayout;
    group_by_column_id: string | null;
    filters: DatabaseViewFilter[];
    sorts: DatabaseViewSort[];
    visible_column_ids: string[];
    calculations?: Record<string, DatabaseCalculation>;
    frozen_column_id?: string | null;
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

/** A question asked before something that cannot be undone. */
interface Confirmation {
    title: string;
    description: string;
    action: string;
    run: () => Promise<unknown>;
}

export function InlineDatabaseView({
    databaseId,
    viewId = null,
    isEditable = false,
    asPage = false,
    onViewChange,
    headerActions,
}: {
    databaseId: number;
    viewId?: number | null;
    isEditable?: boolean;
    /** The table is the whole page: it uses the page's title and has no frame of its own. */
    asPage?: boolean;
    onViewChange?: (nextViewId: number) => void;
    headerActions?: ReactNode;
}) {
    const { t } = useTranslation();
    const [data, setData] = useState<PageDatabasePayload | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [shownViewId, setShownViewId] = useState(viewId);
    const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
    const [filterOpen, setFilterOpen] = useState(false);
    const [filterColumn, setFilterColumn] = useState('');
    const [expandingRowId, setExpandingRowId] = useState<number | null>(null);
    const [starting, setStarting] = useState(false);
    const [newRowId, setNewRowId] = useState<number | null>(null);
    const latest = useRef(0);

    useEffect(() => setShownViewId(viewId), [viewId]);

    const refresh = useCallback(async () => {
        const request = ++latest.current;
        const qs = shownViewId ? `?view_id=${shownViewId}` : '';
        const res = await docsRequest<PageDatabasePayload>('GET', `/docs/databases/${databaseId}${qs}`);
        // A slower answer to an earlier request must not replace a newer one.
        if (request !== latest.current) return;
        if (res.ok && res.data) {
            setData(res.data);
            setError(null);
        } else {
            setError(res.message ?? t('docs.database.loadFailed'));
        }
    }, [databaseId, shownViewId, t]);

    useEffect(() => {
        void refresh();
        const refreshVisible = () => {
            if (!document.hidden) void refresh();
        };
        const timer = window.setInterval(refreshVisible, 30_000);
        window.addEventListener('focus', refreshVisible);
        return () => {
            window.clearInterval(timer);
            window.removeEventListener('focus', refreshVisible);
        };
    }, [refresh]);

    /** Sends a change and reloads; says what went wrong when it is refused. */
    const change = async <T,>(method: 'POST' | 'PATCH' | 'DELETE', url: string, body?: unknown): Promise<T | null> => {
        const res = await docsRequest<T>(method, url, body);
        if (!res.ok) toast.error(res.message ?? t('docs.errors.generic'));
        // A refused change reloads too, so the cell goes back to what is saved.
        await refresh();
        return res.ok ? (res.data ?? ({} as T)) : null;
    };

    const canEdit = Boolean(isEditable && data?.can_edit);
    const columns = useMemo(() => data?.database.columns_schema ?? [], [data]);
    const visibleColumns = useMemo(() => {
        const visible = new Set(data?.view.visible_column_ids ?? []);
        const filtered = columns.filter((c) => visible.has(c.id));
        return filtered.length > 0 ? filtered : columns;
    }, [columns, data]);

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
    if (!data) {
        return (
            <div
                data-testid="inline-database-loading"
                className="my-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4 text-xs text-[var(--text-muted)]"
            >
                {t('common.loading')}
            </div>
        );
    }

    const { database, view, rows } = data;
    const sort = view.sorts?.[0];
    const nameColumn = titleColumn(columns);

    // The column a board, calendar or timeline runs along; a timeline ends on the next date column.
    const grouped = GROUPED_LAYOUTS[view.layout];
    const groupChoices = grouped ? columns.filter((c) => grouped.types.includes(c.type)) : [];
    const groupColumn = groupChoices.find((c) => c.id === view.group_by_column_id) ?? groupChoices[0] ?? null;
    const endColumn = groupColumn ? (groupChoices[groupChoices.indexOf(groupColumn) + 1] ?? null) : null;

    const selectView = (id: number) => {
        setShownViewId(id);
        onViewChange?.(id);
    };
    const patchView = (patch: Partial<PageDatabaseViewDto>) =>
        void change('PATCH', `/docs/database-views/${view.id}`, patch);
    const setSort = (next: DatabaseViewSort | null) => patchView({ sorts: next ? [next] : [] });
    const calculations = view.calculations ?? {};
    const setCalculation = (columnId: string, kind: DatabaseCalculation | null) => {
        const { [columnId]: _, ...others } = calculations;
        patchView({ calculations: kind ? { ...others, [columnId]: kind } : others });
    };
    const saveColumns: SaveColumns = async (next, renames, copies) =>
        (await change('PATCH', `/docs/databases/${database.id}`, {
            columns_schema: next,
            ...(renames ? { option_renames: renames } : {}),
            ...(copies ? { column_copies: copies } : {}),
        })) !== null;
    const addView = async (layout: DatabaseViewLayout, name: string) => {
        const created = await change<{ view: PageDatabaseViewDto }>('POST', `/docs/databases/${database.id}/views`, {
            name,
            layout,
            visible_column_ids: [],
        });
        if (created) selectView(created.view.id);
    };
    const addRow = async (cells: Record<string, unknown> = {}) => {
        const res = await docsRequest<{ row: PageDatabaseRowDto }>('POST', `/docs/databases/${database.id}/rows`, {
            cells,
        });
        // Named before the row is drawn, so its first cell takes the cursor as it appears.
        if (res.ok && res.data) setNewRowId(res.data.row.id);
        else toast.error(res.message ?? t('docs.errors.generic'));
        await refresh();
    };
    const updateCell = (rowId: number, columnId: string, value: unknown) =>
        void change('PATCH', `/docs/database-rows/${rowId}`, { cells: { [columnId]: value === '' ? null : value } });

    const startFrom = async (template: DatabaseTemplate) => {
        setStarting(true);
        const text = (path: string) => t(`docs.database.templates.${path}` as TranslationKey);
        const saved = await docsRequest('PATCH', `/docs/databases/${database.id}`, {
            columns_schema: template.columns.map((column) => ({
                id: column.id,
                type: column.type,
                name: text(`columns.${column.id}`),
                ...(column.options ? { options: column.options.map((option) => text(`options.${option}`)) } : {}),
            })),
        });
        if (saved.ok) {
            for (const extra of template.views) {
                await docsRequest('POST', `/docs/databases/${database.id}/views`, {
                    name: text(`views.${template.key}`),
                    layout: extra.layout,
                    group_by_column_id: extra.groupBy,
                    visible_column_ids: [],
                });
            }
            // One empty row to type into right away.
            await addRow();
        } else {
            toast.error(saved.message ?? t('docs.errors.generic'));
        }
        setStarting(false);
    };

    const openRowPage = async (row: PageDatabaseRowDto) => {
        setExpandingRowId(row.id);
        const res = await docsRequest<{ url: string }>('POST', `/docs/database-rows/${row.id}/expand`, {});
        setExpandingRowId(null);
        if (res.ok && res.data) router.visit(res.data.url);
        else toast.error(res.message ?? t('docs.errors.generic'));
    };

    const askDelete = (title: string, description: string, run: () => Promise<unknown>) =>
        setConfirmation({ title, description, action: t('common.delete'), run });
    const deleteView = (target: PageDatabaseViewDto) =>
        askDelete(t('docs.database.deleteViewTitle'), t('docs.database.deleteViewDesc'), async () => {
            if (!(await change('DELETE', `/docs/database-views/${target.id}`))) return;
            const next = data.views.find((v) => v.id !== target.id);
            if (next) selectView(next.id);
        });
    const deleteColumn = (column: DatabaseColumnDef) =>
        askDelete(
            t('docs.database.deleteColumnTitle', { name: column.name }),
            t('docs.database.deleteColumnDesc'),
            () => saveColumns(columns.filter((c) => c.id !== column.id)),
        );

    const changeRows = async (request: RowsRequest) => {
        const url = `/docs/databases/${database.id}/rows/batch`;
        const res = await docsRequest<{ created_ids: number[] }>('POST', url, request);
        // As with a row added at the end, a new row is named before it is drawn.
        if (!res.ok) toast.error(res.message ?? t('docs.errors.generic'));
        else if (request.action === 'insert') setNewRowId(res.data?.created_ids[0] ?? null);
        await refresh();
    };
    const deleteRows = (ids: number[]) =>
        askDelete(
            ids.length === 1
                ? t('docs.database.deleteRowTitle')
                : t('docs.database.deleteRowsTitle', { count: String(ids.length) }),
            ids.length === 1 ? t('docs.database.deleteRowDesc') : t('docs.database.deleteRowsDesc'),
            () => changeRows({ action: 'delete', row_ids: ids }),
        );
    const clearRows = (ids: number[]) =>
        setConfirmation({
            title: t('docs.database.clearRowsTitle', { count: String(ids.length) }),
            description: t('docs.database.clearRowsDesc'),
            action: t('docs.database.clearRows'),
            run: () => changeRows({ action: 'clear', row_ids: ids }),
        });
    const clearColumn = (column: DatabaseColumnDef) =>
        setConfirmation({
            title: t('docs.database.clearColumnTitle', { name: column.name }),
            description: t('docs.database.clearColumnDesc'),
            action: t('docs.database.clearColumn'),
            run: () =>
                change('POST', `/docs/databases/${database.id}/rows/batch`, { action: 'clear', column_id: column.id }),
        });

    const duplicateColumn = (column: DatabaseColumnDef) => {
        const name = t('docs.database.copyOf', { name: column.name }).slice(0, 80);
        const copy = { ...column, id: newColumnId(name), name };
        const at = columns.indexOf(column) + 1;
        void saveColumns([...columns.slice(0, at), copy, ...columns.slice(at)], undefined, { [copy.id]: column.id });
    };
    const changeColumnType = (column: DatabaseColumnDef, type: DatabaseColumnType) => {
        const keepsOptions = hasOptions(type) && hasOptions(column.type);
        const run = () =>
            saveColumns(
                columns.map((c) =>
                    c.id === column.id
                        ? { id: c.id, name: c.name, width: c.width, type, options: keepsOptions ? c.options : [] }
                        : c,
                ),
            );
        // Text takes every value as it reads, and the two kinds of option lists hold the same values.
        if (type === 'text' || keepsOptions) void run();
        else
            setConfirmation({
                title: t('docs.database.changeTypeTitle', {
                    name: column.name,
                    type: t(`docs.database.type_${type}`),
                }),
                description: t('docs.database.changeTypeDesc'),
                action: t('docs.database.changeType'),
                run,
            });
    };

    const cellLabel = (column: DatabaseColumnDef, value: unknown): string => {
        if (column.type === 'person') return data.person_users[String(value)]?.name ?? '';
        if (column.type === 'checkbox') return value ? '✓' : '';
        if (column.type === 'relation') return relationTitles(data.relations?.[column.id], value).join(', ');
        return formatCellString(value);
    };
    const rowTitle = (row: PageDatabaseRowDto) => {
        const text = (nameColumn && cellLabel(nameColumn, row.cells?.[nameColumn.id])) || t('docs.database.unnamedRow');
        return row.linked_page_id ? (
            <Link href={`/docs/${row.linked_page_id}`} className="hover:underline">
                {text}
            </Link>
        ) : (
            text
        );
    };

    const context = {
        projectKey: database.project_key,
        databaseId: database.id,
        columns,
        relations: data.relations ?? {},
    };
    const pageButton = (row: PageDatabaseRowDto) =>
        row.linked_page_id ? (
            <Button asChild variant="ghost" size="icon" className="h-7 w-7 text-[var(--accent-fg)]">
                <Link
                    href={`/docs/${row.linked_page_id}`}
                    aria-label={t('docs.database.openSubpage')}
                    title={t('docs.database.openSubpage')}
                >
                    <FileText className="h-3.5 w-3.5" />
                </Link>
            </Button>
        ) : canEdit ? (
            <Button
                type="button"
                variant="ghost"
                size="icon"
                className="h-7 w-7 text-[var(--text-muted)]"
                disabled={expandingRowId === row.id}
                onClick={() => void openRowPage(row)}
                aria-label={t('docs.database.expandToPage')}
                title={t('docs.database.expandToPage')}
            >
                <FilePlus2 className="h-3.5 w-3.5" />
            </Button>
        ) : null;

    const addRowButton = (
        <button
            type="button"
            className="flex h-9 w-full cursor-pointer items-center px-3 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
            onClick={() => void addRow()}
            data-testid="database-add-row"
        >
            <span className="sticky left-3 flex items-center gap-1.5">
                <Plus className="h-3.5 w-3.5" />
                {t('docs.database.addRow')}
            </span>
        </button>
    );

    return (
        <div
            data-testid={`inline-database-${database.id}`}
            className={`rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] ${asPage ? '' : 'my-3'}`}
        >
            {typeof window !== 'undefined' && echoIsConfigured() && database.space_id > 0 && (
                <DatabaseEchoSubscriber
                    spaceId={database.space_id}
                    databaseId={database.id}
                    onRefresh={() => void refresh()}
                />
            )}

            {!asPage && (
                <div className="flex items-center gap-2 px-3 pt-2">
                    <Database className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                    <div className="min-w-0 flex-1 truncate text-sm font-semibold text-[var(--text-primary)]">
                        {database.is_page && database.source_page_id ? (
                            <Link href={`/docs/${database.source_page_id}`} className="hover:underline">
                                {database.title}
                            </Link>
                        ) : canEdit ? (
                            <input
                                key={database.title}
                                defaultValue={database.title}
                                aria-label={t('docs.database.titlePlaceholder')}
                                className="w-full rounded bg-transparent px-1 outline-none hover:bg-[var(--bg-hover)] focus:bg-[var(--bg-canvas)] focus:ring-2 focus:ring-[var(--focus-ring)]"
                                onKeyDown={(e) => {
                                    if (e.key === 'Enter' && !e.nativeEvent.isComposing) e.currentTarget.blur();
                                }}
                                onBlur={(e) => {
                                    const title = e.target.value.trim();
                                    if (!title) e.target.value = database.title;
                                    else if (title !== database.title) {
                                        void change('PATCH', `/docs/databases/${database.id}`, { title });
                                    }
                                }}
                            />
                        ) : (
                            database.title
                        )}
                    </div>
                    {headerActions}
                </div>
            )}

            {columns.length === 0 ? (
                canEdit ? (
                    <DatabaseStart busy={starting} onPick={(template) => void startFrom(template)} />
                ) : (
                    <p className="p-4 text-xs text-[var(--text-muted)]">{t('docs.database.emptyRows')}</p>
                )
            ) : (
                <>
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-2 py-1.5">
                        <DatabaseViewTabs
                            views={data.views}
                            active={view}
                            columns={columns}
                            groupColumn={groupColumn}
                            canEdit={canEdit}
                            onSelect={selectView}
                            onAdd={(layout, name) => void addView(layout, name)}
                            onPatch={patchView}
                            onDelete={deleteView}
                        />
                        {canEdit && (
                            <div className="ml-auto flex items-center gap-1">
                                <FilterButton
                                    view={view}
                                    columns={columns}
                                    personUsers={data.person_users}
                                    open={filterOpen}
                                    onOpenChange={setFilterOpen}
                                    columnId={filterColumn}
                                    onColumnChange={setFilterColumn}
                                    onPatch={patchView}
                                />
                                <SortButton sort={sort} columns={columns} onSort={setSort} />
                                <ColumnsButton
                                    columns={columns}
                                    visible={visibleColumns}
                                    onChange={(ids) => patchView({ visible_column_ids: ids })}
                                />
                            </div>
                        )}
                    </div>

                    {view.layout === 'calendar' ? (
                        <DatabaseCalendar
                            rows={rows}
                            title={rowTitle}
                            dateColumn={groupColumn}
                            onAdd={
                                canEdit && groupColumn ? (date) => void addRow({ [groupColumn.id]: date }) : undefined
                            }
                        />
                    ) : view.layout === 'timeline' ? (
                        <DatabaseTimeline
                            rows={rows}
                            title={rowTitle}
                            startColumn={groupColumn}
                            endColumn={endColumn}
                        />
                    ) : view.layout === 'gallery' ? (
                        <DatabaseGallery
                            rows={rows}
                            title={rowTitle}
                            columns={visibleColumns}
                            cellLabel={cellLabel}
                            actions={pageButton}
                        />
                    ) : view.layout === 'board' ? (
                        <DatabaseBoard
                            rows={rows}
                            title={rowTitle}
                            columns={visibleColumns}
                            groupColumn={groupColumn}
                            cellLabel={cellLabel}
                            actions={pageButton}
                            onMove={
                                canEdit && groupColumn
                                    ? (rowId, value) => updateCell(rowId, groupColumn.id, value)
                                    : undefined
                            }
                            onAdd={
                                canEdit && groupColumn
                                    ? (value) => void addRow(value ? { [groupColumn.id]: value } : {})
                                    : undefined
                            }
                        />
                    ) : (
                        <DatabaseTable
                            key={view.id}
                            data={data}
                            columns={visibleColumns}
                            nameColumnId={nameColumn?.id}
                            newRowId={newRowId}
                            canEdit={canEdit}
                            renderHeader={(col) => {
                                if (!canEdit) {
                                    const Icon = COLUMN_ICONS[col.type];
                                    return (
                                        <span className="flex h-9 items-center gap-1.5 px-2.5">
                                            <Icon className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                            <span className="truncate">{col.name}</span>
                                        </span>
                                    );
                                }
                                const frozen = view.frozen_column_id === col.id;
                                return (
                                    <ColumnHeader
                                        column={col}
                                        context={context}
                                        sort={sort?.column_id === col.id ? sort : undefined}
                                        calculation={calculations[col.id]}
                                        frozen={frozen}
                                        canHide={visibleColumns.length > 1}
                                        onSave={saveColumns}
                                        onSort={(direction) =>
                                            setSort(direction ? { column_id: col.id, direction } : null)
                                        }
                                        onFilter={() => {
                                            setFilterColumn(col.id);
                                            setFilterOpen(true);
                                        }}
                                        onHide={() =>
                                            patchView({
                                                visible_column_ids: visibleColumns
                                                    .filter((c) => c.id !== col.id)
                                                    .map((c) => c.id),
                                            })
                                        }
                                        onCalculate={(kind) => setCalculation(col.id, kind)}
                                        onFreeze={() => patchView({ frozen_column_id: frozen ? null : col.id })}
                                        onChangeType={(type) => changeColumnType(col, type)}
                                        onDuplicate={() => duplicateColumn(col)}
                                        onClear={() => clearColumn(col)}
                                        onDelete={() => deleteColumn(col)}
                                    />
                                );
                            }}
                            renderActions={(row) => (
                                <>
                                    {pageButton(row)}
                                    {canEdit && (
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon"
                                            className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                            onClick={() => deleteRows([row.id])}
                                            aria-label={t('docs.database.deleteRow')}
                                            title={t('docs.database.deleteRow')}
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                        </Button>
                                    )}
                                </>
                            )}
                            addColumn={
                                canEdit ? (
                                    <AddColumnButton context={context} onSave={saveColumns} />
                                ) : (
                                    <span className="sr-only">{t('common.actions')}</span>
                                )
                            }
                            addRow={canEdit ? addRowButton : null}
                            onCellChange={updateCell}
                            onCalculation={setCalculation}
                            onRows={(request) => void changeRows(request)}
                            onDeleteRows={deleteRows}
                            onClearRows={clearRows}
                            onOpenRow={(row) =>
                                row.linked_page_id ? router.visit(`/docs/${row.linked_page_id}`) : void openRowPage(row)
                            }
                        />
                    )}

                    {canEdit && view.layout !== 'board' && view.layout !== 'table' && (
                        <div className="border-t border-[var(--border-subtle)]">{addRowButton}</div>
                    )}
                </>
            )}

            <AlertDialog open={confirmation !== null} onOpenChange={(open) => !open && setConfirmation(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{confirmation?.title}</AlertDialogTitle>
                        <AlertDialogDescription>{confirmation?.description}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void confirmation?.run()}>
                            {confirmation?.action}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}
