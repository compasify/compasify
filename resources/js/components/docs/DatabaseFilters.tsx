import { ArrowUpDown, Columns3, Filter, X } from 'lucide-react';
import { useState } from 'react';
import { formatCellString } from '@/components/docs/DatabaseCell';
import { PersonLabel, PersonPicker } from '@/components/docs/DatabasePickers';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { hasOptions } from '@/lib/databaseColumns';
import type { UserSummary } from '@/types/auth';
import type {
    DatabaseColumnDef,
    DatabaseColumnType,
    DatabaseViewFilter,
    DatabaseViewSort,
    PageDatabaseViewDto,
} from './InlineDatabaseView';

type Op = DatabaseViewFilter['op'];

/** The comparisons that make sense for a kind of column; the first is the one offered. */
export function filterOps(type: DatabaseColumnType): Op[] {
    if (type === 'checkbox') return ['eq', 'neq'];
    if (type === 'relation') return ['is_not_empty', 'is_empty'];
    if (type === 'number' || type === 'date') return ['eq', 'gt', 'lt', 'is_empty', 'is_not_empty'];
    if (type === 'person' || type === 'issue_link' || hasOptions(type))
        return ['eq', 'neq', 'is_empty', 'is_not_empty'];
    return ['contains', 'not_contains', 'eq', 'neq', 'is_empty', 'is_not_empty'];
}

const needsValue = (type: DatabaseColumnType, op: Op) =>
    type !== 'checkbox' && op !== 'is_empty' && op !== 'is_not_empty';

function Picker({
    label,
    value,
    options,
    onChange,
}: {
    label: string;
    value: string;
    options: { value: string; label: string }[];
    onChange: (value: string) => void;
}) {
    return (
        <Select value={value} onValueChange={onChange}>
            <SelectTrigger className="h-8 text-xs" aria-label={label}>
                <SelectValue placeholder={label} />
            </SelectTrigger>
            <SelectContent>
                {options.map((option) => (
                    <SelectItem key={option.value} value={option.value} className="text-xs">
                        {option.label}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}

export function FilterButton({
    view,
    columns,
    personUsers,
    open,
    onOpenChange,
    columnId,
    onColumnChange,
    onPatch,
}: {
    view: PageDatabaseViewDto;
    columns: DatabaseColumnDef[];
    personUsers: Record<string, UserSummary>;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    /** The column a new filter is about; a column's own menu picks it too. */
    columnId: string;
    onColumnChange: (id: string) => void;
    onPatch: (patch: Partial<PageDatabaseViewDto>) => void;
}) {
    const { t } = useTranslation();
    const [op, setOp] = useState<Op | null>(null);
    const [value, setValue] = useState<string | number>('');
    const column = columns.find((c) => c.id === columnId) ?? columns[0];
    if (!column) return null;

    const filters = view.filters ?? [];
    const ops = filterOps(column.type);
    const activeOp = op && ops.includes(op) ? op : ops[0];
    const asks = needsValue(column.type, activeOp);
    const opLabel = (type: DatabaseColumnType, which: Op) =>
        type === 'checkbox'
            ? t(which === 'eq' ? 'docs.database.checked' : 'docs.database.unchecked')
            : t(`docs.database.op_${which}`);
    const describe = (filter: DatabaseViewFilter) => {
        const target = columns.find((c) => c.id === filter.column_id);
        if (!target) return '';
        const shown =
            target.type === 'person' ? (personUsers[String(filter.value)]?.name ?? '') : formatCellString(filter.value);
        return [target.name, opLabel(target.type, filter.op), needsValue(target.type, filter.op) ? shown : '']
            .filter(Boolean)
            .join(' ');
    };

    const add = () => {
        const kept =
            column.type === 'checkbox' ? true : !asks ? null : column.type === 'number' ? Number(value) : value;
        onPatch({ filters: [...filters, { column_id: column.id, op: activeOp, value: kept }] });
        setValue('');
    };

    return (
        <Popover open={open} onOpenChange={onOpenChange}>
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className={`h-8 gap-1.5 px-2 text-xs ${filters.length > 0 ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]' : ''}`}
                >
                    <Filter className="h-3.5 w-3.5" />
                    <span className="hidden sm:inline">{t('docs.database.filter')}</span>
                    {filters.length > 0 && <Badge className="px-1 text-[10px]">{filters.length}</Badge>}
                </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className="w-72 space-y-2.5 p-3">
                <div className="text-xs font-semibold">{t('docs.database.filter')}</div>
                {filters.map((filter, index) => (
                    <div
                        key={index}
                        className="flex items-center gap-2 rounded-md bg-[var(--bg-subtle)] py-1 pr-1 pl-2 text-xs"
                    >
                        <span className="min-w-0 flex-1 truncate">{describe(filter)}</span>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-6 w-6"
                            aria-label={t('docs.database.removeFilter', { name: describe(filter) })}
                            onClick={() => onPatch({ filters: filters.filter((_, i) => i !== index) })}
                        >
                            <X className="h-3.5 w-3.5" />
                        </Button>
                    </div>
                ))}
                <form
                    className="space-y-2"
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (!asks || value !== '') add();
                    }}
                >
                    <Picker
                        label={t('docs.database.column')}
                        value={column.id}
                        options={columns.map((c) => ({ value: c.id, label: c.name }))}
                        onChange={(id) => {
                            onColumnChange(id);
                            setOp(null);
                            setValue('');
                        }}
                    />
                    <Picker
                        label={t('docs.database.condition')}
                        value={activeOp}
                        options={ops.map((which) => ({ value: which, label: opLabel(column.type, which) }))}
                        onChange={(next) => setOp(next as Op)}
                    />
                    {asks &&
                        (hasOptions(column.type) ? (
                            <Picker
                                label={t('docs.database.filterValue')}
                                value={String(value)}
                                options={(column.options ?? []).map((o) => ({ value: o, label: o }))}
                                onChange={setValue}
                            />
                        ) : column.type === 'person' ? (
                            <FilterPerson label={column.name} value={value} onChange={setValue} />
                        ) : (
                            <Input
                                type={column.type === 'number' ? 'number' : column.type === 'date' ? 'date' : 'text'}
                                value={value}
                                onChange={(e) => setValue(e.target.value)}
                                placeholder={t('docs.database.filterValue')}
                                aria-label={t('docs.database.filterValue')}
                                className="h-8 text-xs"
                            />
                        ))}
                    <Button type="submit" size="sm" className="w-full" disabled={asks && value === ''}>
                        {t('docs.database.addFilter')}
                    </Button>
                </form>
                <p className="text-[11px] text-[var(--text-muted)]">{t('docs.database.sharedView')}</p>
            </PopoverContent>
        </Popover>
    );
}

function FilterPerson({
    label,
    value,
    onChange,
}: {
    label: string;
    value: string | number;
    onChange: (value: number | '') => void;
}) {
    const [name, setName] = useState('');
    return (
        <div className="rounded-md border border-[var(--border-default)]">
            <PersonPicker
                label={label}
                value={typeof value === 'number' ? value : null}
                onPick={(id, picked) => {
                    onChange(id ?? '');
                    setName(picked ?? '');
                }}
            >
                {value !== '' && name ? <PersonLabel name={name} /> : null}
            </PersonPicker>
        </div>
    );
}

export function SortButton({
    sort,
    columns,
    onSort,
}: {
    sort: DatabaseViewSort | undefined;
    columns: DatabaseColumnDef[];
    onSort: (sort: DatabaseViewSort | null) => void;
}) {
    const { t } = useTranslation();
    return (
        <Popover>
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className={`h-8 gap-1.5 px-2 text-xs ${sort ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]' : ''}`}
                >
                    <ArrowUpDown className="h-3.5 w-3.5" />
                    <span className="hidden sm:inline">{t('docs.database.sort')}</span>
                </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className="w-64 space-y-2.5 p-3">
                <div className="text-xs font-semibold">{t('docs.database.sort')}</div>
                <Picker
                    label={t('docs.database.column')}
                    value={sort?.column_id ?? ''}
                    options={columns.map((c) => ({ value: c.id, label: c.name }))}
                    onChange={(id) => onSort({ column_id: id, direction: sort?.direction ?? 'asc' })}
                />
                {sort && (
                    <>
                        <Picker
                            label={t('docs.database.sort')}
                            value={sort.direction}
                            options={[
                                { value: 'asc', label: t('docs.database.sortAsc') },
                                { value: 'desc', label: t('docs.database.sortDesc') },
                            ]}
                            onChange={(direction) => onSort({ ...sort, direction: direction as 'asc' | 'desc' })}
                        />
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="w-full text-xs"
                            onClick={() => onSort(null)}
                        >
                            {t('docs.database.clearSort')}
                        </Button>
                    </>
                )}
                <p className="text-[11px] text-[var(--text-muted)]">{t('docs.database.sharedView')}</p>
            </PopoverContent>
        </Popover>
    );
}

/** Which columns the view shows; the way back for a column hidden from its own menu. */
export function ColumnsButton({
    columns,
    visible,
    onChange,
}: {
    columns: DatabaseColumnDef[];
    visible: DatabaseColumnDef[];
    onChange: (ids: string[]) => void;
}) {
    const { t } = useTranslation();
    const shown = new Set(visible.map((c) => c.id));
    const hidden = columns.length - shown.size;
    const toggle = (id: string) => {
        const next = columns.filter((c) => (c.id === id ? !shown.has(id) : shown.has(c.id))).map((c) => c.id);
        // An empty list means every column, also ones added later.
        onChange(next.length === columns.length ? [] : next);
    };
    return (
        <Popover>
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className={`h-8 gap-1.5 px-2 text-xs ${hidden > 0 ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]' : ''}`}
                    data-testid="database-columns"
                >
                    <Columns3 className="h-3.5 w-3.5" />
                    <span className={hidden > 0 ? '' : 'hidden sm:inline'}>
                        {hidden > 0
                            ? t('docs.database.hiddenColumns', { count: String(hidden) })
                            : t('docs.database.columns')}
                    </span>
                </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className="w-60 space-y-2 p-3">
                <div className="text-xs font-semibold">{t('docs.database.shownColumns')}</div>
                <div className="max-h-64 space-y-0.5 overflow-y-auto">
                    {columns.map((column) => (
                        <label
                            key={column.id}
                            className="flex cursor-pointer items-center gap-2 rounded px-1.5 py-1.5 text-xs hover:bg-[var(--bg-hover)]"
                        >
                            <Checkbox
                                checked={shown.has(column.id)}
                                disabled={shown.size === 1 && shown.has(column.id)}
                                onCheckedChange={() => toggle(column.id)}
                            />
                            <span className="truncate">{column.name}</span>
                        </label>
                    ))}
                </div>
                <p className="text-[11px] text-[var(--text-muted)]">{t('docs.database.sharedView')}</p>
            </PopoverContent>
        </Popover>
    );
}
