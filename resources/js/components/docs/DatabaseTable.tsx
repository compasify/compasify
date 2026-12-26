import { GripVertical } from 'lucide-react';
import {
    type CSSProperties,
    type DragEvent,
    type ReactNode,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
} from 'react';
import { toast } from 'sonner';
import { DatabaseCalculationCell } from '@/components/docs/DatabaseCalculationCell';
import { DatabaseCellEditor } from '@/components/docs/DatabaseCell';
import { DatabaseRowBar } from '@/components/docs/DatabaseRowBar';
import { Checkbox } from '@/components/ui/checkbox';
import { useTranslation } from '@/i18n';
import type { DatabaseCalculation } from '@/lib/databaseCalculations';
import type {
    DatabaseColumnDef,
    DatabaseColumnType,
    PageDatabasePayload,
    PageDatabaseRowDto,
} from './InlineDatabaseView';

/** Narrowest useful width of a column, in pixels, when it has none of its own. */
const MIN_WIDTHS: Partial<Record<DatabaseColumnType, number>> = {
    text: 150,
    issue_link: 220,
    person: 150,
    checkbox: 90,
};

/** Row drags carry their own type, so the page editor around a table never takes one for dropped text. */
export const ROW_DRAG_TYPE = 'application/x-compasify-row';

/** Frozen columns may take this much of the table's width; more would leave nothing to scroll. */
const MAX_FROZEN_SHARE = 0.7;

const CELL = 'border-0! border-b! border-[var(--border-subtle)]';
const COLUMN_CELL = `${CELL} border-r!`;

export type RowsRequest =
    | { action: 'insert'; anchor_id: number; place: 'before' | 'after' }
    | { action: 'move'; row_ids: number[]; anchor_id: number; place: 'before' | 'after' }
    | { action: 'duplicate' | 'clear' | 'delete'; row_ids: number[] };

/** How far each frozen cell sits from the left: the number column first, then the columns up to the frozen one. */
function useFrozenOffsets(frozen: number) {
    const headRef = useRef<HTMLTableRowElement>(null);
    const [offsets, setOffsets] = useState<number[]>([]);
    useLayoutEffect(() => {
        const head = headRef.current;
        const area = head?.closest<HTMLElement>('[data-table-scroll]');
        if (!head || !area || frozen === 0) {
            setOffsets([]);
            return;
        }
        const cells = Array.from(head.children).slice(0, frozen);
        const measure = () => {
            let left = 0;
            const next = cells.map((cell) => {
                const at = left;
                left += cell.getBoundingClientRect().width;
                return at;
            });
            const fits = left <= area.clientWidth * MAX_FROZEN_SHARE;
            setOffsets((old) => {
                const shown = fits ? next : [];
                return old.length === shown.length && old.every((x, i) => x === shown[i]) ? old : shown;
            });
        };
        measure();
        const observer = new ResizeObserver(measure);
        cells.forEach((cell) => observer.observe(cell));
        observer.observe(area);
        return () => observer.disconnect();
    }, [frozen]);
    return { headRef, offsets };
}

export function DatabaseTable({
    data,
    columns,
    nameColumnId,
    newRowId,
    canEdit,
    renderHeader,
    renderActions,
    addColumn,
    addRow,
    onCellChange,
    onCalculation,
    onRows,
    onDeleteRows,
    onClearRows,
    onOpenRow,
}: {
    data: PageDatabasePayload;
    columns: DatabaseColumnDef[];
    nameColumnId: string | undefined;
    newRowId: number | null;
    canEdit: boolean;
    renderHeader: (column: DatabaseColumnDef) => ReactNode;
    renderActions: (row: PageDatabaseRowDto) => ReactNode;
    addColumn: ReactNode;
    addRow: ReactNode;
    onCellChange: (rowId: number, columnId: string, value: unknown) => void;
    onCalculation: (columnId: string, kind: DatabaseCalculation | null) => void;
    onRows: (request: RowsRequest) => void;
    onDeleteRows: (ids: number[]) => void;
    onClearRows: (ids: number[]) => void;
    onOpenRow: (row: PageDatabaseRowDto) => void;
}) {
    const { t } = useTranslation();
    const { rows, view } = data;
    const calculations = view.calculations ?? {};
    const sorted = (view.sorts?.length ?? 0) > 0;
    const [ticked, setTicked] = useState<ReadonlySet<number>>(new Set());
    const [dragged, setDragged] = useState<number[]>([]);
    const [drop, setDrop] = useState<{ id: number; place: 'before' | 'after' } | null>(null);
    const [linkedRow, setLinkedRow] = useState<number | null>(null);
    const bodyRef = useRef<HTMLTableSectionElement>(null);

    // Rows that went away or are filtered out are no longer chosen; the rest stay in the order shown.
    const chosen = canEdit ? rows.filter((row) => ticked.has(row.id)) : [];
    const chosenIds = chosen.map((row) => row.id);
    const allChosen = rows.length > 0 && chosen.length === rows.length;

    const frozenIndex = columns.findIndex((c) => c.id === view.frozen_column_id);
    const { headRef, offsets } = useFrozenOffsets(frozenIndex < 0 ? 0 : frozenIndex + 2);
    const stick = (index: number): { className: string; style?: CSSProperties } => {
        if (index >= offsets.length) return { className: '' };
        const edge = index === offsets.length - 1 ? 'shadow-[2px_0_0_var(--border-default)]' : '';
        return { className: `sticky! z-[2] ${edge}`, style: { left: offsets[index] } };
    };

    // A copied link names its row: bring it into view and mark it.
    useEffect(() => {
        const id = Number(new URLSearchParams(window.location.search).get('row'));
        const target = id ? bodyRef.current?.querySelector(`[data-row-id="${id}"]`) : null;
        if (!target) return;
        setLinkedRow(id);
        target.scrollIntoView({ block: 'center' });
    }, []);

    const toggle = (id: number) =>
        setTicked((old) => {
            const next = new Set(old);
            if (!next.delete(id)) next.add(id);
            return next;
        });

    const startDrag = (e: DragEvent<HTMLElement>, id: number) => {
        e.stopPropagation();
        const ids = chosenIds.includes(id) ? chosenIds : [id];
        e.dataTransfer.effectAllowed = 'move';
        // Firefox starts no drag without data.
        e.dataTransfer.setData(ROW_DRAG_TYPE, String(id));
        const line = e.currentTarget.closest('tr');
        if (line) e.dataTransfer.setDragImage(line, 12, 12);
        setDragged(ids);
    };
    const dragOver = (e: DragEvent<HTMLTableRowElement>, id: number) => {
        if (dragged.length === 0) return;
        e.preventDefault();
        e.stopPropagation();
        const box = e.currentTarget.getBoundingClientRect();
        const place = e.clientY < box.top + box.height / 2 ? 'before' : 'after';
        if (drop?.id !== id || drop.place !== place) setDrop({ id, place });
    };
    const endDrag = () => {
        setDragged([]);
        setDrop(null);
    };
    const dropRows = (e: DragEvent<HTMLTableRowElement>) => {
        if (dragged.length === 0) return;
        e.preventDefault();
        e.stopPropagation();
        if (drop && !dragged.includes(drop.id)) {
            onRows({ action: 'move', row_ids: dragged, anchor_id: drop.id, place: drop.place });
        }
        endDrag();
    };

    const moveToEdge = (to: 'top' | 'bottom') => {
        const others = rows.filter((row) => !ticked.has(row.id));
        const anchor = to === 'top' ? others[0] : others[others.length - 1];
        if (!anchor) return;
        const place = to === 'top' ? 'before' : 'after';
        onRows({ action: 'move', row_ids: chosenIds, anchor_id: anchor.id, place });
    };

    const copyLink = async (id: number) => {
        const url = new URL(window.location.pathname, window.location.origin);
        url.searchParams.set('row', String(id));
        try {
            await navigator.clipboard.writeText(url.toString());
            toast.success(t('docs.share.linkCopied'));
        } catch {
            toast.error(t('docs.errors.generic'));
        }
    };

    const width = columns.length + 2;
    const number = stick(0);

    return (
        <>
            {/* The strip above the headings gives their handles room; without it the scroll area cuts them off. */}
            <div className="-mt-2 overflow-x-auto pt-2" data-testid="inline-database-table" data-table-scroll>
                <table className="m-0! w-full border-separate! border-spacing-0 text-xs!">
                    <thead>
                        <tr
                            ref={headRef}
                            className="text-left text-xs font-semibold text-[var(--text-secondary)] [&>th]:bg-[var(--bg-subtle)]!"
                        >
                            <th
                                className={`${COLUMN_CELL} w-14 min-w-14 p-0! ${number.className}`}
                                style={number.style}
                            >
                                {canEdit && rows.length > 0 ? (
                                    <label className="flex h-9 cursor-pointer items-center justify-end pr-3">
                                        <Checkbox
                                            checked={allChosen ? true : chosen.length > 0 ? 'indeterminate' : false}
                                            onCheckedChange={() =>
                                                setTicked(allChosen ? new Set() : new Set(rows.map((row) => row.id)))
                                            }
                                            aria-label={t('docs.database.selectAllRows')}
                                        />
                                    </label>
                                ) : (
                                    <span className="sr-only">{t('docs.database.rowNumber')}</span>
                                )}
                            </th>
                            {columns.map((col, index) => {
                                const { className, style } = stick(index + 1);
                                return (
                                    <th
                                        key={col.id}
                                        style={{ minWidth: col.width ?? MIN_WIDTHS[col.type] ?? 140, ...style }}
                                        className={`${COLUMN_CELL} p-0! ${className}`}
                                    >
                                        {renderHeader(col)}
                                    </th>
                                );
                            })}
                            <th className={`${CELL} w-20 px-2! py-0! text-left`}>{addColumn}</th>
                        </tr>
                    </thead>
                    <tbody ref={bodyRef}>
                        {rows.length === 0 && (
                            <tr>
                                <td
                                    colSpan={width}
                                    className={`${CELL} px-3! py-4! text-center text-xs text-[var(--text-muted)]`}
                                >
                                    {t(
                                        view.filters?.length
                                            ? 'docs.database.noMatchingRows'
                                            : 'docs.database.emptyRows',
                                    )}
                                </td>
                            </tr>
                        )}
                        {rows.map((row, rowIndex) => {
                            const isChosen = canEdit && ticked.has(row.id);
                            const fill =
                                isChosen || linkedRow === row.id
                                    ? '[&>td]:bg-[var(--accent-subtle)]'
                                    : '[&>td]:bg-[var(--bg-canvas)] hover:[&>td]:bg-[var(--bg-hover)]';
                            const line =
                                drop?.id !== row.id || dragged.includes(row.id)
                                    ? ''
                                    : drop.place === 'before'
                                      ? '[&>td]:shadow-[inset_0_2px_0_var(--accent-primary)]'
                                      : '[&>td]:shadow-[inset_0_-2px_0_var(--accent-primary)]';
                            return (
                                <tr
                                    key={row.id}
                                    data-row-id={row.id}
                                    aria-selected={isChosen || undefined}
                                    onDragOver={(e) => dragOver(e, row.id)}
                                    onDrop={dropRows}
                                    className={`group/row ${fill} ${line} ${dragged.includes(row.id) ? 'opacity-50' : ''}`}
                                >
                                    <td
                                        className={`${COLUMN_CELL} p-0! align-middle! ${number.className}`}
                                        style={number.style}
                                    >
                                        <div className="relative flex h-9 w-14 items-center justify-end pr-3 text-[var(--text-muted)] tabular-nums">
                                            {canEdit && !sorted && (
                                                <span
                                                    draggable
                                                    onDragStart={(e) => startDrag(e, row.id)}
                                                    onDragEnd={endDrag}
                                                    title={t('docs.database.dragRow')}
                                                    data-testid="database-row-grip"
                                                    className="absolute inset-y-0 left-0 flex w-5 cursor-grab items-center justify-center opacity-0 group-hover/row:opacity-100"
                                                >
                                                    <GripVertical className="h-3.5 w-3.5" />
                                                </span>
                                            )}
                                            <span
                                                className={
                                                    isChosen
                                                        ? 'invisible'
                                                        : canEdit
                                                          ? 'group-focus-within/tick:invisible group-hover/row:invisible'
                                                          : ''
                                                }
                                            >
                                                {rowIndex + 1}
                                            </span>
                                            {canEdit && (
                                                <label
                                                    className={`absolute inset-y-0 right-0 left-5 flex cursor-pointer items-center justify-end pr-3 focus-within:opacity-100 group-hover/row:opacity-100 ${isChosen ? '' : 'opacity-0'}`}
                                                >
                                                    <Checkbox
                                                        checked={isChosen}
                                                        onCheckedChange={() => toggle(row.id)}
                                                        aria-label={t('docs.database.selectRow', {
                                                            number: String(rowIndex + 1),
                                                        })}
                                                    />
                                                </label>
                                            )}
                                        </div>
                                    </td>
                                    {columns.map((col, index) => {
                                        const { className, style } = stick(index + 1);
                                        return (
                                            <td
                                                key={col.id}
                                                style={style}
                                                className={`${COLUMN_CELL} max-w-80 px-1! py-1! align-middle! ${className}`}
                                            >
                                                <DatabaseCellEditor
                                                    col={col}
                                                    value={row.cells?.[col.id]}
                                                    canEdit={canEdit}
                                                    issuePreviews={data.issue_previews}
                                                    relation={data.relations?.[col.id]}
                                                    personUsers={data.person_users}
                                                    autoFocus={row.id === newRowId && col.id === nameColumnId}
                                                    onChange={(value) => onCellChange(row.id, col.id, value)}
                                                />
                                            </td>
                                        );
                                    })}
                                    <td className={`${CELL} px-2! py-1! align-middle! whitespace-nowrap`}>
                                        <div className="flex items-center gap-0.5">{renderActions(row)}</div>
                                    </td>
                                </tr>
                            );
                        })}
                        {addRow && (
                            <tr>
                                <td colSpan={width} className="border-0! p-0!">
                                    {addRow}
                                </td>
                            </tr>
                        )}
                    </tbody>
                    {rows.length > 0 && (canEdit || Object.keys(calculations).length > 0) && (
                        <tfoot data-testid="database-calculations">
                            <tr className="[&>td]:border-t! [&>td]:border-[var(--border-subtle)] [&>td]:bg-[var(--bg-canvas)]">
                                <td className={`border-0! p-0! ${number.className}`} style={number.style} />
                                {columns.map((col, index) => {
                                    const { className, style } = stick(index + 1);
                                    return (
                                        <td
                                            key={col.id}
                                            style={style}
                                            className={`max-w-80 border-0! px-1! py-1! ${className}`}
                                        >
                                            <DatabaseCalculationCell
                                                column={col}
                                                values={rows.map((row) => row.cells?.[col.id])}
                                                chosen={calculations[col.id]}
                                                canEdit={canEdit}
                                                onChange={(kind) => onCalculation(col.id, kind)}
                                            />
                                        </td>
                                    );
                                })}
                                <td className="border-0! p-0!" />
                            </tr>
                        </tfoot>
                    )}
                </table>
            </div>
            {chosen.length > 0 && (
                <DatabaseRowBar
                    count={chosen.length}
                    sorted={sorted}
                    onCopyLink={() => void copyLink(chosenIds[0])}
                    onOpen={() => onOpenRow(chosen[0])}
                    onInsert={(place) =>
                        onRows({
                            action: 'insert',
                            anchor_id: place === 'before' ? chosenIds[0] : chosenIds[chosenIds.length - 1],
                            place,
                        })
                    }
                    onDuplicate={() => onRows({ action: 'duplicate', row_ids: chosenIds })}
                    onMove={moveToEdge}
                    onClear={() => onClearRows(chosenIds)}
                    onDelete={() => onDeleteRows(chosenIds)}
                    onClose={() => setTicked(new Set())}
                />
            )}
        </>
    );
}
