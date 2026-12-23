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
import { Link, router } from '@inertiajs/react';
import {
    AlertTriangle,
    ArrowDown,
    ArrowUp,
    ArrowUpDown,
    Calendar,
    CalendarClock,
    ChevronDown,
    ChevronRight,
    Component,
    FolderKanban,
    Gauge,
    GripVertical,
    HelpCircle,
    Layers,
    Lock,
    Milestone,
    MoreHorizontal,
    Pin,
    PinOff,
    SlidersHorizontal,
    Tag,
    User as UserIcon,
    UserPlus,
    Users,
    Zap,
} from 'lucide-react';
import { type FormEvent, type ReactNode, useEffect, useMemo, useState } from 'react';
import { initials } from '@/components/boards/boardView';
import { PriorityIcon } from '@/components/icons/JiraIcons';
import { CustomFieldInput } from '@/components/issues/CustomFieldRenderer';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import {
    buildUserLayoutStorageKey,
    customFieldLayoutKey,
    type EffectiveDetailsField,
    isIssueDueDateOverdue,
    loadUserIssueLayout,
    resolveEffectiveIssueLayout,
    resolveProjectIssueLayout,
    saveUserIssueLayout,
    type UserIssueLayoutPreference,
} from '@/lib/issueLayout';
import type { IssueDetailDto, IssueMetadata, IssuePermissions } from '@/types/issue';
import type { CustomFieldDto } from '@/types/search';

export interface IssueDetailsSidebarFieldsProps {
    issue: IssueDetailDto;
    permissions: IssuePermissions;
    metadata: IssueMetadata;
    currentUserId: number | null;
    canAssignToMe: boolean;
    isEpic: boolean;
    isSubtask: boolean;
    isOverlay?: boolean;
    onClose?: () => void;
    onSelectIssue?: (target: { id: number; fullUrl: string }) => void;
    patchIssue: (data: Record<string, unknown>) => void;
    toggleRelation: (field: 'component_ids' | 'fix_version_ids' | 'affects_version_ids', id: number) => void;
    onCustomFieldsSaved: () => void;
    focusFieldRequest?: { key: string; nonce: number } | null;
}

function SidebarFieldHint({ text }: { text: string }) {
    return (
        <Tooltip>
            <TooltipTrigger asChild>
                <button
                    type="button"
                    aria-label={text}
                    onClick={(e) => e.stopPropagation()}
                    className="inline-flex cursor-help items-center justify-center rounded-full text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)]"
                >
                    <HelpCircle className="size-3" />
                </button>
            </TooltipTrigger>
            <TooltipContent className="max-w-xs leading-snug">{text}</TooltipContent>
        </Tooltip>
    );
}

function formatIsoDate(iso: string | null | undefined, locale: string): string {
    if (!iso) return '';
    const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso.trim());
    if (!match) return iso;
    const d = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
    if (Number.isNaN(d.getTime())) return iso;
    return new Intl.DateTimeFormat(locale === 'vi' ? 'vi-VN' : 'en-US', {
        month: 'short',
        day: 'numeric',
        year: 'numeric',
    }).format(d);
}

function formatCustomFieldDisplayValue(
    field: CustomFieldDto,
    value: unknown,
    users: IssueMetadata['users'],
    locale: string,
): string | null {
    if (value === null || value === undefined || value === '') return null;
    if (Array.isArray(value)) {
        if (value.length === 0) return null;
        return value
            .map((item) => (typeof item === 'string' || typeof item === 'number' ? String(item) : JSON.stringify(item)))
            .join(', ');
    }
    if (field.field_type === 'checkbox') {
        return value ? (locale === 'vi' ? 'Có' : 'Yes') : locale === 'vi' ? 'Không' : 'No';
    }
    if (field.field_type === 'user_picker') {
        const uid = Number(value);
        const match = users.find((u) => u.id === uid);
        if (match) return match.name;
        return typeof value === 'string' || typeof value === 'number' ? String(value) : null;
    }
    if (field.field_type === 'date' && typeof value === 'string') {
        return formatIsoDate(value, locale);
    }
    if (typeof value === 'boolean') return value ? 'Yes' : 'No';
    if (typeof value === 'string' || typeof value === 'number') {
        const text = String(value).trim();
        return text.length > 0 ? text : null;
    }
    return JSON.stringify(value);
}

interface FieldRowShellProps {
    field: EffectiveDetailsField;
    isFirst: boolean;
    isLast: boolean;
    shortcut?: string;
    shortcutLabel?: string;
    extraHoverActions?: ReactNode;
    onMoveUp?: () => void;
    onMoveDown?: () => void;
    onPin?: () => void;
    onUnpin?: () => void;
    dragHandleProps?: Record<string, unknown>;
    dragHandleRef?: (node: HTMLElement | null) => void;
    isDragging?: boolean;
    isEditing?: boolean;
    onCancelEdit?: () => void;
    elementId?: string;
    children: ReactNode;
}

function FieldRowShell({
    field,
    isFirst,
    isLast,
    shortcut,
    shortcutLabel,
    extraHoverActions,
    onMoveUp,
    onMoveDown,
    onPin,
    onUnpin,
    dragHandleProps,
    dragHandleRef,
    isDragging = false,
    isEditing = false,
    onCancelEdit,
    elementId,
    children,
}: FieldRowShellProps) {
    const { t } = useTranslation();
    const [menuOpen, setMenuOpen] = useState(false);

    const actionsVisibilityClass = menuOpen
        ? 'opacity-100'
        : 'opacity-0 group-hover/field:opacity-100 group-focus-within/field:opacity-100';

    return (
        <div
            id={elementId}
            data-testid={`details-field-row-${field.key}`}
            data-pinned={field.pinned ? 'true' : 'false'}
            data-pinned-by-admin={field.pinnedByAdmin ? 'true' : 'false'}
            data-inline-editing={isEditing ? 'true' : undefined}
            onKeyDown={
                isEditing
                    ? (e) => {
                          if (e.key === 'Escape' && !document.querySelector('[data-radix-popper-content-wrapper]')) {
                              e.preventDefault();
                              e.stopPropagation();
                              onCancelEdit?.();
                          }
                      }
                    : undefined
            }
            className={`group/field relative flex items-start justify-between gap-1.5 rounded-md px-2 py-1.5 transition-colors hover:bg-[var(--bg-hover)]/75 focus-within:bg-[var(--bg-hover)]/75 ${
                isDragging ? 'z-20 bg-[var(--bg-canvas)] shadow-md ring-1 ring-[var(--accent-primary)]/40' : ''
            }`}
        >
            <div className="min-w-0 flex-1">{children}</div>

            <div
                className={`mt-0.5 flex shrink-0 items-center gap-0.5 transition-opacity print:hidden ${actionsVisibilityClass}`}
            >
                {shortcut && (
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <kbd className="inline-flex h-5 min-w-5 select-none items-center justify-center rounded border border-[var(--border-default)] bg-[var(--bg-canvas)] px-1 font-mono text-[10px] font-medium text-[var(--text-muted)]">
                                {shortcut}
                            </kbd>
                        </TooltipTrigger>
                        <TooltipContent>
                            {shortcutLabel ?? t('issues.detailsSidebar.shortcutHint', { key: shortcut })}
                        </TooltipContent>
                    </Tooltip>
                )}

                {extraHoverActions}

                {field.pinned && dragHandleProps && (
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <button
                                ref={dragHandleRef}
                                type="button"
                                data-testid={`details-field-drag-${field.key}`}
                                aria-label={t('issues.detailsSidebar.dragToReorder')}
                                className="inline-flex size-5 cursor-grab items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)] active:cursor-grabbing"
                                {...dragHandleProps}
                            >
                                <GripVertical className="size-3.5" />
                            </button>
                        </TooltipTrigger>
                        <TooltipContent>{t('issues.detailsSidebar.dragToReorder')}</TooltipContent>
                    </Tooltip>
                )}

                <DropdownMenu open={menuOpen} onOpenChange={setMenuOpen}>
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <DropdownMenuTrigger asChild>
                                <button
                                    type="button"
                                    data-testid={`details-field-more-${field.key}`}
                                    aria-label={t('issues.detailsSidebar.moreActions')}
                                    className="inline-flex size-5 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]"
                                >
                                    <MoreHorizontal className="size-3.5" />
                                </button>
                            </DropdownMenuTrigger>
                        </TooltipTrigger>
                        <TooltipContent>{t('issues.detailsSidebar.moreActions')}</TooltipContent>
                    </Tooltip>
                    <DropdownMenuContent align="end" className="w-44 text-xs">
                        {field.pinned ? (
                            <>
                                {field.pinnedByAdmin ? (
                                    <DropdownMenuItem
                                        disabled
                                        data-testid={`details-field-pinned-admin-${field.key}`}
                                        className="gap-2 text-[var(--text-muted)]"
                                    >
                                        <Pin className="size-3.5" />
                                        <span>{t('issues.detailsSidebar.pinnedByAdmin')}</span>
                                    </DropdownMenuItem>
                                ) : (
                                    <DropdownMenuItem
                                        onSelect={() => onUnpin?.()}
                                        data-testid={`details-field-unpin-${field.key}`}
                                        className="gap-2"
                                    >
                                        <PinOff className="size-3.5 text-[var(--text-muted)]" />
                                        <span>{t('issues.detailsSidebar.unpin')}</span>
                                    </DropdownMenuItem>
                                )}
                                <DropdownMenuSeparator />
                                <DropdownMenuItem
                                    disabled={isFirst}
                                    onSelect={() => onMoveUp?.()}
                                    data-testid={`details-field-move-up-${field.key}`}
                                    className="gap-2"
                                >
                                    <ArrowUp className="size-3.5 text-[var(--text-muted)]" />
                                    <span>{t('issues.detailsSidebar.moveUp')}</span>
                                </DropdownMenuItem>
                                <DropdownMenuItem
                                    disabled={isLast}
                                    onSelect={() => onMoveDown?.()}
                                    data-testid={`details-field-move-down-${field.key}`}
                                    className="gap-2"
                                >
                                    <ArrowDown className="size-3.5 text-[var(--text-muted)]" />
                                    <span>{t('issues.detailsSidebar.moveDown')}</span>
                                </DropdownMenuItem>
                            </>
                        ) : (
                            <DropdownMenuItem
                                onSelect={() => onPin?.()}
                                data-testid={`details-field-pin-${field.key}`}
                                className="gap-2"
                            >
                                <Pin className="size-3.5 text-[var(--text-muted)]" />
                                <span>{t('issues.detailsSidebar.pin')}</span>
                            </DropdownMenuItem>
                        )}
                    </DropdownMenuContent>
                </DropdownMenu>
            </div>
        </div>
    );
}

function SortablePinnedFieldRow(props: Omit<FieldRowShellProps, 'dragHandleProps' | 'dragHandleRef' | 'isDragging'>) {
    const { attributes, listeners, setNodeRef, setActivatorNodeRef, transform, transition, isDragging } = useSortable({
        id: props.field.key,
    });
    const style = {
        transform: CSS.Transform.toString(transform),
        transition,
    };

    return (
        <div ref={setNodeRef} style={style}>
            <FieldRowShell
                {...props}
                dragHandleProps={{ ...attributes, ...listeners }}
                dragHandleRef={setActivatorNodeRef}
                isDragging={isDragging}
            />
        </div>
    );
}

export function IssueDetailsSidebarFields({
    issue,
    permissions,
    metadata,
    currentUserId,
    canAssignToMe,
    isEpic,
    isSubtask,
    isOverlay = false,
    onClose,
    onSelectIssue,
    patchIssue,
    toggleRelation,
    onCustomFieldsSaved,
    focusFieldRequest,
}: IssueDetailsSidebarFieldsProps) {
    const { t, locale } = useTranslation();

    const customFields = metadata.customFields ?? [];
    const customFieldByKey = useMemo(
        () => new Map(customFields.map((cf) => [customFieldLayoutKey(cf), cf])),
        [customFields],
    );

    const storageKey = useMemo(
        () => buildUserLayoutStorageKey(currentUserId, issue.project_id, issue.issue_type_id),
        [currentUserId, issue.project_id, issue.issue_type_id],
    );

    const [userPref, setUserPref] = useState<UserIssueLayoutPreference>(() => loadUserIssueLayout(storageKey));

    useEffect(() => {
        setUserPref(loadUserIssueLayout(storageKey));
    }, [storageKey]);

    const updateUserPref = (updater: (prev: UserIssueLayoutPreference) => UserIssueLayoutPreference) => {
        setUserPref((prev) => {
            const next = updater(prev);
            saveUserIssueLayout(storageKey, next);
            return next;
        });
    };

    const [editingField, setEditingField] = useState<string | null>(null);
    const [showEmptyUnpinned, setShowEmptyUnpinned] = useState(false);

    // Local drafts for inline inputs
    const [storyPointsDraft, setStoryPointsDraft] = useState(
        issue.story_points !== null ? String(issue.story_points) : '',
    );
    const [startDateDraft, setStartDateDraft] = useState(issue.start_date ?? '');
    const [dueDateDraft, setDueDateDraft] = useState(issue.due_date ?? '');
    const [newLabel, setNewLabel] = useState('');
    const [customDraft, setCustomDraft] = useState<Record<string, unknown>>({});
    const [customSaving, setCustomSaving] = useState<string | null>(null);
    const [customError, setCustomError] = useState<string | null>(null);

    useEffect(() => {
        setStoryPointsDraft(issue.story_points !== null ? String(issue.story_points) : '');
        setStartDateDraft(issue.start_date ?? '');
        setDueDateDraft(issue.due_date ?? '');
        setCustomDraft({});
        setCustomError(null);
        setEditingField(null);
    }, [issue.id, issue.story_points, issue.start_date, issue.due_date]);

    // Determine which field keys are eligible for this issue
    const availableKeys = useMemo(() => {
        const keys: string[] = ['assignee'];
        if (!isEpic && !isSubtask) keys.push('epic');
        keys.push('priority', 'labels', 'due_date', 'team', 'start_date');
        if (metadata.sprints && metadata.sprints.length > 0) keys.push('sprint');
        keys.push('story_points', 'reporter');
        if (metadata.components.length > 0) keys.push('components');
        if (metadata.versions.length > 0) keys.push('fix_versions', 'affects_versions');
        if (metadata.projects.length > 1) keys.push('placements');
        if (metadata.securityLevels && metadata.securityLevels.length > 0) keys.push('security_level');
        for (const cf of customFields) {
            keys.push(customFieldLayoutKey(cf));
        }
        return keys;
    }, [
        isEpic,
        isSubtask,
        metadata.sprints,
        metadata.components.length,
        metadata.versions.length,
        metadata.projects.length,
        metadata.securityLevels,
        customFields,
    ]);

    const projectLayout = useMemo(
        () => resolveProjectIssueLayout(issue.project.work_type_settings, issue.issue_type_id, customFields),
        [issue.project.work_type_settings, issue.issue_type_id, customFields],
    );

    const effectiveLayout = useMemo(
        () => resolveEffectiveIssueLayout(projectLayout, userPref, availableKeys),
        [projectLayout, userPref, availableKeys],
    );

    const isFieldPopulated = (key: string): boolean => {
        switch (key) {
            case 'assignee':
                return Boolean(issue.assignee_id && issue.assignee);
            case 'epic':
                return Boolean(issue.epic_id && issue.epic);
            case 'priority':
                return Boolean(issue.priority_id && issue.priority);
            case 'labels':
                return issue.labels.length > 0;
            case 'due_date':
                return Boolean(issue.due_date);
            case 'team':
                return Boolean(issue.team_id && issue.team);
            case 'start_date':
                return Boolean(issue.start_date);
            case 'sprint':
                return Boolean(issue.sprint_id && issue.sprint);
            case 'story_points':
                return issue.story_points !== null && issue.story_points !== undefined;
            case 'reporter':
                return Boolean(issue.reporter);
            case 'components':
                return issue.components.length > 0;
            case 'fix_versions':
                return issue.fix_versions.length > 0;
            case 'affects_versions':
                return issue.affects_versions.length > 0;
            case 'placements':
                return (issue.placements ?? []).length > 0;
            case 'security_level':
                return Boolean(issue.security_level_id);
            default: {
                const cf = customFieldByKey.get(key);
                if (!cf) return false;
                const val = issue.custom_fields?.[`cf_${cf.id}`];
                if (val === null || val === undefined || val === '') return false;
                if (Array.isArray(val)) return val.length > 0;
                return true;
            }
        }
    };

    // Focus/open a field requested via keyboard shortcut or More menu ("Add parent", "Add restriction")
    useEffect(() => {
        if (!focusFieldRequest || focusFieldRequest.nonce === 0) return;
        const targetKey = focusFieldRequest.key;
        if (!availableKeys.includes(targetKey)) return;
        const isUnpinned = effectiveLayout.unpinned.some((f) => f.key === targetKey);
        if (isUnpinned && !isFieldPopulated(targetKey)) {
            setShowEmptyUnpinned(true);
        }
        setEditingField(targetKey);
        window.setTimeout(() => {
            const el = document.querySelector<HTMLElement>(`[data-testid="details-field-row-${targetKey}"]`);
            el?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
        }, 40);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [focusFieldRequest?.key, focusFieldRequest?.nonce]);

    const sensors = useSensors(
        useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
        useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
    );

    const pinnedKeys = useMemo(() => effectiveLayout.pinned.map((f) => f.key), [effectiveLayout.pinned]);

    const handleDragEnd = (event: DragEndEvent) => {
        const { active, over } = event;
        if (!over || active.id === over.id) return;
        const oldIndex = pinnedKeys.indexOf(String(active.id));
        const newIndex = pinnedKeys.indexOf(String(over.id));
        if (oldIndex < 0 || newIndex < 0) return;
        const nextOrder = arrayMove(pinnedKeys, oldIndex, newIndex);
        updateUserPref((prev) => ({ ...prev, pinnedOrder: nextOrder }));
    };

    const movePinnedField = (key: string, delta: -1 | 1) => {
        const idx = pinnedKeys.indexOf(key);
        const nextIdx = idx + delta;
        if (idx < 0 || nextIdx < 0 || nextIdx >= pinnedKeys.length) return;
        const nextOrder = arrayMove(pinnedKeys, idx, nextIdx);
        updateUserPref((prev) => ({ ...prev, pinnedOrder: nextOrder }));
    };

    const pinFieldForUser = (key: string) => {
        updateUserPref((prev) => {
            const nextPinned = prev.pinnedFields.includes(key) ? prev.pinnedFields : [...prev.pinnedFields, key];
            const nextOrder = pinnedKeys.includes(key) ? pinnedKeys : [...pinnedKeys, key];
            return { pinnedFields: nextPinned, pinnedOrder: nextOrder };
        });
    };

    const unpinFieldForUser = (key: string) => {
        updateUserPref((prev) => ({
            pinnedFields: prev.pinnedFields.filter((k) => k !== key),
            pinnedOrder: prev.pinnedOrder.filter((k) => k !== key),
        }));
    };

    const addLabel = (e: FormEvent) => {
        e.preventDefault();
        const trimmed = newLabel.trim();
        if (!trimmed) return;
        const existing = issue.labels.map((l) => l.name);
        if (!existing.includes(trimmed)) {
            patchIssue({ labels: [...existing, trimmed] });
        }
        setNewLabel('');
    };

    const removeLabel = (name: string) => {
        patchIssue({ labels: issue.labels.map((l) => l.name).filter((n) => n !== name) });
    };

    const saveCustomField = async (cf: CustomFieldDto) => {
        const rawKey = `cf_${cf.id}`;
        if (!permissions.canEdit || customSaving) return;
        const value = Object.hasOwn(customDraft, rawKey) ? customDraft[rawKey] : issue.custom_fields?.[rawKey];
        setCustomSaving(rawKey);
        setCustomError(null);
        try {
            const response = await fetch(`/issues/${issue.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ custom_fields: { [rawKey]: value ?? null } }),
            });
            if (!response.ok || !response.headers.get('content-type')?.includes('application/json')) {
                const body = await response.json().catch(() => null);
                const details = [body?.errors?.custom_fields].flat()[0];
                throw new Error(typeof details === 'string' ? details : t('agile.board.updateFailed'));
            }
            setEditingField(null);
            onCustomFieldsSaved();
        } catch (err) {
            setCustomError(err instanceof Error ? err.message : t('agile.board.updateFailed'));
        } finally {
            setCustomSaving(null);
        }
    };

    const populatedUnpinned = effectiveLayout.unpinned.filter((f) => isFieldPopulated(f.key));
    const emptyUnpinned = effectiveLayout.unpinned.filter((f) => !isFieldPopulated(f.key));
    const visibleUnpinned = showEmptyUnpinned ? effectiveLayout.unpinned : populatedUnpinned;

    const renderFieldBody = (
        field: EffectiveDetailsField,
    ): {
        content: ReactNode;
        shortcut?: string;
        shortcutLabel?: string;
        extraHoverActions?: ReactNode;
        elementId?: string;
    } => {
        const isEditing = editingField === field.key;
        const key = field.key;

        switch (key) {
            case 'assignee': {
                const populated = Boolean(issue.assignee_id && issue.assignee);
                const extraHoverActions = canAssignToMe ? (
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <button
                                type="button"
                                data-testid="assign-to-me-btn"
                                aria-label={t('agile.board.assignToMe')}
                                onClick={(e) => {
                                    e.stopPropagation();
                                    if (currentUserId) patchIssue({ assignee_id: currentUserId });
                                }}
                                className="inline-flex size-5 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-subtle)] hover:text-[var(--accent-fg)]"
                            >
                                <UserPlus className="size-3.5" />
                            </button>
                        </TooltipTrigger>
                        <TooltipContent>{t('agile.board.assignToMe')}</TooltipContent>
                    </Tooltip>
                ) : undefined;

                if (isEditing && permissions.canAssign) {
                    return {
                        shortcut: 'A',
                        shortcutLabel: `${t('issues.assignee')} (A)`,
                        extraHoverActions,
                        content: (
                            <div className="space-y-1">
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('issues.assignee')}
                                </span>
                                <Select
                                    defaultOpen
                                    onOpenChange={(open) => {
                                        if (!open) setEditingField(null);
                                    }}
                                    value={issue.assignee_id ? String(issue.assignee_id) : 'unassigned'}
                                    onValueChange={(val) => {
                                        patchIssue({ assignee_id: val === 'unassigned' ? null : Number(val) });
                                        setEditingField(null);
                                    }}
                                >
                                    <SelectTrigger className="h-7 text-xs" data-testid="issue-assignee-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="unassigned">{t('globalCreate.unassigned')}</SelectItem>
                                        {metadata.users.map((u) => (
                                            <SelectItem key={u.id} value={String(u.id)}>
                                                {u.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        ),
                    };
                }

                return {
                    shortcut: permissions.canAssign ? 'A' : undefined,
                    shortcutLabel: `${t('issues.assignee')} (A)`,
                    extraHoverActions,
                    content:
                        populated && issue.assignee ? (
                            <button
                                type="button"
                                disabled={!permissions.canAssign}
                                data-testid="issue-assignee-select"
                                onClick={() => permissions.canAssign && setEditingField('assignee')}
                                className={`w-full text-left ${permissions.canAssign ? 'cursor-pointer' : 'cursor-default'}`}
                            >
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('issues.assignee')}
                                </span>
                                <span className="mt-0.5 flex items-center gap-2 text-xs font-medium text-[var(--text-primary)]">
                                    <Avatar className="size-5">
                                        {issue.assignee.avatar_url && (
                                            <AvatarImage src={issue.assignee.avatar_url} alt={issue.assignee.name} />
                                        )}
                                        <AvatarFallback className="text-[9px]">
                                            {initials(issue.assignee.name)}
                                        </AvatarFallback>
                                    </Avatar>
                                    <span className="truncate">{issue.assignee.name}</span>
                                </span>
                            </button>
                        ) : (
                            <button
                                type="button"
                                disabled={!permissions.canAssign}
                                data-testid="issue-assignee-select"
                                onClick={() => permissions.canAssign && setEditingField('assignee')}
                                className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                    permissions.canAssign
                                        ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                        : 'cursor-default'
                                }`}
                            >
                                <UserIcon className="size-3.5 shrink-0" />
                                <span className="truncate">{t('globalCreate.unassigned')}</span>
                            </button>
                        ),
                };
            }

            case 'epic': {
                const populated = Boolean(issue.epic_id && issue.epic);
                if (isEditing && permissions.canEdit) {
                    return {
                        elementId: 'issue-epic-section',
                        content: (
                            <div className="space-y-1">
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('issues.epicLink')}
                                </span>
                                <Select
                                    defaultOpen
                                    onOpenChange={(open) => {
                                        if (!open) setEditingField(null);
                                    }}
                                    value={issue.epic_id ? String(issue.epic_id) : 'none'}
                                    onValueChange={(val) => {
                                        patchIssue({ epic_id: val === 'none' ? null : Number(val) });
                                        setEditingField(null);
                                    }}
                                >
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('common.none')}</SelectItem>
                                        {metadata.epics.map((ep) => (
                                            <SelectItem key={ep.id} value={String(ep.id)}>
                                                {ep.key} — {ep.summary}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        ),
                    };
                }

                return {
                    elementId: 'issue-epic-section',
                    content:
                        populated && issue.epic ? (
                            <div className="space-y-0.5">
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('issues.epicLink')}
                                </span>
                                <div className="flex items-center gap-1.5">
                                    <Link
                                        href={`/browse/${issue.epic.key}`}
                                        onClick={(e) => {
                                            if (onSelectIssue) {
                                                e.preventDefault();
                                                onSelectIssue({
                                                    id: issue.epic!.id,
                                                    fullUrl: `/browse/${issue.epic!.key}`,
                                                });
                                            } else if (isOverlay) {
                                                onClose?.();
                                            }
                                        }}
                                        className="inline-flex min-w-0 items-center gap-1.5 rounded bg-[#EAE6FF] px-1.5 py-0.5 text-[11px] font-medium text-[#403294] hover:underline dark:bg-[#2E254D] dark:text-[#C0B6F2]"
                                    >
                                        <Zap className="size-3 shrink-0" />
                                        <span className="shrink-0 font-mono font-semibold">{issue.epic.key}</span>
                                        <span className="truncate">{issue.epic.summary}</span>
                                    </Link>
                                    {permissions.canEdit && (
                                        <button
                                            type="button"
                                            onClick={() => setEditingField('epic')}
                                            className="cursor-pointer text-[10px] text-[var(--text-muted)] opacity-0 transition-opacity hover:text-[var(--accent-fg)] group-hover/field:opacity-100"
                                        >
                                            {t('common.edit')}
                                        </button>
                                    )}
                                </div>
                            </div>
                        ) : (
                            <button
                                type="button"
                                disabled={!permissions.canEdit}
                                onClick={() => permissions.canEdit && setEditingField('epic')}
                                className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                    permissions.canEdit
                                        ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                        : 'cursor-default'
                                }`}
                            >
                                <Zap className="size-3.5 shrink-0" />
                                <span className="truncate">{t('issues.detailsSidebar.selectParent')}</span>
                            </button>
                        ),
                };
            }

            case 'priority': {
                if (isEditing && permissions.canEdit) {
                    return {
                        shortcut: 'P',
                        shortcutLabel: `${t('issues.priority')} (P)`,
                        content: (
                            <div className="space-y-1">
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('issues.priority')}
                                </span>
                                <Select
                                    defaultOpen
                                    onOpenChange={(open) => {
                                        if (!open) setEditingField(null);
                                    }}
                                    value={String(issue.priority_id)}
                                    onValueChange={(val) => {
                                        patchIssue({ priority_id: Number(val) });
                                        setEditingField(null);
                                    }}
                                >
                                    <SelectTrigger className="h-7 text-xs" data-testid="issue-priority-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {metadata.priorities.map((pr) => (
                                            <SelectItem key={pr.id} value={String(pr.id)}>
                                                <span className="inline-flex items-center gap-1.5">
                                                    <PriorityIcon slug={pr.slug} color={pr.color} size={13} />
                                                    <span>{pr.name}</span>
                                                </span>
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        ),
                    };
                }

                return {
                    shortcut: permissions.canEdit ? 'P' : undefined,
                    shortcutLabel: `${t('issues.priority')} (P)`,
                    content: issue.priority ? (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            data-testid="issue-priority-select"
                            onClick={() => permissions.canEdit && setEditingField('priority')}
                            className={`w-full text-left ${permissions.canEdit ? 'cursor-pointer' : 'cursor-default'}`}
                        >
                            <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                {t('issues.priority')}
                            </span>
                            <span className="mt-0.5 inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-primary)]">
                                <PriorityIcon slug={issue.priority.slug} color={issue.priority.color} size={14} />
                                <span>{issue.priority.name}</span>
                            </span>
                        </button>
                    ) : (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            data-testid="issue-priority-select"
                            onClick={() => permissions.canEdit && setEditingField('priority')}
                            className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                permissions.canEdit
                                    ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                    : 'cursor-default'
                            }`}
                        >
                            <ArrowUpDown className="size-3.5 shrink-0" />
                            <span className="truncate">{t('issues.detailsSidebar.selectPriority')}</span>
                        </button>
                    ),
                };
            }

            case 'labels': {
                const populated = issue.labels.length > 0;
                if (isEditing && permissions.canEdit) {
                    return {
                        shortcut: 'L',
                        shortcutLabel: `${t('issues.labels')} (L)`,
                        content: (
                            <div className="space-y-1.5">
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('issues.labels')}
                                </span>
                                {populated && (
                                    <div className="flex flex-wrap gap-1">
                                        {issue.labels.map((l) => (
                                            <Badge key={l.id} variant="outline" className="gap-1 text-[10px]">
                                                <span>{l.name}</span>
                                                <button
                                                    type="button"
                                                    onClick={() => removeLabel(l.name)}
                                                    className="cursor-pointer hover:text-[var(--danger-fg)]"
                                                >
                                                    ×
                                                </button>
                                            </Badge>
                                        ))}
                                    </div>
                                )}
                                <form onSubmit={addLabel} className="flex gap-1">
                                    <Input
                                        autoFocus
                                        value={newLabel}
                                        onChange={(e) => setNewLabel(e.target.value)}
                                        onKeyDown={(e) => {
                                            if (e.key === 'Escape') {
                                                e.preventDefault();
                                                e.stopPropagation();
                                                setNewLabel('');
                                                setEditingField(null);
                                            }
                                        }}
                                        onBlur={() => {
                                            if (!newLabel.trim()) setEditingField(null);
                                        }}
                                        placeholder={t('ui.addLabelPlaceholder')}
                                        className="h-7 text-xs"
                                    />
                                </form>
                            </div>
                        ),
                    };
                }

                return {
                    shortcut: permissions.canEdit ? 'L' : undefined,
                    shortcutLabel: `${t('issues.labels')} (L)`,
                    content: populated ? (
                        <div
                            onClick={() => permissions.canEdit && setEditingField('labels')}
                            className={permissions.canEdit ? 'cursor-pointer' : undefined}
                        >
                            <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                {t('issues.labels')}
                            </span>
                            <div className="mt-1 flex flex-wrap gap-1">
                                {issue.labels.map((l) => (
                                    <Badge key={l.id} variant="outline" className="gap-1 text-[10px]">
                                        <span>{l.name}</span>
                                        {permissions.canEdit && (
                                            <button
                                                type="button"
                                                onClick={(e) => {
                                                    e.stopPropagation();
                                                    removeLabel(l.name);
                                                }}
                                                className="cursor-pointer hover:text-[var(--danger-fg)]"
                                            >
                                                ×
                                            </button>
                                        )}
                                    </Badge>
                                ))}
                            </div>
                        </div>
                    ) : (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            onClick={() => permissions.canEdit && setEditingField('labels')}
                            className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                permissions.canEdit
                                    ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                    : 'cursor-default'
                            }`}
                        >
                            <Tag className="size-3.5 shrink-0" />
                            <span className="truncate">{t('issues.detailsSidebar.addLabels')}</span>
                        </button>
                    ),
                };
            }

            case 'due_date': {
                const populated = Boolean(issue.due_date);
                const overdue = isIssueDueDateOverdue(issue.due_date, issue.status.category);
                const formatted = formatIsoDate(issue.due_date, locale);

                if (isEditing && permissions.canEdit) {
                    return {
                        shortcut: 'F',
                        shortcutLabel: `${t('issues.dueDate')} (F)`,
                        content: (
                            <div className="space-y-1">
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('issues.dueDate')}
                                </span>
                                <Input
                                    type="date"
                                    autoFocus
                                    value={dueDateDraft}
                                    onChange={(e) => {
                                        setDueDateDraft(e.target.value);
                                        patchIssue({ due_date: e.target.value || null });
                                    }}
                                    onBlur={() => setEditingField(null)}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Escape' || e.key === 'Enter') {
                                            e.preventDefault();
                                            e.stopPropagation();
                                            setEditingField(null);
                                        }
                                    }}
                                    className="h-7 text-xs"
                                />
                            </div>
                        ),
                    };
                }

                return {
                    shortcut: permissions.canEdit ? 'F' : undefined,
                    shortcutLabel: `${t('issues.dueDate')} (F)`,
                    content: populated ? (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            onClick={() => permissions.canEdit && setEditingField('due_date')}
                            className={`w-full text-left ${permissions.canEdit ? 'cursor-pointer' : 'cursor-default'}`}
                        >
                            <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                {t('issues.dueDate')}
                            </span>
                            {overdue ? (
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <span
                                            data-testid="issue-due-date-overdue"
                                            className="mt-1 inline-flex items-center gap-1 rounded border border-red-400/80 bg-red-50/80 px-1.5 py-0.5 text-xs font-medium text-red-700 dark:border-red-500/60 dark:bg-red-950/40 dark:text-red-300"
                                        >
                                            <AlertTriangle className="size-3.5 shrink-0" />
                                            <span>{formatted}</span>
                                        </span>
                                    </TooltipTrigger>
                                    <TooltipContent>
                                        {t('issues.detailsSidebar.overdueSince', { date: formatted })}
                                    </TooltipContent>
                                </Tooltip>
                            ) : (
                                <span className="mt-0.5 inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-primary)]">
                                    <CalendarClock className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                    <span>{formatted}</span>
                                </span>
                            )}
                        </button>
                    ) : (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            onClick={() => permissions.canEdit && setEditingField('due_date')}
                            className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                permissions.canEdit
                                    ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                    : 'cursor-default'
                            }`}
                        >
                            <CalendarClock className="size-3.5 shrink-0" />
                            <span className="truncate">{t('issues.detailsSidebar.setDueDate')}</span>
                        </button>
                    ),
                };
            }

            case 'team': {
                const populated = Boolean(issue.team_id && issue.team);
                if (isEditing && permissions.canAssign) {
                    return {
                        content: (
                            <div className="space-y-1">
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('issues.team')}
                                </span>
                                <Select
                                    defaultOpen
                                    onOpenChange={(open) => {
                                        if (!open) setEditingField(null);
                                    }}
                                    value={issue.team_id ? String(issue.team_id) : 'none'}
                                    onValueChange={(val) => {
                                        patchIssue({ team_id: val === 'none' ? null : Number(val) });
                                        setEditingField(null);
                                    }}
                                >
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('globalCreate.noTeam')}</SelectItem>
                                        {metadata.teams.map((tm) => (
                                            <SelectItem key={tm.id} value={String(tm.id)}>
                                                @{tm.handle}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        ),
                    };
                }

                return {
                    content:
                        populated && issue.team ? (
                            <button
                                type="button"
                                disabled={!permissions.canAssign}
                                onClick={() => permissions.canAssign && setEditingField('team')}
                                className={`w-full text-left ${permissions.canAssign ? 'cursor-pointer' : 'cursor-default'}`}
                            >
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('issues.team')}
                                </span>
                                <span className="mt-0.5 inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-primary)]">
                                    <Users className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                    <span>@{issue.team.handle}</span>
                                </span>
                            </button>
                        ) : (
                            <button
                                type="button"
                                disabled={!permissions.canAssign}
                                onClick={() => permissions.canAssign && setEditingField('team')}
                                className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                    permissions.canAssign
                                        ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                        : 'cursor-default'
                                }`}
                            >
                                <Users className="size-3.5 shrink-0" />
                                <span className="truncate">{t('issues.detailsSidebar.selectTeam')}</span>
                            </button>
                        ),
                };
            }

            case 'start_date': {
                const populated = Boolean(issue.start_date);
                const formatted = formatIsoDate(issue.start_date, locale);
                if (isEditing && permissions.canEdit) {
                    return {
                        content: (
                            <div className="space-y-1">
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('issues.startDate')}
                                </span>
                                <Input
                                    type="date"
                                    autoFocus
                                    value={startDateDraft}
                                    onChange={(e) => {
                                        setStartDateDraft(e.target.value);
                                        patchIssue({ start_date: e.target.value || null });
                                    }}
                                    onBlur={() => setEditingField(null)}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Escape' || e.key === 'Enter') {
                                            e.preventDefault();
                                            e.stopPropagation();
                                            setEditingField(null);
                                        }
                                    }}
                                    className="h-7 text-xs"
                                />
                            </div>
                        ),
                    };
                }

                return {
                    content: populated ? (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            onClick={() => permissions.canEdit && setEditingField('start_date')}
                            className={`w-full text-left ${permissions.canEdit ? 'cursor-pointer' : 'cursor-default'}`}
                        >
                            <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                {t('issues.startDate')}
                            </span>
                            <span className="mt-0.5 inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-primary)]">
                                <Calendar className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                <span>{formatted}</span>
                            </span>
                        </button>
                    ) : (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            onClick={() => permissions.canEdit && setEditingField('start_date')}
                            className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                permissions.canEdit
                                    ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                    : 'cursor-default'
                            }`}
                        >
                            <Calendar className="size-3.5 shrink-0" />
                            <span className="truncate">{t('issues.detailsSidebar.setStartDate')}</span>
                        </button>
                    ),
                };
            }

            case 'sprint': {
                const populated = Boolean(issue.sprint_id && issue.sprint);
                if (isEditing && permissions.canEdit) {
                    return {
                        content: (
                            <div className="space-y-1">
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('ui.sprintLabel')}
                                </span>
                                <Select
                                    defaultOpen
                                    onOpenChange={(open) => {
                                        if (!open) setEditingField(null);
                                    }}
                                    value={issue.sprint_id ? String(issue.sprint_id) : 'none'}
                                    onValueChange={(val) => {
                                        patchIssue({ sprint_id: val === 'none' ? null : Number(val) });
                                        setEditingField(null);
                                    }}
                                >
                                    <SelectTrigger className="h-7 text-xs" data-testid="issue-sprint-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('common.none')}</SelectItem>
                                        {(metadata.sprints ?? []).map((sp) => (
                                            <SelectItem key={sp.id} value={String(sp.id)}>
                                                {sp.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        ),
                    };
                }

                return {
                    content:
                        populated && issue.sprint ? (
                            <button
                                type="button"
                                disabled={!permissions.canEdit}
                                data-testid="issue-sprint-select"
                                onClick={() => permissions.canEdit && setEditingField('sprint')}
                                className={`w-full text-left ${permissions.canEdit ? 'cursor-pointer' : 'cursor-default'}`}
                            >
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {t('ui.sprintLabel')}
                                </span>
                                <span className="mt-0.5 inline-flex items-center gap-1.5 text-xs font-medium text-[var(--accent-fg)]">
                                    <Layers className="size-3.5 shrink-0" />
                                    <span className="truncate">{issue.sprint.name}</span>
                                </span>
                            </button>
                        ) : (
                            <button
                                type="button"
                                disabled={!permissions.canEdit}
                                data-testid="issue-sprint-select"
                                onClick={() => permissions.canEdit && setEditingField('sprint')}
                                className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                    permissions.canEdit
                                        ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                        : 'cursor-default'
                                }`}
                            >
                                <Layers className="size-3.5 shrink-0" />
                                <span className="truncate">{t('issues.detailsSidebar.selectSprint')}</span>
                            </button>
                        ),
                };
            }

            case 'story_points': {
                const populated = issue.story_points !== null && issue.story_points !== undefined;
                if (isEditing && permissions.canEdit) {
                    return {
                        content: (
                            <div className="space-y-1">
                                <span className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-muted)]">
                                    <span>{t('issues.storyPoints')}</span>
                                    <SidebarFieldHint text={t('issues.storyPointsTooltip')} />
                                </span>
                                <Input
                                    type="number"
                                    step="0.5"
                                    min="0"
                                    autoFocus
                                    value={storyPointsDraft}
                                    onChange={(e) => setStoryPointsDraft(e.target.value)}
                                    onBlur={() => {
                                        const val = storyPointsDraft.trim();
                                        const next = val ? Number(val) : null;
                                        if (next !== issue.story_points) {
                                            patchIssue({ story_points: next });
                                        }
                                        setEditingField(null);
                                    }}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Enter') {
                                            (e.target as HTMLInputElement).blur();
                                        }
                                        if (e.key === 'Escape') {
                                            e.preventDefault();
                                            e.stopPropagation();
                                            setStoryPointsDraft(
                                                issue.story_points !== null ? String(issue.story_points) : '',
                                            );
                                            setEditingField(null);
                                        }
                                    }}
                                    className="h-7 text-xs"
                                />
                            </div>
                        ),
                    };
                }

                return {
                    content: populated ? (
                        <div>
                            <span className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-muted)]">
                                <span>{t('issues.storyPoints')}</span>
                                <SidebarFieldHint text={t('issues.storyPointsTooltip')} />
                            </span>
                            <button
                                type="button"
                                disabled={!permissions.canEdit}
                                onClick={() => permissions.canEdit && setEditingField('story_points')}
                                className={`block w-full text-left ${permissions.canEdit ? 'cursor-pointer' : 'cursor-default'}`}
                            >
                                <span className="mt-0.5 block">
                                    <Badge variant="outline" className="font-mono text-[11px] font-semibold">
                                        {issue.story_points}
                                    </Badge>
                                </span>
                            </button>
                        </div>
                    ) : (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            onClick={() => permissions.canEdit && setEditingField('story_points')}
                            className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                permissions.canEdit
                                    ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                    : 'cursor-default'
                            }`}
                        >
                            <Gauge className="size-3.5 shrink-0" />
                            <span className="truncate">{t('issues.detailsSidebar.addStoryPoints')}</span>
                        </button>
                    ),
                };
            }

            case 'reporter': {
                return {
                    content: (
                        <div>
                            <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                {t('issues.reporter')}
                            </span>
                            <span className="mt-0.5 flex items-center gap-2 text-xs font-medium text-[var(--text-primary)]">
                                <Avatar className="size-5">
                                    {issue.reporter.avatar_url && (
                                        <AvatarImage src={issue.reporter.avatar_url} alt={issue.reporter.name} />
                                    )}
                                    <AvatarFallback className="text-[9px]">
                                        {initials(issue.reporter.name)}
                                    </AvatarFallback>
                                </Avatar>
                                <span className="truncate">{issue.reporter.name}</span>
                            </span>
                        </div>
                    ),
                };
            }

            case 'components':
            case 'fix_versions':
            case 'affects_versions': {
                const isComp = key === 'components';
                const isFix = key === 'fix_versions';
                const items = isComp ? metadata.components : metadata.versions;
                const selected = isComp ? issue.components : isFix ? issue.fix_versions : issue.affects_versions;
                const relationField = isComp
                    ? ('component_ids' as const)
                    : isFix
                      ? ('fix_version_ids' as const)
                      : ('affects_version_ids' as const);
                const label = isComp
                    ? t('issues.components')
                    : isFix
                      ? t('issues.fixVersions')
                      : t('issues.affectsVersions');
                const placeholder = isComp
                    ? t('issues.detailsSidebar.addComponents')
                    : isFix
                      ? t('issues.detailsSidebar.addFixVersions')
                      : t('issues.detailsSidebar.addAffectsVersions');
                const IconComp = isComp ? Component : Milestone;

                if (isEditing && permissions.canEdit) {
                    return {
                        content: (
                            <div className="space-y-1.5">
                                <div className="flex items-center justify-between gap-2">
                                    <span className="text-[11px] font-medium text-[var(--text-muted)]">{label}</span>
                                    <button
                                        type="button"
                                        onClick={() => setEditingField(null)}
                                        className="cursor-pointer text-[10px] font-medium text-[var(--accent-fg)] hover:underline"
                                    >
                                        {t('common.done')}
                                    </button>
                                </div>
                                <div className="flex flex-wrap gap-1">
                                    {items.map((item) => {
                                        const active = selected.some((s) => s.id === item.id);
                                        return (
                                            <button
                                                key={item.id}
                                                type="button"
                                                onClick={() => toggleRelation(relationField, item.id)}
                                                className={`cursor-pointer rounded border px-1.5 py-0.5 text-[10px] transition-colors ${
                                                    active
                                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] font-semibold text-[var(--accent-fg)]'
                                                        : 'border-[var(--border-default)] text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                                                }`}
                                            >
                                                {item.name}
                                            </button>
                                        );
                                    })}
                                </div>
                            </div>
                        ),
                    };
                }

                return {
                    content:
                        selected.length > 0 ? (
                            <button
                                type="button"
                                disabled={!permissions.canEdit}
                                onClick={() => permissions.canEdit && setEditingField(key)}
                                className={`w-full text-left ${permissions.canEdit ? 'cursor-pointer' : 'cursor-default'}`}
                            >
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">{label}</span>
                                <div className="mt-1 flex flex-wrap gap-1">
                                    {selected.map((item) => (
                                        <Badge key={item.id} variant="outline" className="text-[10px]">
                                            {item.name}
                                        </Badge>
                                    ))}
                                </div>
                            </button>
                        ) : (
                            <button
                                type="button"
                                disabled={!permissions.canEdit}
                                onClick={() => permissions.canEdit && setEditingField(key)}
                                className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                    permissions.canEdit
                                        ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                        : 'cursor-default'
                                }`}
                            >
                                <IconComp className="size-3.5 shrink-0" />
                                <span className="truncate">{placeholder}</span>
                            </button>
                        ),
                };
            }

            case 'placements': {
                const placements = issue.placements ?? [];
                const availableProjects = metadata.projects.filter(
                    (p) => p.id !== issue.project_id && !placements.some((pl) => pl.project_id === p.id),
                );
                if (isEditing && permissions.canEdit) {
                    return {
                        content: (
                            <div className="space-y-1.5">
                                <span className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-muted)]">
                                    <span>{t('planning.multiHomingProjects')}</span>
                                    <SidebarFieldHint text={t('planning.multiHomingProjectsTooltip')} />
                                </span>
                                {placements.length > 0 && (
                                    <div className="flex flex-wrap gap-1">
                                        {placements.map((pl) => (
                                            <Badge key={pl.id} variant="outline" className="gap-1 text-[10px]">
                                                <span>
                                                    {pl.project_key} · {pl.project_name}
                                                </span>
                                                <button
                                                    type="button"
                                                    onClick={() =>
                                                        router.delete(
                                                            `/issues/${issue.id}/placements/${pl.project_id}`,
                                                            { preserveScroll: true },
                                                        )
                                                    }
                                                    className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                    aria-label={t('common.remove')}
                                                >
                                                    ×
                                                </button>
                                            </Badge>
                                        ))}
                                    </div>
                                )}
                                <Select
                                    defaultOpen
                                    onOpenChange={(open) => {
                                        if (!open) setEditingField(null);
                                    }}
                                    value=""
                                    onValueChange={(val) => {
                                        if (!val) return;
                                        router.post(
                                            `/issues/${issue.id}/placements`,
                                            { project_id: Number(val) },
                                            { preserveScroll: true },
                                        );
                                        setEditingField(null);
                                    }}
                                >
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue placeholder={t('planning.addPlacement')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {availableProjects.map((p) => (
                                            <SelectItem key={p.id} value={String(p.id)}>
                                                {p.key} · {p.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        ),
                    };
                }

                return {
                    content:
                        placements.length > 0 ? (
                            <div
                                onClick={() => permissions.canEdit && setEditingField('placements')}
                                className={permissions.canEdit ? 'cursor-pointer' : undefined}
                            >
                                <span className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-muted)]">
                                    <span>{t('planning.multiHomingProjects')}</span>
                                    <SidebarFieldHint text={t('planning.multiHomingProjectsTooltip')} />
                                </span>
                                <div className="mt-1 flex flex-wrap gap-1">
                                    {placements.map((pl) => (
                                        <Badge key={pl.id} variant="outline" className="gap-1 text-[10px]">
                                            <span>
                                                {pl.project_key} · {pl.project_name}
                                            </span>
                                            {permissions.canEdit && (
                                                <button
                                                    type="button"
                                                    onClick={(e) => {
                                                        e.stopPropagation();
                                                        router.delete(
                                                            `/issues/${issue.id}/placements/${pl.project_id}`,
                                                            { preserveScroll: true },
                                                        );
                                                    }}
                                                    className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                    aria-label={t('common.remove')}
                                                >
                                                    ×
                                                </button>
                                            )}
                                        </Badge>
                                    ))}
                                </div>
                            </div>
                        ) : (
                            <button
                                type="button"
                                disabled={!permissions.canEdit}
                                onClick={() => permissions.canEdit && setEditingField('placements')}
                                className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                    permissions.canEdit
                                        ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                        : 'cursor-default'
                                }`}
                            >
                                <FolderKanban className="size-3.5 shrink-0" />
                                <span className="truncate">{t('planning.addPlacement')}</span>
                            </button>
                        ),
                };
            }

            case 'security_level': {
                const levels = metadata.securityLevels ?? [];
                const activeLevel =
                    issue.security_level ?? levels.find((lv) => lv.id === issue.security_level_id) ?? null;

                if (isEditing && permissions.canEdit) {
                    return {
                        elementId: 'issue-security-level-section',
                        content: (
                            <div className="space-y-1">
                                <span className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-muted)]">
                                    <span>{t('search.admin.securityLevel')}</span>
                                    <SidebarFieldHint text={t('issues.securityLevelTooltip')} />
                                </span>
                                <Select
                                    defaultOpen
                                    onOpenChange={(open) => {
                                        if (!open) setEditingField(null);
                                    }}
                                    value={issue.security_level_id ? String(issue.security_level_id) : 'none'}
                                    onValueChange={(val) => {
                                        patchIssue({ security_level_id: val === 'none' ? null : Number(val) });
                                        setEditingField(null);
                                    }}
                                >
                                    <SelectTrigger className="h-7 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('search.admin.noSecurityLevel')}</SelectItem>
                                        {levels.map((lv) => (
                                            <SelectItem key={lv.id} value={String(lv.id)}>
                                                {lv.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        ),
                    };
                }

                return {
                    elementId: 'issue-security-level-section',
                    content: activeLevel ? (
                        <div>
                            <span className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-muted)]">
                                <span>{t('search.admin.securityLevel')}</span>
                                <SidebarFieldHint text={t('issues.securityLevelTooltip')} />
                            </span>
                            <button
                                type="button"
                                disabled={!permissions.canEdit}
                                onClick={() => permissions.canEdit && setEditingField('security_level')}
                                className={`block w-full text-left ${permissions.canEdit ? 'cursor-pointer' : 'cursor-default'}`}
                            >
                                <span className="mt-0.5 inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-primary)]">
                                    <Lock className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                    <span>{activeLevel.name}</span>
                                </span>
                            </button>
                        </div>
                    ) : (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            onClick={() => permissions.canEdit && setEditingField('security_level')}
                            className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                permissions.canEdit
                                    ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                    : 'cursor-default'
                            }`}
                        >
                            <Lock className="size-3.5 shrink-0" />
                            <span className="truncate">{t('issues.detailsSidebar.setSecurityLevel')}</span>
                        </button>
                    ),
                };
            }

            default: {
                const cf = customFieldByKey.get(key);
                if (!cf) return { content: null };
                const rawKey = `cf_${cf.id}`;
                const savedVal = issue.custom_fields?.[rawKey];
                const displayVal = formatCustomFieldDisplayValue(cf, savedVal, metadata.users, locale);

                if (isEditing && permissions.canEdit) {
                    const currentVal = Object.hasOwn(customDraft, rawKey) ? customDraft[rawKey] : savedVal;
                    return {
                        content: (
                            <div className="space-y-1.5">
                                <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                    {cf.name}
                                    {cf.is_required && <span className="ml-0.5 text-rose-500">*</span>}
                                </span>
                                <CustomFieldInput
                                    field={cf}
                                    value={currentVal}
                                    users={metadata.users}
                                    disabled={customSaving === rawKey}
                                    onChange={(val) => setCustomDraft((prev) => ({ ...prev, [rawKey]: val }))}
                                />
                                {customError && <p className="text-[11px] text-[var(--danger-fg)]">{customError}</p>}
                                <div className="flex items-center justify-end gap-1">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="h-6 px-2 text-[11px]"
                                        onClick={() => {
                                            setEditingField(null);
                                            setCustomError(null);
                                        }}
                                    >
                                        {t('common.cancel')}
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        className="h-6 px-2 text-[11px]"
                                        disabled={customSaving === rawKey}
                                        onClick={() => void saveCustomField(cf)}
                                    >
                                        {customSaving === rawKey ? t('common.saving') : t('common.save')}
                                    </Button>
                                </div>
                            </div>
                        ),
                    };
                }

                return {
                    content: displayVal ? (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            onClick={() => permissions.canEdit && setEditingField(key)}
                            className={`w-full text-left ${permissions.canEdit ? 'cursor-pointer' : 'cursor-default'}`}
                        >
                            <span className="block text-[11px] font-medium text-[var(--text-muted)]">
                                {cf.name}
                                {cf.is_required && <span className="ml-0.5 text-rose-500">*</span>}
                            </span>
                            <span className="mt-0.5 block truncate text-xs font-medium text-[var(--text-primary)]">
                                {displayVal}
                            </span>
                        </button>
                    ) : (
                        <button
                            type="button"
                            disabled={!permissions.canEdit}
                            onClick={() => permissions.canEdit && setEditingField(key)}
                            className={`flex w-full items-center gap-2 py-0.5 text-left text-xs text-[var(--text-muted)] ${
                                permissions.canEdit
                                    ? 'cursor-pointer hover:text-[var(--text-primary)]'
                                    : 'cursor-default'
                            }`}
                        >
                            <SlidersHorizontal className="size-3.5 shrink-0" />
                            <span className="truncate">{t('issues.detailsSidebar.addField', { name: cf.name })}</span>
                        </button>
                    ),
                };
            }
        }
    };

    return (
        <div className="space-y-0.5" data-testid="issue-details-sidebar-fields">
            {/* Pinned section (Admin-pinned + User-pinned) with DnD reorder */}
            <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={handleDragEnd}>
                <SortableContext items={pinnedKeys} strategy={verticalListSortingStrategy}>
                    <div className="space-y-0.5" data-testid="details-pinned-fields">
                        {effectiveLayout.pinned.map((field, index) => {
                            const rendered = renderFieldBody(field);
                            if (!rendered.content) return null;
                            return (
                                <SortablePinnedFieldRow
                                    key={field.key}
                                    field={field}
                                    isFirst={index === 0}
                                    isLast={index === effectiveLayout.pinned.length - 1}
                                    shortcut={rendered.shortcut}
                                    shortcutLabel={rendered.shortcutLabel}
                                    extraHoverActions={rendered.extraHoverActions}
                                    isEditing={editingField === field.key}
                                    onCancelEdit={() => {
                                        setEditingField(null);
                                        setCustomError(null);
                                    }}
                                    elementId={rendered.elementId}
                                    onMoveUp={() => movePinnedField(field.key, -1)}
                                    onMoveDown={() => movePinnedField(field.key, 1)}
                                    onUnpin={() => unpinFieldForUser(field.key)}
                                >
                                    {rendered.content}
                                </SortablePinnedFieldRow>
                            );
                        })}
                    </div>
                </SortableContext>
            </DndContext>

            {/* Thin horizontal divider between Pinned and Unpinned ("Hide when empty") fields */}
            {visibleUnpinned.length > 0 && effectiveLayout.pinned.length > 0 && (
                <div data-testid="details-pinned-divider" className="my-2 border-t border-[var(--border-subtle)]" />
            )}

            {/* Unpinned / Hide-when-empty section */}
            {visibleUnpinned.length > 0 && (
                <div className="space-y-0.5" data-testid="details-unpinned-fields">
                    {visibleUnpinned.map((field) => {
                        const rendered = renderFieldBody(field);
                        if (!rendered.content) return null;
                        return (
                            <FieldRowShell
                                key={field.key}
                                field={field}
                                isFirst
                                isLast
                                shortcut={rendered.shortcut}
                                shortcutLabel={rendered.shortcutLabel}
                                extraHoverActions={rendered.extraHoverActions}
                                isEditing={editingField === field.key}
                                onCancelEdit={() => {
                                    setEditingField(null);
                                    setCustomError(null);
                                }}
                                elementId={rendered.elementId}
                                onPin={() => pinFieldForUser(field.key)}
                            >
                                {rendered.content}
                            </FieldRowShell>
                        );
                    })}
                </div>
            )}

            {/* Subtle toggle to reveal empty Hide-when-empty fields */}
            {emptyUnpinned.length > 0 && (
                <div className="pt-1 print:hidden">
                    <button
                        type="button"
                        data-testid="details-toggle-empty-fields-btn"
                        onClick={() => setShowEmptyUnpinned((prev) => !prev)}
                        className="inline-flex cursor-pointer items-center gap-1 rounded px-2 py-1 text-[11px] font-medium text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    >
                        {showEmptyUnpinned ? (
                            <>
                                <ChevronDown className="size-3" />
                                <span>{t('issues.detailsSidebar.hideEmptyFields')}</span>
                            </>
                        ) : (
                            <>
                                <ChevronRight className="size-3" />
                                <span>
                                    {t('issues.detailsSidebar.showMoreFields', { count: emptyUnpinned.length })}
                                </span>
                            </>
                        )}
                    </button>
                </div>
            )}
        </div>
    );
}
