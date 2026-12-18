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
    ChevronDown,
    ChevronRight,
    GitBranchPlus,
    GripVertical,
    ListChecks,
    Pencil,
    Plus,
    Trash2,
    UserRound,
    X,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { initials } from '@/components/boards/boardView';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';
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
    onSetDueDate: _onSetDueDate,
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
    const assigneeLabel = item.assignee ? item.assignee.name : t('checklists.unassigned');

    return (
        <div
            ref={setNodeRef}
            style={style}
            data-testid={`checklist-item-${item.id}`}
            className={`group flex items-center gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1.5 transition-colors hover:border-[var(--border-default)] ${
                isDragging ? 'z-20 opacity-80 shadow-md ring-1 ring-[var(--accent-primary)]' : ''
            }`}
        >
            {canEdit && (
                <button
                    type="button"
                    aria-label={t('checklists.dragToReorder')}
                    title={t('checklists.dragToReorder')}
                    className="cursor-grab touch-none text-[var(--text-muted)] opacity-60 hover:text-[var(--text-primary)] hover:opacity-100 active:cursor-grabbing"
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
                className="shrink-0"
            />

            <div className="min-w-0 flex-1">
                {editing ? (
                    <div
                        className="flex items-center gap-1.5"
                        data-inline-editing="true"
                        onKeyDown={(e) => {
                            if (e.key === 'Escape') {
                                e.preventDefault();
                                e.stopPropagation();
                                setDraft(item.title);
                                setEditing(false);
                            }
                        }}
                    >
                        <Input
                            value={draft}
                            onChange={(e) => setDraft(e.target.value)}
                            onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                    e.preventDefault();
                                    void submitEdit();
                                }
                                if (e.key === 'Escape') {
                                    e.preventDefault();
                                    e.stopPropagation();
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
                    </div>
                )}
            </div>

            {!editing && (
                <div className="flex shrink-0 items-center gap-1">
                    {canEdit && (
                        <div className="flex items-center gap-0.5 opacity-80 transition-opacity group-hover:opacity-100">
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

                    {canEdit && users.length > 0 ? (
                        <DropdownMenu>
                            <Tooltip>
                                <TooltipTrigger asChild>
                                    <DropdownMenuTrigger asChild>
                                        <button
                                            type="button"
                                            disabled={isBusy}
                                            aria-label={assigneeLabel}
                                            data-testid={`checklist-assignee-btn-${item.id}`}
                                            className={`inline-flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-full transition-opacity focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] disabled:cursor-not-allowed disabled:opacity-50 ${
                                                item.assignee
                                                    ? 'opacity-100'
                                                    : 'bg-[var(--bg-subtle)] text-[var(--text-muted)] opacity-70 hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] group-hover:opacity-100'
                                            }`}
                                        >
                                            {item.assignee ? (
                                                <Avatar className="size-6">
                                                    {item.assignee.avatar_url && (
                                                        <AvatarImage src={item.assignee.avatar_url} alt="" />
                                                    )}
                                                    <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-medium text-white">
                                                        {initials(item.assignee.name)}
                                                    </AvatarFallback>
                                                </Avatar>
                                            ) : (
                                                <UserRound aria-hidden="true" className="size-3.5" />
                                            )}
                                        </button>
                                    </DropdownMenuTrigger>
                                </TooltipTrigger>
                                <TooltipContent>{assigneeLabel}</TooltipContent>
                            </Tooltip>
                            <DropdownMenuContent align="end" className="max-h-64 w-56 overflow-y-auto text-xs">
                                <DropdownMenuItem onSelect={() => onAssign(item, null)} className="gap-2">
                                    <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                                        <UserRound className="size-3" />
                                    </span>
                                    <span className="flex-1 truncate">{t('checklists.unassigned')}</span>
                                    {!item.assignee_id && (
                                        <Check className="size-3.5 shrink-0 text-[var(--accent-fg)]" />
                                    )}
                                </DropdownMenuItem>
                                <DropdownMenuSeparator />
                                {users.map((u) => (
                                    <DropdownMenuItem
                                        key={u.id}
                                        onSelect={() => onAssign(item, u.id)}
                                        className="gap-2"
                                    >
                                        <Avatar className="size-5 shrink-0">
                                            {u.avatar_url && <AvatarImage src={u.avatar_url} alt="" />}
                                            <AvatarFallback className="bg-[var(--accent-primary)] text-[9px] text-white">
                                                {initials(u.name)}
                                            </AvatarFallback>
                                        </Avatar>
                                        <span className="flex-1 truncate">{u.name}</span>
                                        {item.assignee_id === u.id && (
                                            <Check className="size-3.5 shrink-0 text-[var(--accent-fg)]" />
                                        )}
                                    </DropdownMenuItem>
                                ))}
                            </DropdownMenuContent>
                        </DropdownMenu>
                    ) : (
                        item.assignee && (
                            <Tooltip>
                                <TooltipTrigger asChild>
                                    <span
                                        className="inline-flex shrink-0"
                                        role="img"
                                        aria-label={item.assignee.name}
                                        data-testid={`checklist-assignee-avatar-${item.id}`}
                                    >
                                        <Avatar className="size-6">
                                            {item.assignee.avatar_url && (
                                                <AvatarImage src={item.assignee.avatar_url} alt="" />
                                            )}
                                            <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-medium text-white">
                                                {initials(item.assignee.name)}
                                            </AvatarFallback>
                                        </Avatar>
                                    </span>
                                </TooltipTrigger>
                                <TooltipContent>{item.assignee.name}</TooltipContent>
                            </Tooltip>
                        )
                    )}
                </div>
            )}
        </div>
    );
}

const INITIAL_VISIBLE_CHECKLIST_ITEMS = 5;

export function IssueChecklistPanel({
    issueId,
    initialItems,
    users = [],
    canEdit,
    isSubtask = false,
    compact = false,
    initialVisibleCount = INITIAL_VISIBLE_CHECKLIST_ITEMS,
    defaultAddingNonce = 0,
    onSubtaskCreated,
}: {
    issueId: number;
    initialItems?: ChecklistItemDto[];
    users?: UserSummary[];
    canEdit: boolean;
    isSubtask?: boolean;
    compact?: boolean;
    initialVisibleCount?: number;
    defaultAddingNonce?: number;
    onSubtaskCreated?: () => void;
}) {
    const { t } = useTranslation();
    const [items, setItems] = useState<ChecklistItemDto[]>(initialItems ?? []);
    const [loading, setLoading] = useState(initialItems === undefined);
    const [expanded, setExpanded] = useState(true);
    const [showAll, setShowAll] = useState(false);
    const [adding, setAdding] = useState(defaultAddingNonce > 0);
    const [newTitle, setNewTitle] = useState('');
    const [newAssigneeId, setNewAssigneeId] = useState<string>('unassigned');
    const [newDueDate, setNewDueDate] = useState<string>('');
    const [submitting, setSubmitting] = useState(false);
    const [busyId, setBusyId] = useState<number | null>(null);

    useEffect(() => {
        setExpanded(true);
        setShowAll(false);
        setAdding(false);
    }, [issueId]);

    useEffect(() => {
        if (defaultAddingNonce > 0) {
            setExpanded(true);
            setAdding(true);
        }
    }, [defaultAddingNonce]);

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
            setItems((prev) => {
                const next = [...prev, data.item];
                if (next.length > initialVisibleCount) {
                    setShowAll(true);
                }
                return next;
            });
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

    const hasMore = items.length > initialVisibleCount;
    const visibleItems = showAll ? items : items.slice(0, initialVisibleCount);

    return (
        <TooltipProvider>
            <section className="space-y-2.5" data-testid="issue-checklist-panel">
                <div className="flex items-center justify-between gap-2">
                    <button
                        type="button"
                        data-testid="checklist-toggle-btn"
                        aria-expanded={expanded}
                        onClick={() => setExpanded((prev) => !prev)}
                        className="inline-flex cursor-pointer items-center gap-1.5 rounded py-0.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)]"
                    >
                        <ListChecks className="h-3.5 w-3.5" />
                        <span>{t('checklists.title')}</span>
                        {totalCount > 0 && (
                            <span
                                data-testid="checklist-progress-label"
                                className="ml-0.5 rounded-full bg-[var(--bg-surface)] px-2 py-0.5 font-mono text-[11px] font-medium normal-case text-[var(--text-secondary)]"
                            >
                                {completedCount}/{totalCount}
                            </span>
                        )}
                        {expanded ? (
                            <ChevronDown className="size-3.5 print:hidden" />
                        ) : (
                            <ChevronRight className="size-3.5 print:hidden" />
                        )}
                    </button>
                    {canEdit && (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    onClick={() => {
                                        setExpanded(true);
                                        setAdding((prev) => !prev);
                                    }}
                                    data-testid="add-checklist-toggle"
                                    aria-label={t('issues.addChecklistItem')}
                                    aria-expanded={adding}
                                    className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)] print:hidden"
                                >
                                    {adding ? <X className="h-3.5 w-3.5" /> : <Plus className="h-3.5 w-3.5" />}
                                </Button>
                            </TooltipTrigger>
                            <TooltipContent>{t('issues.addChecklistItem')}</TooltipContent>
                        </Tooltip>
                    )}
                </div>

                {expanded && (
                    <>
                        {loading ? (
                            <div className="py-3 text-xs text-[var(--text-muted)]">{t('common.loading')}</div>
                        ) : items.length === 0 ? (
                            !adding && <p className="text-xs text-[var(--text-muted)]">{t('checklists.empty')}</p>
                        ) : (
                            <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={handleDragEnd}>
                                <SortableContext
                                    items={visibleItems.map((i) => i.id)}
                                    strategy={verticalListSortingStrategy}
                                >
                                    <div className="space-y-1.5">
                                        {visibleItems.map((item, idx) => (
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

                        {hasMore && (
                            <button
                                type="button"
                                data-testid="checklist-show-all-btn"
                                aria-expanded={showAll}
                                onClick={() => setShowAll((prev) => !prev)}
                                className="flex w-full cursor-pointer items-center gap-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 px-3 py-2 text-left text-xs font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)] print:hidden"
                            >
                                <span className="underline-offset-2 hover:underline">
                                    {t(showAll ? 'checklists.showLess' : 'checklists.showMore')}
                                </span>
                                <span className="font-normal text-[var(--text-muted)]">
                                    · {visibleItems.length} / {items.length}
                                </span>
                            </button>
                        )}

                        {canEdit && adding && (
                            <form
                                onSubmit={(e) => void handleAdd(e)}
                                data-inline-editing="true"
                                onKeyDown={(e) => {
                                    if (
                                        e.key === 'Escape' &&
                                        !document.querySelector('[data-radix-popper-content-wrapper]')
                                    ) {
                                        e.preventDefault();
                                        e.stopPropagation();
                                        setAdding(false);
                                    }
                                }}
                                className="flex flex-wrap items-center gap-1.5 pt-1 print:hidden"
                            >
                                <Input
                                    value={newTitle}
                                    onChange={(e) => setNewTitle(e.target.value)}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Escape') {
                                            e.preventDefault();
                                            e.stopPropagation();
                                            setAdding(false);
                                        }
                                    }}
                                    autoFocus
                                    placeholder={t('checklists.addPlaceholder')}
                                    className="h-8 flex-1 min-w-[160px] text-xs"
                                    data-testid="checklist-add-input"
                                />
                                {!compact && users.length > 0 && (
                                    <Select value={newAssigneeId} onValueChange={setNewAssigneeId}>
                                        <SelectTrigger
                                            className="h-8 w-36 text-xs"
                                            aria-label={t('checklists.assigneeLabel')}
                                        >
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
                    </>
                )}
            </section>
        </TooltipProvider>
    );
}
