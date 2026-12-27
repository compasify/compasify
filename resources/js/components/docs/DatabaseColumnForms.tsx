import {
    ArrowDownAZ,
    ArrowLeft,
    ArrowLeftRight,
    ArrowRight,
    ArrowUpAZ,
    ArrowUpDown,
    BetweenVerticalEnd,
    BetweenVerticalStart,
    Calculator,
    CalendarDays,
    CheckSquare,
    CircleDot,
    Copy,
    Eraser,
    EyeOff,
    Filter,
    GripHorizontal,
    Hash,
    Link2,
    List,
    type LucideIcon,
    Pencil,
    Pin,
    PinOff,
    Plus,
    Sigma,
    Table2,
    Trash2,
    Type,
    UserRound,
    X,
} from 'lucide-react';
import { useRef, useState } from 'react';
import { CalculationChoices } from '@/components/docs/DatabaseCalculationCell';
import {
    type ColumnSource,
    columnSourceReady,
    DatabaseColumnSourceFields,
} from '@/components/docs/DatabaseColumnSourceFields';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuSeparator,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Popover, PopoverAnchor, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { DatabaseCalculation } from '@/lib/databaseCalculations';
import {
    hasOptions,
    moveColumn,
    newColumnId,
    type OptionDraft,
    optionChanges,
    renameColumn,
} from '@/lib/databaseColumns';
import type { DatabaseColumnDef, DatabaseColumnType, DatabaseRelation, DatabaseViewSort } from './InlineDatabaseView';

export const COLUMN_ICONS: Record<DatabaseColumnType, LucideIcon> = {
    text: Type,
    number: Hash,
    select: List,
    status: CircleDot,
    date: CalendarDays,
    person: UserRound,
    issue_link: Link2,
    checkbox: CheckSquare,
    relation: Table2,
    rollup: Sigma,
    formula: Calculator,
};

const COLUMN_TYPES = Object.keys(COLUMN_ICONS) as DatabaseColumnType[];

/** Saves the columns; resolves to whether it worked. `renames` maps old option names to new ones,
 * `copies` new columns to the ones whose values they start with. */
export type SaveColumns = (
    columns: DatabaseColumnDef[],
    renames?: Record<string, Record<string, string>>,
    copies?: Record<string, string>,
) => Promise<boolean>;

interface SourceContext {
    projectKey: string;
    databaseId: number;
    columns: DatabaseColumnDef[];
    relations: Record<string, DatabaseRelation>;
}

function OptionsEditor({ drafts, onChange }: { drafts: OptionDraft[]; onChange: (drafts: OptionDraft[]) => void }) {
    const { t } = useTranslation();
    return (
        <div className="space-y-1.5">
            <div className="text-[11px] font-semibold text-[var(--text-secondary)]">{t('docs.database.options')}</div>
            <div className="max-h-48 space-y-1 overflow-y-auto">
                {drafts.map((draft, index) => (
                    <div key={index} className="flex items-center gap-1">
                        <Input
                            value={draft.name}
                            autoFocus={draft.was === null && draft.name === '' && index > 0}
                            aria-label={t('docs.database.optionLabel', { number: String(index + 1) })}
                            onChange={(e) =>
                                onChange(drafts.map((d, i) => (i === index ? { ...d, name: e.target.value } : d)))
                            }
                            onKeyDown={(e) => {
                                if (e.key !== 'Enter' || e.nativeEvent.isComposing) return;
                                e.preventDefault();
                                onChange([...drafts, { was: null, name: '' }]);
                            }}
                            className="h-7 text-xs"
                        />
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-7 w-7 shrink-0 text-[var(--text-muted)]"
                            aria-label={t('docs.database.removeOption', { name: draft.name })}
                            onClick={() => onChange(drafts.filter((_, i) => i !== index))}
                        >
                            <X className="h-3.5 w-3.5" />
                        </Button>
                    </div>
                ))}
            </div>
            <Button
                type="button"
                variant="ghost"
                size="sm"
                className="h-7 px-2 text-xs"
                onClick={() => onChange([...drafts, { was: null, name: '' }])}
            >
                <Plus className="h-3.5 w-3.5" />
                {t('docs.database.addOption')}
            </Button>
        </div>
    );
}

function AddColumnForm({
    context,
    at,
    onSave,
    onDone,
}: {
    context: SourceContext;
    /** Where the column goes among the others. */
    at: number;
    onSave: SaveColumns;
    onDone: () => void;
}) {
    const { t } = useTranslation();
    const [name, setName] = useState('');
    const [type, setType] = useState<DatabaseColumnType>('text');
    const [source, setSource] = useState<ColumnSource>({});
    const [options, setOptions] = useState<OptionDraft[]>([]);
    const [saving, setSaving] = useState(false);
    const ready = name.trim() !== '' && columnSourceReady(type, source);

    const changeType = (next: DatabaseColumnType) => {
        setType(next);
        setSource({});
        const names =
            next === 'status'
                ? (['statusTodo', 'statusDoing', 'statusDone'] as const).map((key) => t(`docs.database.${key}`))
                : next === 'select'
                  ? ['']
                  : [];
        setOptions(names.map((option) => ({ was: null, name: option })));
    };

    const add = async () => {
        if (!ready || saving) return;
        setSaving(true);
        const saved = await onSave([
            ...context.columns.slice(0, at),
            {
                id: newColumnId(name),
                name: name.trim(),
                type,
                ...(hasOptions(type) ? { options: optionChanges(options).options } : {}),
                ...source,
            },
            ...context.columns.slice(at),
        ]);
        setSaving(false);
        if (saved) onDone();
    };

    return (
        <form
            className="space-y-2.5"
            onSubmit={(e) => {
                e.preventDefault();
                void add();
            }}
        >
            <div className="text-xs font-semibold">{t('docs.database.addColumn')}</div>
            <Input
                autoFocus
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={t('docs.database.columnNamePlaceholder')}
                aria-label={t('docs.database.columnNamePlaceholder')}
                className="h-8 text-xs"
            />
            <Select value={type} onValueChange={(next) => changeType(next as DatabaseColumnType)}>
                <SelectTrigger className="h-8 text-xs" aria-label={t('docs.database.columnType')}>
                    <SelectValue />
                </SelectTrigger>
                <SelectContent>
                    {COLUMN_TYPES.map((option) => {
                        const Icon = COLUMN_ICONS[option];
                        return (
                            <SelectItem key={option} value={option} className="text-xs">
                                <span className="flex items-center gap-2">
                                    <Icon className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                    {t(`docs.database.type_${option}`)}
                                </span>
                            </SelectItem>
                        );
                    })}
                </SelectContent>
            </Select>
            <DatabaseColumnSourceFields type={type} source={source} onChange={setSource} {...context} />
            {hasOptions(type) && <OptionsEditor drafts={options} onChange={setOptions} />}
            <Button type="submit" size="sm" className="w-full" disabled={!ready || saving}>
                {t('docs.database.addColumn')}
            </Button>
        </form>
    );
}

export function AddColumnButton({ context, onSave }: { context: SourceContext; onSave: SaveColumns }) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    className="h-7 w-7"
                    aria-label={t('docs.database.addColumn')}
                    title={t('docs.database.addColumn')}
                    data-testid="database-add-column"
                >
                    <Plus className="h-4 w-4" />
                </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className="w-72 p-3">
                <AddColumnForm
                    context={context}
                    at={context.columns.length}
                    onSave={onSave}
                    onDone={() => setOpen(false)}
                />
            </PopoverContent>
        </Popover>
    );
}

const isComputed = (type: DatabaseColumnType) => type === 'relation' || type === 'rollup' || type === 'formula';

function EditColumnForm({
    column,
    context,
    onSave,
    onDone,
}: {
    column: DatabaseColumnDef;
    context: SourceContext;
    onSave: SaveColumns;
    onDone: () => void;
}) {
    const { t } = useTranslation();
    const [name, setName] = useState(column.name);
    const [options, setOptions] = useState<OptionDraft[]>(() =>
        (column.options ?? []).map((option) => ({ was: option, name: option })),
    );
    const [source, setSource] = useState<ColumnSource>(() => {
        const { database_id, relation_column_id, target_column_id, aggregate, expression } = column;
        return { database_id, relation_column_id, target_column_id, aggregate, expression };
    });
    const [saving, setSaving] = useState(false);
    const computed = isComputed(column.type);

    const save = async () => {
        if (!name.trim() || !columnSourceReady(column.type, source) || saving) return;
        const changed = optionChanges(options);
        const next = renameColumn(
            context.columns.map((c) =>
                c.id === column.id
                    ? {
                          ...c,
                          ...(computed ? source : {}),
                          ...(hasOptions(c.type) ? { options: changed.options } : {}),
                      }
                    : c,
            ),
            column.id,
            name.trim(),
        );
        setSaving(true);
        const saved = await onSave(next, hasOptions(column.type) ? { [column.id]: changed.renames } : undefined);
        setSaving(false);
        if (saved) onDone();
    };

    return (
        <form
            className="space-y-2.5"
            onSubmit={(e) => {
                e.preventDefault();
                void save();
            }}
        >
            <Input
                autoFocus
                value={name}
                onChange={(e) => setName(e.target.value)}
                aria-label={t('docs.database.columnNamePlaceholder')}
                className="h-8 text-xs"
            />
            {computed && (
                <DatabaseColumnSourceFields type={column.type} source={source} onChange={setSource} {...context} />
            )}
            {hasOptions(column.type) && <OptionsEditor drafts={options} onChange={setOptions} />}
            <Button type="submit" size="sm" className="w-full" disabled={!name.trim() || saving}>
                {t('common.save')}
            </Button>
        </form>
    );
}

/** A column's heading. For editors a click or right-click opens everything that can be done with the column. */
export function ColumnHeader({
    column,
    context,
    sort,
    calculation,
    frozen,
    canHide,
    onSave,
    onSort,
    onFilter,
    onHide,
    onCalculate,
    onFreeze,
    onChangeType,
    onDuplicate,
    onClear,
    onDelete,
}: {
    column: DatabaseColumnDef;
    context: SourceContext;
    sort: DatabaseViewSort | undefined;
    calculation: DatabaseCalculation | undefined;
    frozen: boolean;
    canHide: boolean;
    onSave: SaveColumns;
    onSort: (direction: 'asc' | 'desc' | null) => void;
    onFilter: () => void;
    onHide: () => void;
    onCalculate: (kind: DatabaseCalculation | null) => void;
    onFreeze: () => void;
    onChangeType: (type: DatabaseColumnType) => void;
    onDuplicate: () => void;
    onClear: () => void;
    onDelete: () => void;
}) {
    const { t } = useTranslation();
    const [menuOpen, setMenuOpen] = useState(false);
    const [form, setForm] = useState<'edit' | 'left' | 'right' | null>(null);
    // Opens a form or dialog once the menu is gone, so the menu does not take the focus back from it.
    const next = useRef<(() => void) | null>(null);
    const then = (run: () => void) => () => {
        next.current = run;
    };
    const { columns } = context;
    const index = columns.findIndex((c) => c.id === column.id);
    const Icon = COLUMN_ICONS[column.type];
    const computed = isComputed(column.type);
    const close = () => setForm(null);

    return (
        <Popover open={form !== null} onOpenChange={(open) => !open && close()}>
            <DropdownMenu open={menuOpen} onOpenChange={setMenuOpen}>
                <PopoverAnchor asChild>
                    <div className="group/head relative">
                        <DropdownMenuTrigger
                            className="flex h-9 w-full min-w-0 cursor-pointer items-center gap-1.5 px-2.5 text-left hover:bg-[var(--bg-hover)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:ring-inset"
                            title={t('docs.database.columnMenu', { name: column.name })}
                            data-testid={`database-column-${column.id}`}
                            onContextMenu={(e) => {
                                e.preventDefault();
                                setMenuOpen(true);
                            }}
                        >
                            <Icon className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                            <span className="truncate">{column.name}</span>
                            {sort &&
                                (sort.direction === 'asc' ? (
                                    <ArrowDownAZ className="ml-auto h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                ) : (
                                    <ArrowUpAZ className="ml-auto h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                ))}
                        </DropdownMenuTrigger>
                        {/* The heading itself opens the same menu, so the keyboard skips this handle. */}
                        <button
                            type="button"
                            tabIndex={-1}
                            aria-hidden
                            title={t('docs.database.columnMenu', { name: column.name })}
                            onClick={() => setMenuOpen(true)}
                            onContextMenu={(e) => {
                                e.preventDefault();
                                setMenuOpen(true);
                            }}
                            data-testid="database-column-handle"
                            className={`absolute -top-2 left-1/2 z-[3] flex h-4 w-6 -translate-x-1/2 cursor-pointer items-center justify-center rounded border border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:bg-[var(--accent-subtle)] hover:text-[var(--accent-fg)] ${
                                menuOpen
                                    ? ''
                                    : 'pointer-events-none opacity-0 group-hover/head:pointer-events-auto group-hover/head:opacity-100'
                            }`}
                        >
                            <GripHorizontal className="h-3 w-3" />
                        </button>
                    </div>
                </PopoverAnchor>
                <DropdownMenuContent
                    align="start"
                    className="w-56 [&_[role^=menuitem]]:text-xs"
                    onCloseAutoFocus={(e) => {
                        const run = next.current;
                        next.current = null;
                        if (!run) return;
                        e.preventDefault();
                        run();
                    }}
                >
                    <DropdownMenuItem onSelect={then(() => setForm('edit'))}>
                        <Pencil className="h-3.5 w-3.5" />
                        {t('docs.database.editField')}
                    </DropdownMenuItem>
                    {!computed && (
                        <DropdownMenuSub>
                            <DropdownMenuSubTrigger>
                                <ArrowLeftRight className="h-3.5 w-3.5" />
                                {t('docs.database.changeType')}
                            </DropdownMenuSubTrigger>
                            <DropdownMenuSubContent className="w-44">
                                <DropdownMenuRadioGroup value={column.type}>
                                    {COLUMN_TYPES.filter((type) => !isComputed(type)).map((type) => {
                                        const TypeIcon = COLUMN_ICONS[type];
                                        return (
                                            <DropdownMenuRadioItem
                                                key={type}
                                                value={type}
                                                onSelect={
                                                    type === column.type ? undefined : then(() => onChangeType(type))
                                                }
                                            >
                                                <span className="flex items-center gap-2">
                                                    <TypeIcon className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                    {t(`docs.database.type_${type}`)}
                                                </span>
                                            </DropdownMenuRadioItem>
                                        );
                                    })}
                                </DropdownMenuRadioGroup>
                            </DropdownMenuSubContent>
                        </DropdownMenuSub>
                    )}
                    <DropdownMenuSeparator />
                    <DropdownMenuItem onSelect={then(onFilter)}>
                        <Filter className="h-3.5 w-3.5" />
                        {t('docs.database.filter')}
                    </DropdownMenuItem>
                    <DropdownMenuSub>
                        <DropdownMenuSubTrigger>
                            <ArrowUpDown className="h-3.5 w-3.5" />
                            {t('docs.database.sort')}
                        </DropdownMenuSubTrigger>
                        <DropdownMenuSubContent>
                            <DropdownMenuItem onSelect={() => onSort('asc')}>
                                <ArrowDownAZ className="h-3.5 w-3.5" />
                                {t('docs.database.sortAsc')}
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={() => onSort('desc')}>
                                <ArrowUpAZ className="h-3.5 w-3.5" />
                                {t('docs.database.sortDesc')}
                            </DropdownMenuItem>
                            {sort && (
                                <DropdownMenuItem onSelect={() => onSort(null)}>
                                    <X className="h-3.5 w-3.5" />
                                    {t('docs.database.clearSort')}
                                </DropdownMenuItem>
                            )}
                        </DropdownMenuSubContent>
                    </DropdownMenuSub>
                    <DropdownMenuItem disabled={!canHide} onSelect={onHide}>
                        <EyeOff className="h-3.5 w-3.5" />
                        {t('docs.database.hideColumn')}
                    </DropdownMenuItem>
                    <DropdownMenuSub>
                        <DropdownMenuSubTrigger>
                            <Calculator className="h-3.5 w-3.5" />
                            {t('docs.database.calculate')}
                        </DropdownMenuSubTrigger>
                        <DropdownMenuSubContent className="w-52">
                            <CalculationChoices type={column.type} chosen={calculation} onChange={onCalculate} />
                        </DropdownMenuSubContent>
                    </DropdownMenuSub>
                    <DropdownMenuItem onSelect={onFreeze}>
                        {frozen ? <PinOff className="h-3.5 w-3.5" /> : <Pin className="h-3.5 w-3.5" />}
                        {t(frozen ? 'docs.database.unfreeze' : 'docs.database.freeze')}
                    </DropdownMenuItem>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem onSelect={then(() => setForm('left'))}>
                        <BetweenVerticalStart className="h-3.5 w-3.5" />
                        {t('docs.database.insertLeft')}
                    </DropdownMenuItem>
                    <DropdownMenuItem onSelect={then(() => setForm('right'))}>
                        <BetweenVerticalEnd className="h-3.5 w-3.5" />
                        {t('docs.database.insertRight')}
                    </DropdownMenuItem>
                    <DropdownMenuItem onSelect={onDuplicate}>
                        <Copy className="h-3.5 w-3.5" />
                        {t('docs.database.duplicateColumn')}
                    </DropdownMenuItem>
                    <DropdownMenuItem
                        disabled={index <= 0}
                        onSelect={() => void onSave(moveColumn(columns, column.id, -1))}
                    >
                        <ArrowLeft className="h-3.5 w-3.5" />
                        {t('docs.database.moveLeft')}
                    </DropdownMenuItem>
                    <DropdownMenuItem
                        disabled={index >= columns.length - 1}
                        onSelect={() => void onSave(moveColumn(columns, column.id, 1))}
                    >
                        <ArrowRight className="h-3.5 w-3.5" />
                        {t('docs.database.moveRight')}
                    </DropdownMenuItem>
                    <DropdownMenuSeparator />
                    {column.type !== 'rollup' && column.type !== 'formula' && (
                        <DropdownMenuItem onSelect={then(onClear)}>
                            <Eraser className="h-3.5 w-3.5" />
                            {t('docs.database.clearColumn')}
                        </DropdownMenuItem>
                    )}
                    <DropdownMenuItem
                        className="text-[var(--danger-fg)]"
                        disabled={columns.length <= 1}
                        onSelect={then(onDelete)}
                    >
                        <Trash2 className="h-3.5 w-3.5" />
                        {t('docs.database.deleteColumn')}
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
            <PopoverContent align="start" className="w-72 p-3">
                {form === 'edit' ? (
                    <EditColumnForm column={column} context={context} onSave={onSave} onDone={close} />
                ) : (
                    <AddColumnForm
                        context={context}
                        at={form === 'left' ? index : index + 1}
                        onSave={onSave}
                        onDone={close}
                    />
                )}
            </PopoverContent>
        </Popover>
    );
}
