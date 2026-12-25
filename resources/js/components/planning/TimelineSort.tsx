import { ArrowDown, ArrowUp, ArrowUpDown } from 'lucide-react';
import { useState } from 'react';
import { ToolbarToggle } from '@/components/boards/ToolbarToggle';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import type { OutlineTask } from '@/lib/views/scheduling';
import type { TableIssueRowDto } from '@/types/views';

const fields = {
    rank: 'projectUi.rank',
    key: 'views.table.columnsKey',
    summary: 'views.table.columnsSummary',
    status: 'views.table.columnsStatus',
    assignee: 'views.table.columnsAssignee',
    type: 'views.table.groupIssueType',
    priority: 'views.table.columnsPriority',
    start: 'views.table.columnsStartDate',
    end: 'views.table.columnsDueDate',
} as const;
export type TimelineOrder = { field: keyof typeof fields; descending: boolean };

export function sortTimeline(rows: OutlineTask[], order: TimelineOrder, items: Map<number, TableIssueRowDto>) {
    const { field, descending } = order;
    const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
    function value(row: OutlineTask) {
        const issue = items.get(row.id);
        switch (field) {
            case 'assignee':
                return issue?.assignee?.name;
            case 'status':
                return issue?.status.name;
            case 'type':
                return issue?.issue_type.name;
            case 'priority':
                return issue?.priority.rank ?? row.priority;
            default:
                return row[field];
        }
    }
    // Sort siblings without detaching subtasks from their parents.
    const children = new Map<number, OutlineTask[]>();
    const visibleIds = new Set(rows.map((row) => row.id));
    for (const row of rows) {
        const parent = row.parent !== null && visibleIds.has(row.parent) ? row.parent : 0;
        const group = children.get(parent) ?? [];
        group.push(row);
        children.set(parent, group);
    }
    const ordered: OutlineTask[] = [];
    const seen = new Set<number>();
    function visit(parent: number, depth: number) {
        const group = children.get(parent);
        if (!group) return;
        group.sort((a, b) => {
            if (field === 'rank') {
                const rank = a.rank < b.rank ? -1 : a.rank > b.rank ? 1 : 0;
                return rank * (descending ? -1 : 1) || a.id - b.id;
            }
            const x = value(a),
                y = value(b);
            if (x == null || y == null) return Number(x == null) - Number(y == null);
            return collator.compare(String(x), String(y)) * (descending ? -1 : 1);
        });
        for (const row of group) {
            append(row, depth);
        }
    }
    function append(row: OutlineTask, depth: number) {
        if (seen.has(row.id)) return;
        seen.add(row.id);
        ordered.push({ ...row, depth });
        visit(row.id, depth + 1);
    }
    visit(0, 0);
    for (const row of rows) append(row, 0);
    return ordered;
}

export function TimelineSort({
    order,
    onChange,
    details,
}: {
    order: TimelineOrder;
    onChange: (next: TimelineOrder) => void;
    details: boolean;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const options = (Object.keys(fields) as TimelineOrder['field'][]).filter(
        (field) =>
            (details || !['assignee', 'status', 'type'].includes(field)) &&
            t(fields[field]).toLowerCase().includes(query.trim().toLowerCase()),
    );
    function choose(field: TimelineOrder['field'], descending = false) {
        onChange({ field, descending });
        setOpen(false);
    }
    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                setOpen(next);
                setQuery('');
            }}
        >
            <PopoverTrigger asChild>
                <ToolbarToggle
                    icon={order.field === 'rank' ? ArrowUpDown : order.descending ? ArrowDown : ArrowUp}
                    label={t('projectUi.sort')}
                    value={order.field === 'rank' ? undefined : t(fields[order.field])}
                    data-testid="timeline-sort-btn"
                />
            </PopoverTrigger>
            <PopoverContent align="start" className="w-72 space-y-1 p-2">
                <Input
                    className="mb-2 h-8"
                    aria-label={t('projectUi.sortSearch')}
                    placeholder={t('projectUi.sortSearch')}
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                />
                {!options.length && <p className="p-2 text-sm">{t('common.noResults')}</p>}
                {options.map((field) => (
                    <div
                        key={field}
                        className="flex items-center rounded text-sm hover:bg-[var(--bg-hover)] data-[active=true]:bg-[var(--accent-subtle)]"
                        data-active={order.field === field}
                    >
                        <button className="flex-1 cursor-pointer p-2 text-left" onClick={() => choose(field)}>
                            {t(fields[field])}
                        </button>
                        {field !== 'rank' &&
                            [false, true].map((desc) => {
                                const label = `${t(fields[field])}: ${t(desc ? 'projectUi.descending' : 'projectUi.ascending')}`;
                                return (
                                    <Button
                                        key={label}
                                        variant="ghost"
                                        size="icon"
                                        className="size-8 aria-pressed:text-[var(--accent-fg)]"
                                        aria-label={label}
                                        title={label}
                                        aria-pressed={field === order.field && desc === order.descending}
                                        onClick={() => choose(field, desc)}
                                    >
                                        {desc ? <ArrowDown /> : <ArrowUp />}
                                    </Button>
                                );
                            })}
                    </div>
                ))}
            </PopoverContent>
        </Popover>
    );
}
