import {
    CalendarDays,
    ChevronDown,
    GanttChart,
    Kanban,
    LayoutGrid,
    Plus,
    Table as TableIcon,
    Trash2,
} from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { DatabaseColumnDef, DatabaseViewLayout, PageDatabaseViewDto } from './InlineDatabaseView';

const LAYOUTS = [
    { layout: 'table', icon: TableIcon, label: 'docs.database.layoutTable' },
    { layout: 'board', icon: Kanban, label: 'docs.database.layoutBoard' },
    { layout: 'calendar', icon: CalendarDays, label: 'docs.database.layoutCalendar' },
    { layout: 'gallery', icon: LayoutGrid, label: 'docs.database.layoutGallery' },
    { layout: 'timeline', icon: GanttChart, label: 'docs.database.layoutTimeline' },
] as const;

/** Layouts laid out along a column, with the setting that picks it and the types it can be. */
export const GROUPED_LAYOUTS: Partial<Record<DatabaseViewLayout, { label: string; types: string[] }>> = {
    board: { label: 'docs.database.boardColumn', types: ['status', 'select'] },
    calendar: { label: 'docs.database.dateColumn', types: ['date'] },
    timeline: { label: 'docs.database.dateColumn', types: ['date'] },
};

export function DatabaseViewTabs({
    views,
    active,
    columns,
    groupColumn,
    canEdit,
    onSelect,
    onAdd,
    onPatch,
    onDelete,
}: {
    views: PageDatabaseViewDto[];
    active: PageDatabaseViewDto;
    columns: DatabaseColumnDef[];
    groupColumn: DatabaseColumnDef | null;
    canEdit: boolean;
    onSelect: (id: number) => void;
    onAdd: (layout: DatabaseViewLayout, name: string) => void;
    onPatch: (patch: Partial<PageDatabaseViewDto>) => void;
    onDelete: (view: PageDatabaseViewDto) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [name, setName] = useState('');
    const layoutOf = (view: PageDatabaseViewDto) => LAYOUTS.find((l) => l.layout === view.layout) ?? LAYOUTS[0];
    // The server names a table's first view; until someone renames it, it goes by its layout.
    const nameOf = (view: PageDatabaseViewDto) => (view.name === 'Default view' ? t(layoutOf(view).label) : view.name);
    const grouped = GROUPED_LAYOUTS[active.layout];
    const groupChoices = grouped ? columns.filter((c) => grouped.types.includes(c.type)) : [];

    const rename = () => {
        const next = name.trim();
        if (next && next !== nameOf(active)) onPatch({ name: next });
    };

    // A view still named after its layout takes the new layout's name.
    const changeLayout = (layout: DatabaseViewLayout, label: string) => {
        const unnamed = nameOf(active) === t(layoutOf(active).label);
        onPatch({ layout, group_by_column_id: null, ...(unnamed ? { name: label } : {}) });
        if (unnamed) setName(label);
    };

    return (
        <div
            className="flex min-w-0 flex-wrap items-center gap-1"
            role="group"
            aria-label={t('docs.database.viewLabel')}
        >
            {views.map((view) => {
                const { icon: Icon } = layoutOf(view);
                const isActive = view.id === active.id;
                return (
                    <div
                        key={view.id}
                        className={`flex h-8 min-w-0 items-center rounded-md text-xs font-medium ${
                            isActive
                                ? 'bg-[var(--bg-subtle)] text-[var(--text-primary)]'
                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        <button
                            type="button"
                            aria-pressed={isActive}
                            onClick={() => onSelect(view.id)}
                            className="flex h-full min-w-0 cursor-pointer items-center gap-1.5 rounded-md px-2.5"
                        >
                            <Icon className="h-3.5 w-3.5 shrink-0" />
                            <span className="max-w-40 truncate">{nameOf(view)}</span>
                        </button>
                        {isActive && canEdit && (
                            <Popover
                                open={open}
                                onOpenChange={(next) => {
                                    if (next) setName(nameOf(view));
                                    else rename();
                                    setOpen(next);
                                }}
                            >
                                <PopoverTrigger asChild>
                                    <button
                                        type="button"
                                        aria-label={t('docs.database.viewSettings', { name: nameOf(view) })}
                                        className="flex h-full cursor-pointer items-center rounded-md pr-2 pl-0.5 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                        data-testid="database-view-settings"
                                    >
                                        <ChevronDown className="h-3.5 w-3.5" />
                                    </button>
                                </PopoverTrigger>
                                <PopoverContent align="start" className="w-64 space-y-3 p-3">
                                    <Input
                                        value={name}
                                        onChange={(e) => setName(e.target.value)}
                                        onKeyDown={(e) => {
                                            if (e.key !== 'Enter' || e.nativeEvent.isComposing) return;
                                            rename();
                                            setOpen(false);
                                        }}
                                        aria-label={t('docs.database.viewName')}
                                        className="h-8 text-xs"
                                    />
                                    <div className="grid grid-cols-2 gap-1">
                                        {LAYOUTS.map(({ layout, icon: LayoutIcon, label }) => (
                                            <button
                                                key={layout}
                                                type="button"
                                                aria-pressed={layout === active.layout}
                                                onClick={() => changeLayout(layout, t(label))}
                                                className={`flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs ${
                                                    layout === active.layout
                                                        ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                                                        : 'hover:bg-[var(--bg-hover)]'
                                                }`}
                                            >
                                                <LayoutIcon className="h-3.5 w-3.5 shrink-0" />
                                                {t(label)}
                                            </button>
                                        ))}
                                    </div>
                                    {grouped && groupChoices.length > 1 && (
                                        <label className="block space-y-1 text-[11px] text-[var(--text-secondary)]">
                                            {t(grouped.label as TranslationKey)}
                                            <Select
                                                value={groupColumn?.id ?? ''}
                                                onValueChange={(id) => onPatch({ group_by_column_id: id })}
                                            >
                                                <SelectTrigger
                                                    className="h-8 text-xs"
                                                    aria-label={t(grouped.label as TranslationKey)}
                                                >
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {groupChoices.map((c) => (
                                                        <SelectItem key={c.id} value={c.id} className="text-xs">
                                                            {c.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </label>
                                    )}
                                    {views.length > 1 && (
                                        <button
                                            type="button"
                                            onClick={() => {
                                                setOpen(false);
                                                onDelete(view);
                                            }}
                                            className="flex w-full cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-left text-xs text-[var(--danger-fg)] hover:bg-[var(--bg-hover)]"
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                            {t('docs.database.deleteView')}
                                        </button>
                                    )}
                                </PopoverContent>
                            </Popover>
                        )}
                    </div>
                );
            })}
            {canEdit && (
                <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-8 w-8 text-[var(--text-secondary)]"
                            aria-label={t('docs.database.newView')}
                            title={t('docs.database.newView')}
                            data-testid="database-add-view"
                        >
                            <Plus className="h-4 w-4" />
                        </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="start" className="w-48">
                        {LAYOUTS.map(({ layout, icon: Icon, label }) => (
                            <DropdownMenuItem key={layout} onSelect={() => onAdd(layout, t(label))}>
                                <Icon className="h-3.5 w-3.5" />
                                {t(label)}
                            </DropdownMenuItem>
                        ))}
                    </DropdownMenuContent>
                </DropdownMenu>
            )}
        </div>
    );
}
