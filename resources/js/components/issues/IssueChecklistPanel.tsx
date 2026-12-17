import {
    closestCenter,
    DndContext,
    type DragEndEvent,
    KeyboardSensor,
    PointerSensor,
    useSensor,
    useSensors,
} from '@dnd-kit/core';
import {
    arrayMove,
    SortableContext,
    sortableKeyboardCoordinates,
    useSortable,
    verticalListSortingStrategy,
} from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { Link } from '@inertiajs/react';
import {
    ArrowDown,
    ArrowUp,
    Check,
    GitBranchPlus,
    GripVertical,
    ListChecks,
    Pencil,
    Plus,
    Trash2,
    X,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { UserSummary } from '@/types/auth';
import type { ChecklistItemDto } from '@/types/issue';

interface ChecklistListResponse {
    items: ChecklistItemDto[];
    completed_count: number;
    total_count: number;
}

interface ChecklistMutateResponse {
    item: ChecklistItemDto;
    completed_count: number;
    total_count: number;
}

interface ChecklistConvertResponse {
    item: ChecklistItemDto;
    subtask: {
        id: number;
        key: string;
        summary: string;
        url: string;
    };
}

function SortableChecklistRow({
    item,
    index,
    total,
    canEdit,
    isSubtask,
    compact,
    users,
    busyId,
    onToggle,
    onSaveTitle,
    onAssign,
    onSetDueDate,
    onDelete,
    onMove,
    onConvert,
}: {
    item: ChecklistItemDto;
    index: number;
    total: number;
    canEdit: boolean;
    isSubtask: boolean;
    compact: boolean;
    users: UserSummary[];
    busyId: number | null;
    onToggle: (item: ChecklistItemDto, checked: boolean) => void;
    onSaveTitle: (item: ChecklistItemDto, title: string) => Promise<void>;
    onAssign: (item: ChecklistItemDto, assigneeId: number | null) => void;
    onSetDueDate: (item: ChecklistItemDto, dueDate: string | null) => void;
    onDelete: (item: ChecklistItemDto) => void;
    onMove: (index: number, delta: -1 | 1) => void;
    onConvert: (item: ChecklistItemDto) => void;
}) {
    const { t } = useTranslation();
    const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
        id: item.id,
        disabled: !canEdit,
    });
    const [editing, setEditing] = useState(false);
    const [draft, setDraft] = useState(item.title);

    useEffect(() => {
        setDraft(item.title);
    }, [item.title]);

    const style = {
        transform: CSS.Transform.toString(transform),
        transition,
    };

    const submitEdit = async () => {
        const trimmed = draft.trim();
        if (!trimmed || trimmed === item.title) {
            setDraft(item.title);
            setEditing(false);
            return;
        }
        await onSaveTitle(item, trimmed);
        setEditing(false);
    };

    const isBusy = busyId === item.id;

    return (
        <div
            ref={setNodeRef}
            style={style}
            data-testid={`checklist-item-${item.id}`}
            className={`group flex items-start gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-2 transition-colors hover:border-[var(--border-default)] ${
                isDragging ? 'z-20 opacity-80 shadow-md ring-1 ring-[var(--accent-primary)]' : ''
            }`}
        >
            {canEdit && (
                <button
                    type="button"
                    aria-label={t('checklists.dragToReorder')}
                    title={t('checklists.dragToReorder')}
                    className="mt-0.5 cursor-grab touch-none text-[var(--text-muted)] opacity-60 hover:text-[var(--text-primary)] hover:opacity-100 active:cursor-grabbing"
                    {...attributes}
                    {...listeners}
                >
                    <GripVertical className="h-3.5 w-3.5" />
                </button>
            )}

            <Checkbox
                checked={item.is_completed}
                disabled={!canEdit || isBusy}
                onCheckedChange={(checked) => onToggle(item, checked === true)}
                aria-label={item.title}
                data-testid={`checklist-toggle-${item.id}`}
                className="mt-0.5 shrink-0"
            />

            <div className="min-w-0 flex-1 space-y-1">
                {editing ? (
                    <div className="flex items-center gap-1.5">
                        <Input
                            value={draft}
                            onChange={(e) => setDraft(e.target.value)}
                            onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                    e.preventDefault();
                                    void submitEdit();
                                }
                                if (e.key === 'Escape') {
                                    setDraft(item.title);
                                    setEditing(false);
                                }
                            }}
                            autoFocus
                            className="h-7 text-xs"
                            data-testid={`checklist-edit-input-${item.id}`}
                        />
                        <Button
                            type="button"
                            size="icon"
                            variant="ghost"
                            className="h-7 w-7 shrink-0"
                            onClick={() => void submitEdit()}
                            aria-label={t('common.save')}
                        >
                            <Check className="h-3.5 w-3.5 text-emerald-600 dark:text-emerald-400" />
                        </Button>
                        <Button
                            type="button"
                            size="icon"
                            variant="ghost"
                            className="h-7 w-7 shrink-0"
                            onClick={() => {
                                setDraft(item.title);
                                setEditing(false);
                            }}
                            aria-label={t('common.cancel')}
                        >
                            <X className="h-3.5 w-3.5" />
                        </Button>
                    </div>
                ) : (
                    <div className="flex flex-wrap items-center gap-1.5">
                        <span
                            onDoubleClick={() => canEdit && setEditing(true)}
                            className={`text-sm leading-snug break-words ${
                                item.is_completed
                                    ? 'line-through text-[var(--text-muted)]'
                                    : 'text-[var(--text-primary)]'
                            } ${canEdit ? 'cursor-text' : ''}`}
                        >
                            {item.title}
                        </span>
                        {item.converted_issue && (
                            <Link
                                href={item.converted_issue.url}
                                data-testid={`checklist-converted-link-${item.id}`}
                                className="inline-flex items-center gap-1 rounded border border-[var(--border-default)] bg-[var(--accent-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                            >
                                <GitBranchPlus className="h-3 w-3" />
                                <span>{item.converted_issue.key}</span>
                            </Link>
                        )}
                        {item.assignee && (
                            <Badge variant="outline" className="h-5 px-1.5 text-[10px] font-normal">
                                {item.assignee.name}
                            </Badge>
                        )}
                        {item.due_date && (
                            <Badge
                                variant={
                                    !item.is_completed && item.due_date < new Date().toISOString().slice(0, 10)
                                        ? 'warning'
                                        : 'outline'
                                }
                                className="h-5 px-1.5 font-mono text-[10px] font-normal"
                            >
                                {item.due_date}
                            </Badge>
                        )}
                    </div>
                )}

                {!compact && !editing && canEdit && (
                    <div className="flex flex-wrap items-center gap-2 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
                        {users.length > 0 && (
                            <Select
                                value={item.assignee_id ? String(item.assignee_id) : 'unassigned'}
                                onValueChange={(v) => onAssign(item, v === 'unassigned' ? null : Number(v))}
                            >
                                <SelectTrigger className="h-6 w-40 text-[11px]">
                                    <SelectValue placeholder={t('checklists.unassigned')} />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="unassigned">{t('checklists.unassigned')}</SelectItem>
                                    {users.map((u) => (
                                        <SelectItem key={u.id} value={String(u.id)}>
                                            {u.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                        <Input
                            type="date"
                            value={item.due_date ?? ''}
                            onChange={(e) => onSetDueDate(item, e.target.value || null)}
                            className="h-6 w-36 text-[11px]"
                            aria-label={t('issues.dueDate')}
                        />
                    </div>
                )}
            </div>

            {canEdit && !editing && (
                <div className="flex shrink-0 items-center gap-0.5 opacity-80 transition-opacity group-hover:opacity-100">
                    {!compact && total > 1 && (
                        <>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                className="h-6 w-6"
                                disabled={index === 0 || isBusy}
                                onClick={() => onMove(index, -1)}
                                title={t('checklists.moveUp')}
                                aria-label={t('checklists.moveUp')}
                            >
                                <ArrowUp className="h-3 w-3" />
                            </Button>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                className="h-6 w-6"
                                disabled={index === total - 1 || isBusy}
                                onClick={() => onMove(index, 1)}
                                title={t('checklists.moveDown')}
                                aria-label={t('checklists.moveDown')}
                            >
                                <ArrowDown className="h-3 w-3" />
                            </Button>
                        </>
                    )}
                    {!isSubtask && !item.converted_issue_id && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-6 w-6 text-[var(--text-secondary)] hover:text-[var(--accent-fg)]"
                            disabled={isBusy}
                            onClick={() => onConvert(item)}
                            title={t('checklists.convertToSubtask')}
                            aria-label={t('checklists.convertToSubtask')}
                            data-testid={`checklist-convert-${item.id}`}
                        >
                            <GitBranchPlus className="h-3.5 w-3.5" />
                        </Button>
                    )}
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                        disabled={isBusy}
                        onClick={() => setEditing(true)}
                        title={t('checklists.editItem')}
                        aria-label={t('checklists.editItem')}
                        data-testid={`checklist-edit-${item.id}`}
                    >
                        <Pencil className="h-3 w-3" />
                    </Button>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-[var(--text-secondary)] hover:text-[var(--danger-fg)]"
                        disabled={isBusy}
                        onClick={() => onDelete(item)}
                        title={t('checklists.deleteItem')}
                        aria-label={t('checklists.deleteItem')}
                        data-testid={`checklist-delete-${item.id}`}
                    >
                        <Trash2 className="h-3 w-3" />
                    </Button>
                </div>
            )}
        </div>
    );
}

export function IssueChecklistPanel({
    issueId,
    initialItems,
    users = [],
    canEdit,
    isSubtask = false,
    compact = false,
    onSubtaskCreated,
}: {
    issueId: number;
    initialItems?: ChecklistItemDto[];
    users?: UserSummary[];
    canEdit: boolean;
    isSubtask?: boolean;
    compact?: boolean;
    onSubtaskCreated?: () => void;
}) {
    const { t } = useTranslation();
    const [items, setItems] = useState<ChecklistItemDto[]>(initialItems ?? []);
    const [loading, setLoading] = useState(initialItems === undefined);
    const [newTitle, setNewTitle] = useState('');
    const [newAssigneeId, setNewAssigneeId] = useState<string>('unassigned');
    const [newDueDate, setNewDueDate] = useState<string>('');
    const [submitting, setSubmitting] = useState(false);
    const [busyId, setBusyId] = useState<number | null>(null);

    const sensors = useSensors(
        useSensor(PointerSensor, { activationConstraint: { distance: 5 } }),
        useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
    );

    const fetchItems = useCallback(async () => {
        setLoading(true);
        try {
            const res = await fetch(`/issues/${issueId}/checklists`, {
                headers: { Accept: 'application/json' },
            });
            if (res.ok) {
                const data = (await res.json()) as ChecklistListResponse;
                setItems(data.items ?? []);
            }
        } finally {
            setLoading(false);
        }
    }, [issueId]);

    useEffect(() => {
        if (initialItems !== undefined) {
            setItems(initialItems);
            setLoading(false);
            return;
        }
        void fetchItems();
    }, [issueId, initialItems, fetchItems]);

    const completedCount = useMemo(() => items.filter((i) => i.is_completed).length, [items]);
    const totalCount = items.length;
    const progressPct = totalCount > 0 ? Math.round((completedCount / totalCount) * 100) : 0;

    const handleAdd = async (e: React.FormEvent) => {
        e.preventDefault();
        const trimmed = newTitle.trim();
        if (!trimmed || submitting) return;
        setSubmitting(true);
        try {
            const res = await fetch(`/issues/${issueId}/checklists`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    title: trimmed,
                    assignee_id: newAssigneeId !== 'unassigned' ? Number(newAssigneeId) : null,
                    due_date: newDueDate || null,
                }),
            });
            if (!res.ok) {
                toast.error(t('checklists.errorAction'));
                return;
            }
            const data = (await res.json()) as ChecklistMutateResponse;
            setItems((prev) => [...prev, data.item]);
            setNewTitle('');
            setNewAssigneeId('unassigned');
            setNewDueDate('');
            toast.success(t('checklists.addedToast'));
        } finally {
            setSubmitting(false);
        }
    };

    const handleToggle = async (item: ChecklistItemDto, checked: boolean) => {
        const previous = items;
        setItems((prev) => prev.map((row) => (row.id === item.id ? { ...row, is_completed: checked } : row)));
        setBusyId(item.id);
        try {
            const res = await fetch(`/issues/${issueId}/checklists/${item.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ is_completed: checked }),
            });
            if (!res.ok) {
                setItems(previous);
                toast.error(t('checklists.errorAction'));
                return;
            }
            const data = (await res.json()) as ChecklistMutateResponse;
            setItems((prev) => prev.map((row) => (row.id === item.id ? data.item : row)));
        } finally {
            setBusyId(null);
        }
    };

    const handleSaveTitle = async (item: ChecklistItemDto, title: string) => {
        setBusyId(item.id);
        try {
            const res = await fetch(`/issues/${issueId}/checklists/${item.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ title }),
            });
            if (!res.ok) {
                toast.error(t('checklists.errorAction'));
                return;
            }
            const data = (await res.json()) as ChecklistMutateResponse;
            setItems((prev) => prev.map((row) => (row.id === item.id ? data.item : row)));
        } finally {
            setBusyId(null);
        }
    };

    const handleAssign = async (item: ChecklistItemDto, assigneeId: number | null) => {
        setBusyId(item.id);
        try {
            const res = await fetch(`/issues/${issueId}/checklists/${item.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ assignee_id: assigneeId }),
            });
            if (!res.ok) {
                toast.error(t('checklists.errorAction'));
                return;
            }
            const data = (await res.json()) as ChecklistMutateResponse;
            setItems((prev) => prev.map((row) => (row.id === item.id ? data.item : row)));
        } finally {
            setBusyId(null);
        }
    };

    const handleSetDueDate = async (item: ChecklistItemDto, dueDate: string | null) => {
        setBusyId(item.id);
        try {
            const res = await fetch(`/issues/${issueId}/checklists/${item.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ due_date: dueDate }),
            });
            if (!res.ok) {
                toast.error(t('checklists.errorAction'));
                return;
            }
            const data = (await res.json()) as ChecklistMutateResponse;
            setItems((prev) => prev.map((row) => (row.id === item.id ? data.item : row)));
        } finally {
            setBusyId(null);
        }
    };

    const handleDelete = async (item: ChecklistItemDto) => {
        const previous = items;
        setItems((prev) => prev.filter((row) => row.id !== item.id));
        setBusyId(item.id);
        try {
            const res = await fetch(`/issues/${issueId}/checklists/${item.id}`, {
                method: 'DELETE',
                headers: buildJsonHeaders(),
            });
            if (!res.ok) {
                setItems(previous);
                toast.error(t('checklists.errorAction'));
                return;
            }
            toast.success(t('checklists.deletedToast'));
        } finally {
            setBusyId(null);
        }
    };

    const persistOrder = async (nextItems: ChecklistItemDto[], previous: ChecklistItemDto[]) => {
        setItems(nextItems);
        const res = await fetch(`/issues/${issueId}/checklists/reorder`, {
            method: 'PATCH',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ item_ids: nextItems.map((i) => i.id) }),
        });
        if (!res.ok) {
            setItems(previous);
            toast.error(t('checklists.errorAction'));
            return;
        }
        const data = (await res.json()) as ChecklistListResponse;
        if (Array.isArray(data.items)) {
            setItems(data.items);
        }
    };

    const handleDragEnd = (event: DragEndEvent) => {
        const { active, over } = event;
        if (!over || active.id === over.id) return;
        const oldIndex = items.findIndex((i) => i.id === active.id);
        const newIndex = items.findIndex((i) => i.id === over.id);
        if (oldIndex < 0 || newIndex < 0) return;
        const previous = items;
        const nextItems = arrayMove(items, oldIndex, newIndex);
        void persistOrder(nextItems, previous);
    };

    const handleMove = (index: number, delta: -1 | 1) => {
        const target = index + delta;
        if (target < 0 || target >= items.length) return;
        const previous = items;
        const nextItems = arrayMove(items, index, target);
        void persistOrder(nextItems, previous);
    };

    const handleConvert = async (item: ChecklistItemDto) => {
        setBusyId(item.id);
        try {
            const res = await fetch(`/issues/${issueId}/checklists/${item.id}/convert`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({}),
            });
            if (!res.ok) {
                const body = (await res.json().catch(() => ({}))) as { message?: string; error?: string };
                toast.error(body.message || body.error || t('checklists.errorAction'));
                return;
            }
            const data = (await res.json()) as ChecklistConvertResponse;
            setItems((prev) => prev.map((row) => (row.id === item.id ? data.item : row)));
            toast.success(t('checklists.convertedSuccess', { key: data.subtask.key }));
            onSubtaskCreated?.();
        } finally {
            setBusyId(null);
        }
    };

    return (
        <section className="space-y-2.5" data-testid="issue-checklist-panel">
            <div className="flex items-center justify-between gap-2">
                <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    <ListChecks className="h-3.5 w-3.5" />
                    <span>{t('checklists.title')}</span>
                    {totalCount > 0 && (
                        <span
                            data-testid="checklist-progress-label"
                            className="ml-1 rounded-full bg-[var(--bg-surface)] px-2 py-0.5 font-mono text-[11px] font-medium normal-case text-[var(--text-secondary)]"
                        >
                            {completedCount}/{totalCount}
                        </span>
                    )}
                </h3>
                {totalCount > 0 && (
                    <span className="text-[11px] text-[var(--text-muted)]">
                        {t('checklists.progress', { completed: completedCount, total: totalCount })}
                    </span>
                )}
            </div>

            {totalCount > 0 && (
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-surface)]">
                    <div
                        data-testid="checklist-progress-bar"
                        className={`h-full rounded-full transition-all duration-200 ${
                            progressPct === 100 ? 'bg-emerald-500 dark:bg-emerald-400' : 'bg-[var(--accent-primary)]'
                        }`}
                        style={{ width: `${progressPct}%` }}
                    />
                </div>
            )}

            {loading ? (
                <div className="py-3 text-xs text-[var(--text-muted)]">{t('common.loading')}</div>
            ) : items.length === 0 ? (
                <p className="text-xs text-[var(--text-muted)]">{t('checklists.empty')}</p>
            ) : (
                <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={handleDragEnd}>
                    <SortableContext items={items.map((i) => i.id)} strategy={verticalListSortingStrategy}>
                        <div className="space-y-1.5">
                            {items.map((item, idx) => (
                                <SortableChecklistRow
                                    key={item.id}
                                    item={item}
                                    index={idx}
                                    total={items.length}
                                    canEdit={canEdit}
                                    isSubtask={isSubtask}
                                    compact={compact}
                                    users={users}
                                    busyId={busyId}
                                    onToggle={(row, checked) => void handleToggle(row, checked)}
                                    onSaveTitle={handleSaveTitle}
                                    onAssign={(row, uid) => void handleAssign(row, uid)}
                                    onSetDueDate={(row, date) => void handleSetDueDate(row, date)}
                                    onDelete={(row) => void handleDelete(row)}
                                    onMove={handleMove}
                                    onConvert={(row) => void handleConvert(row)}
                                />
                            ))}
                        </div>
                    </SortableContext>
                </DndContext>
            )}

            {canEdit && (
                <form onSubmit={(e) => void handleAdd(e)} className="flex flex-wrap items-center gap-1.5 pt-1">
                    <Input
                        value={newTitle}
                        onChange={(e) => setNewTitle(e.target.value)}
                        placeholder={t('checklists.addPlaceholder')}
                        className="h-8 flex-1 min-w-[160px] text-xs"
                        data-testid="checklist-add-input"
                    />
                    {!compact && users.length > 0 && (
                        <Select value={newAssigneeId} onValueChange={setNewAssigneeId}>
                            <SelectTrigger className="h-8 w-36 text-xs" aria-label={t('checklists.assigneeLabel')}>
                                <SelectValue placeholder={t('checklists.unassigned')} />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="unassigned">{t('checklists.unassigned')}</SelectItem>
                                {users.map((u) => (
                                    <SelectItem key={u.id} value={String(u.id)}>
                                        {u.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    )}
                    {!compact && (
                        <Input
                            type="date"
                            value={newDueDate}
                            onChange={(e) => setNewDueDate(e.target.value)}
                            className="h-8 w-36 text-xs"
                            aria-label={t('issues.dueDate')}
                        />
                    )}
                    <Button
                        type="submit"
                        size="sm"
                        variant="outline"
                        disabled={submitting || !newTitle.trim()}
                        className="h-8 gap-1 text-xs"
                        data-testid="checklist-add-submit"
                    >
                        <Plus className="h-3.5 w-3.5" />
                        <span>{t('checklists.addButton')}</span>
                    </Button>
                </form>
            )}
        </section>
    );
}
