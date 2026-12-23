import { Link, router } from '@inertiajs/react';
import { CheckCircle2, CircleDashed, ExternalLink, Loader2, Plus, ZoomIn, ZoomOut } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { AvailableTransitionDto, WorkflowDto } from '@/types/board';
import type { IssueTypeDto, StatusCategory, StatusDto } from '@/types/issue';

export interface IssueWorkflowPayload {
    workflow: WorkflowDto | null;
    issue_type: IssueTypeDto;
    current_status: StatusDto;
    available_transitions: AvailableTransitionDto[];
    all_statuses: StatusDto[];
    can_manage: boolean;
    edit_url: string;
}

export function StatusCategoryIcon({
    category,
    className = 'size-3.5',
}: {
    category: StatusCategory;
    className?: string;
}) {
    if (category === 'done') {
        return <CheckCircle2 className={`${className} shrink-0 text-[#1F845A] dark:text-emerald-400`} />;
    }
    if (category === 'in_progress') {
        return (
            <svg
                viewBox="0 0 16 16"
                fill="none"
                aria-hidden="true"
                className={`${className} shrink-0 text-[#1868DB] dark:text-blue-400`}
            >
                <circle cx="8" cy="8" r="6" stroke="currentColor" strokeWidth="1.75" />
                <path d="M8 2a6 6 0 0 1 0 12V2Z" fill="currentColor" />
            </svg>
        );
    }
    return <CircleDashed className={`${className} shrink-0 text-[#6B6E76] dark:text-slate-400`} />;
}

export function statusBarToneClass(category: StatusCategory): string {
    if (category === 'done') {
        return 'bg-emerald-50/95 border-emerald-200/80 dark:bg-emerald-950/35 dark:border-emerald-900/60';
    }
    if (category === 'in_progress') {
        return 'bg-blue-50/95 border-blue-200/80 dark:bg-blue-950/35 dark:border-blue-900/60';
    }
    return 'bg-slate-100/85 border-[var(--border-subtle)] dark:bg-slate-900/60 dark:border-[var(--border-subtle)]';
}

export function statusButtonToneClass(category: StatusCategory): string {
    if (category === 'done') {
        return 'border-emerald-300/90 bg-emerald-100/90 text-emerald-900 hover:bg-emerald-200/70 dark:border-emerald-800 dark:bg-emerald-950/75 dark:text-emerald-100 dark:hover:bg-emerald-900/70';
    }
    if (category === 'in_progress') {
        return 'border-blue-300/90 bg-blue-100/90 text-blue-900 hover:bg-blue-200/70 dark:border-blue-800 dark:bg-blue-950/75 dark:text-blue-100 dark:hover:bg-blue-900/70';
    }
    return 'border-slate-300/90 bg-white/90 text-slate-800 hover:bg-slate-200/60 dark:border-slate-700 dark:bg-slate-800/80 dark:text-slate-100 dark:hover:bg-slate-800';
}

export function statusLozengeToneClass(category: StatusCategory): string {
    if (category === 'done') {
        return 'border-emerald-300/80 bg-emerald-100/80 text-emerald-900 dark:border-emerald-800/80 dark:bg-emerald-950/70 dark:text-emerald-200';
    }
    if (category === 'in_progress') {
        return 'border-blue-300/80 bg-blue-100/80 text-blue-900 dark:border-blue-800/80 dark:bg-blue-950/70 dark:text-blue-200';
    }
    return 'border-slate-300/80 bg-slate-100 text-slate-800 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200';
}

function CategorySwatch({ category }: { category: StatusCategory }) {
    const color =
        category === 'done'
            ? 'bg-[#1F845A] dark:bg-emerald-400'
            : category === 'in_progress'
              ? 'bg-[#1868DB] dark:bg-blue-400'
              : 'bg-[#6B6E76] dark:bg-slate-400';
    return <span className={`inline-block size-2.5 shrink-0 rounded-xs ${color}`} />;
}

export function AddStatusModal({
    issueId,
    open,
    onOpenChange,
    statuses,
    onSaved,
}: {
    issueId: number;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    statuses: StatusDto[];
    onSaved?: () => void;
}) {
    const { t } = useTranslation();
    const [loading, setLoading] = useState(false);
    const [allStatuses, setAllStatuses] = useState<StatusDto[]>(statuses);
    const [workflowStatusIds, setWorkflowStatusIds] = useState<Set<number>>(new Set());
    const [query, setQuery] = useState('');
    const [selectedExistingId, setSelectedExistingId] = useState<number | null>(null);
    const [category, setCategory] = useState<StatusCategory>('in_progress');
    const [submitting, setSubmitting] = useState(false);
    const [error, setError] = useState('');

    useEffect(() => {
        if (!open) return;
        setQuery('');
        setSelectedExistingId(null);
        setCategory('in_progress');
        setError('');
        setAllStatuses(statuses);
        let cancelled = false;
        setLoading(true);
        void fetch(`/issues/${issueId}/workflow`, { headers: { Accept: 'application/json' } })
            .then((res) => (res.ok ? res.json() : null))
            .then((data: IssueWorkflowPayload | null) => {
                if (cancelled || !data) return;
                if (Array.isArray(data.all_statuses)) {
                    setAllStatuses(data.all_statuses);
                }
                const wfIds = new Set<number>((data.workflow?.statuses ?? []).map((ws) => ws.status_id));
                setWorkflowStatusIds(wfIds);
            })
            .catch(() => {})
            .finally(() => {
                if (!cancelled) setLoading(false);
            });
        return () => {
            cancelled = true;
        };
    }, [open, issueId, statuses]);

    const trimmedQuery = query.trim();
    const filteredStatuses = useMemo(() => {
        const lower = trimmedQuery.toLowerCase();
        return allStatuses.filter((st) => !lower || st.name.toLowerCase().includes(lower));
    }, [allStatuses, trimmedQuery]);

    const exactMatch = useMemo(() => {
        const lower = trimmedQuery.toLowerCase();
        return allStatuses.find((st) => st.name.trim().toLowerCase() === lower) ?? null;
    }, [allStatuses, trimmedQuery]);

    const creatingNew = Boolean(trimmedQuery && !exactMatch && selectedExistingId === null);

    const submit = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!selectedExistingId && !trimmedQuery) return;
        setError('');
        setSubmitting(true);
        try {
            const body = selectedExistingId
                ? { status_id: selectedExistingId }
                : exactMatch
                  ? { status_id: exactMatch.id }
                  : { name: trimmedQuery, category };

            const res = await fetch(`/issues/${issueId}/workflow/statuses`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify(body),
            });
            const data = await res.json().catch(() => null);
            if (!res.ok) {
                const firstErr =
                    data?.errors && typeof data.errors === 'object'
                        ? Object.values(data.errors).flat().join(' ')
                        : data?.message;
                setError(firstErr || t('issues.statusActions.statusSaveFailed'));
                return;
            }
            const statusName = data?.status?.name ?? trimmedQuery;
            toast.success(t('issues.statusActions.statusAddedToast', { name: statusName }));
            onOpenChange(false);
            if (onSaved) {
                onSaved();
            } else {
                router.reload({ preserveUrl: true });
            }
        } catch {
            setError(t('issues.statusActions.statusSaveFailed'));
        } finally {
            setSubmitting(false);
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-md" data-testid="add-status-modal">
                <DialogHeader>
                    <DialogTitle>{t('issues.statusActions.addStatus')}</DialogTitle>
                    <DialogDescription>{t('issues.statusActions.addStatusDesc')}</DialogDescription>
                </DialogHeader>
                <form onSubmit={(e) => void submit(e)} className="space-y-4">
                    <div className="space-y-1.5">
                        <Label htmlFor={`add-status-input-${issueId}`}>
                            {t('issues.statusActions.statusNameLabel')}
                        </Label>
                        <Input
                            id={`add-status-input-${issueId}`}
                            value={query}
                            onChange={(e) => {
                                setQuery(e.target.value);
                                setSelectedExistingId(null);
                                if (error) setError('');
                            }}
                            placeholder={t('issues.statusActions.searchOrCreatePlaceholder')}
                            data-testid="add-status-name-input"
                            maxLength={80}
                            autoFocus
                        />
                    </div>

                    <div className="space-y-1.5">
                        <div className="flex items-center justify-between text-[11px] font-medium text-[var(--text-muted)]">
                            <span>{t('issues.statusActions.existingStatuses')}</span>
                            {loading && <Loader2 className="h-3 w-3 animate-spin" />}
                        </div>
                        <div className="max-h-44 divide-y divide-[var(--border-subtle)] overflow-y-auto rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)]">
                            {filteredStatuses.map((st) => {
                                const inWorkflow = workflowStatusIds.has(st.id);
                                const isSelected = selectedExistingId === st.id;
                                return (
                                    <button
                                        key={st.id}
                                        type="button"
                                        disabled={inWorkflow}
                                        data-testid={`add-status-option-${st.id}`}
                                        onClick={() => {
                                            setSelectedExistingId(st.id);
                                            setQuery(st.name);
                                            setError('');
                                        }}
                                        className={`flex w-full items-center justify-between gap-2 px-2.5 py-2 text-left text-xs transition-colors ${
                                            inWorkflow
                                                ? 'cursor-not-allowed opacity-50'
                                                : isSelected
                                                  ? 'bg-[var(--accent-subtle)]'
                                                  : 'cursor-pointer hover:bg-[var(--bg-hover)]'
                                        }`}
                                    >
                                        <span
                                            className={`inline-flex items-center gap-1.5 rounded border px-2 py-0.5 text-xs font-medium ${statusLozengeToneClass(st.category)}`}
                                        >
                                            <StatusCategoryIcon category={st.category} className="size-3" />
                                            <span>{st.name}</span>
                                        </span>
                                        {inWorkflow && (
                                            <span className="text-[10px] text-[var(--text-muted)]">
                                                {t('issues.statusActions.alreadyInWorkflow')}
                                            </span>
                                        )}
                                    </button>
                                );
                            })}
                            {creatingNew && (
                                <div className="flex items-center gap-2 bg-[var(--bg-surface)] px-2.5 py-2 text-xs text-[var(--accent-fg)]">
                                    <Plus className="size-3.5 shrink-0" />
                                    <span className="font-medium">
                                        {t('issues.statusActions.createNewStatus', { name: trimmedQuery })}
                                    </span>
                                </div>
                            )}
                        </div>
                    </div>

                    {creatingNew && (
                        <div className="space-y-1.5">
                            <Label>{t('issues.statusActions.categoryLabel')}</Label>
                            <Select value={category} onValueChange={(val) => setCategory(val as StatusCategory)}>
                                <SelectTrigger className="h-9 text-xs" data-testid="add-status-category-select">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="to_do">
                                        <span className="inline-flex items-center gap-2">
                                            <CategorySwatch category="to_do" />
                                            <span>{t('issues.statusActions.categoryToDo')}</span>
                                        </span>
                                    </SelectItem>
                                    <SelectItem value="in_progress">
                                        <span className="inline-flex items-center gap-2">
                                            <CategorySwatch category="in_progress" />
                                            <span>{t('issues.statusActions.categoryInProgress')}</span>
                                        </span>
                                    </SelectItem>
                                    <SelectItem value="done">
                                        <span className="inline-flex items-center gap-2">
                                            <CategorySwatch category="done" />
                                            <span>{t('issues.statusActions.categoryDone')}</span>
                                        </span>
                                    </SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                    )}

                    {error && (
                        <p role="alert" className="text-xs text-[var(--danger-fg)]">
                            {error}
                        </p>
                    )}

                    <div className="flex items-center justify-end gap-2 pt-2">
                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)} disabled={submitting}>
                            {t('common.cancel')}
                        </Button>
                        <Button
                            type="submit"
                            disabled={submitting || (!selectedExistingId && !trimmedQuery)}
                            data-testid="add-status-submit-btn"
                        >
                            {submitting ? t('common.saving') : t('common.add')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

export function EditStatusModal({
    open,
    onOpenChange,
    statuses,
    initialStatusId,
    onSaved,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    statuses: StatusDto[];
    initialStatusId: number;
    onSaved?: () => void;
}) {
    const { t } = useTranslation();
    const [selectedId, setSelectedId] = useState<string>(String(initialStatusId));
    const selectedStatus = useMemo(
        () => statuses.find((st) => String(st.id) === selectedId) ?? statuses[0] ?? null,
        [statuses, selectedId],
    );
    const [name, setName] = useState(selectedStatus?.name ?? '');
    const [category, setCategory] = useState<StatusCategory>(selectedStatus?.category ?? 'to_do');
    const [submitting, setSubmitting] = useState(false);
    const [error, setError] = useState('');

    useEffect(() => {
        if (!open) return;
        const target = statuses.find((st) => st.id === initialStatusId) ?? statuses[0] ?? null;
        if (target) {
            setSelectedId(String(target.id));
            setName(target.name);
            setCategory(target.category);
        }
        setError('');
    }, [open, initialStatusId, statuses]);

    const handleSelectStatus = (nextId: string) => {
        setSelectedId(nextId);
        const target = statuses.find((st) => String(st.id) === nextId);
        if (target) {
            setName(target.name);
            setCategory(target.category);
        }
        setError('');
    };

    const submit = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!selectedStatus || !name.trim()) return;
        setError('');
        setSubmitting(true);
        try {
            const res = await fetch(`/organizations/statuses/${selectedStatus.id}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    name: name.trim(),
                    category,
                }),
            });
            const data = await res.json().catch(() => null);
            if (!res.ok) {
                const firstErr =
                    data?.errors && typeof data.errors === 'object'
                        ? Object.values(data.errors).flat().join(' ')
                        : data?.message;
                setError(firstErr || t('issues.statusActions.statusSaveFailed'));
                return;
            }
            toast.success(t('issues.statusActions.statusUpdatedToast', { name: data?.name ?? name.trim() }));
            onOpenChange(false);
            if (onSaved) {
                onSaved();
            } else {
                router.reload({ preserveUrl: true });
            }
        } catch {
            setError(t('issues.statusActions.statusSaveFailed'));
        } finally {
            setSubmitting(false);
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-md" data-testid="edit-status-modal">
                <DialogHeader>
                    <DialogTitle>{t('issues.statusActions.editStatus')}</DialogTitle>
                    <DialogDescription>{t('issues.statusActions.editStatusNote')}</DialogDescription>
                </DialogHeader>
                <form onSubmit={(e) => void submit(e)} className="space-y-4">
                    <div className="space-y-1.5">
                        <Label>{t('issues.statusActions.editStatusSelectLabel')}</Label>
                        <Select value={selectedId} onValueChange={handleSelectStatus}>
                            <SelectTrigger className="h-9 text-xs" data-testid="edit-status-select">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {statuses.map((st) => (
                                    <SelectItem key={st.id} value={String(st.id)}>
                                        <span
                                            className={`inline-flex items-center gap-1.5 rounded border px-2 py-0.5 text-xs font-medium ${statusLozengeToneClass(st.category)}`}
                                        >
                                            <StatusCategoryIcon category={st.category} className="size-3" />
                                            <span>{st.name}</span>
                                        </span>
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>

                    <div className="space-y-1.5">
                        <Label htmlFor="edit-status-name-input">{t('issues.statusActions.editStatusNameLabel')}</Label>
                        <Input
                            id="edit-status-name-input"
                            value={name}
                            onChange={(e) => {
                                setName(e.target.value);
                                if (error) setError('');
                            }}
                            data-testid="edit-status-name-input"
                            maxLength={80}
                            required
                        />
                    </div>

                    <div className="space-y-1.5">
                        <Label>{t('issues.statusActions.categoryLabel')}</Label>
                        <Select value={category} onValueChange={(val) => setCategory(val as StatusCategory)}>
                            <SelectTrigger className="h-9 text-xs" data-testid="edit-status-category-select">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="to_do">
                                    <span className="inline-flex items-center gap-2">
                                        <CategorySwatch category="to_do" />
                                        <span>{t('issues.statusActions.categoryToDo')}</span>
                                    </span>
                                </SelectItem>
                                <SelectItem value="in_progress">
                                    <span className="inline-flex items-center gap-2">
                                        <CategorySwatch category="in_progress" />
                                        <span>{t('issues.statusActions.categoryInProgress')}</span>
                                    </span>
                                </SelectItem>
                                <SelectItem value="done">
                                    <span className="inline-flex items-center gap-2">
                                        <CategorySwatch category="done" />
                                        <span>{t('issues.statusActions.categoryDone')}</span>
                                    </span>
                                </SelectItem>
                            </SelectContent>
                        </Select>
                    </div>

                    {error && (
                        <p role="alert" className="text-xs text-[var(--danger-fg)]">
                            {error}
                        </p>
                    )}

                    <div className="flex items-center justify-end gap-2 pt-2">
                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)} disabled={submitting}>
                            {t('common.cancel')}
                        </Button>
                        <Button
                            type="submit"
                            disabled={submitting || !selectedStatus || !name.trim()}
                            data-testid="edit-status-submit-btn"
                        >
                            {submitting ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

export function ViewWorkflowModal({
    issueId,
    projectId,
    issueType,
    currentStatus,
    open,
    onOpenChange,
}: {
    issueId: number;
    projectId: number;
    issueType: IssueTypeDto;
    currentStatus: StatusDto;
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const { t } = useTranslation();
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState('');
    const [payload, setPayload] = useState<IssueWorkflowPayload | null>(null);
    const [showLabels, setShowLabels] = useState(false);
    const [zoom, setZoom] = useState(100);

    useEffect(() => {
        if (!open) return;
        let cancelled = false;
        setLoading(true);
        setError('');
        void fetch(`/issues/${issueId}/workflow`, { headers: { Accept: 'application/json' } })
            .then((res) => (res.ok ? res.json() : Promise.reject(new Error('load failed'))))
            .then((data: IssueWorkflowPayload) => {
                if (!cancelled) setPayload(data);
            })
            .catch(() => {
                if (!cancelled) setError(t('issues.statusActions.workflowLoadFailed'));
            })
            .finally(() => {
                if (!cancelled) setLoading(false);
            });
        return () => {
            cancelled = true;
        };
    }, [open, issueId, t]);

    const workflow = payload?.workflow ?? null;
    const nodes = workflow?.statuses ?? [];
    const transitions = workflow?.transitions ?? [];

    const laidOutNodes = useMemo(() => {
        if (nodes.length === 0) return [];
        const hasStoredCoords = nodes.some((n) => n.pos_x !== 0 || n.pos_y !== 0);
        return nodes.map((n, index) => {
            const x = hasStoredCoords ? Math.max(120, n.pos_x) : 160 + index * 200;
            const y = hasStoredCoords ? Math.max(90, n.pos_y) : 130;
            return { ...n, x, y };
        });
    }, [nodes]);

    const nodeByStatusId = useMemo(() => new Map(laidOutNodes.map((n) => [n.status_id, n])), [laidOutNodes]);

    const globalTargetIds = useMemo(
        () => new Set(transitions.filter((tr) => tr.from_status_id === null).map((tr) => tr.to_status_id)),
        [transitions],
    );

    const explicitTransitions = useMemo(
        () =>
            transitions.filter(
                (tr) =>
                    tr.from_status_id !== null &&
                    nodeByStatusId.has(tr.from_status_id) &&
                    nodeByStatusId.has(tr.to_status_id),
            ),
        [transitions, nodeByStatusId],
    );

    const canvasWidth = useMemo(() => {
        const maxX = laidOutNodes.reduce((acc, n) => Math.max(acc, n.x), 480);
        return Math.max(640, maxX + 180);
    }, [laidOutNodes]);

    const canvasHeight = useMemo(() => {
        const maxY = laidOutNodes.reduce((acc, n) => Math.max(acc, n.y), 200);
        return Math.max(280, maxY + 120);
    }, [laidOutNodes]);

    const initialNode = laidOutNodes.find((n) => n.is_initial) ?? laidOutNodes[0] ?? null;
    const editUrl = payload?.edit_url ?? `/organizations/workflows?project_id=${projectId}`;
    const targetStatuses = useMemo(() => {
        const seen = new Set<number>();
        const list: StatusDto[] = [];
        for (const tr of payload?.available_transitions ?? []) {
            if (!tr.allowed || seen.has(tr.to_status.id)) continue;
            seen.add(tr.to_status.id);
            list.push(tr.to_status);
        }
        return list;
    }, [payload]);

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-4xl" data-testid="view-workflow-modal">
                <DialogHeader>
                    <DialogTitle className="flex items-center gap-2 text-base">
                        <IssueTypeIcon slug={issueType.slug} icon={issueType.icon} color={issueType.color} size={18} />
                        <span>{t('issues.statusActions.workflowModalTitle', { type: issueType.name })}</span>
                        {workflow?.name && (
                            <span className="text-xs font-normal text-[var(--text-muted)]">· {workflow.name}</span>
                        )}
                    </DialogTitle>
                </DialogHeader>

                <div className="space-y-4">
                    <div className="grid gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('issues.statusActions.currentStatus')}
                            </p>
                            <span
                                className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1 text-xs font-semibold ${statusLozengeToneClass(currentStatus.category)}`}
                            >
                                <StatusCategoryIcon category={currentStatus.category} className="size-3.5" />
                                <span>{currentStatus.name}</span>
                            </span>
                        </div>
                        <div className="space-y-1.5">
                            <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('issues.statusActions.canMoveTo')}
                            </p>
                            {targetStatuses.length > 0 ? (
                                <div className="flex flex-wrap gap-1.5">
                                    {targetStatuses.map((st) => (
                                        <span
                                            key={st.id}
                                            className={`inline-flex items-center gap-1.5 rounded border px-2 py-0.5 text-xs font-medium ${statusLozengeToneClass(st.category)}`}
                                        >
                                            <StatusCategoryIcon category={st.category} className="size-3" />
                                            <span>{st.name}</span>
                                        </span>
                                    ))}
                                </div>
                            ) : (
                                <p className="text-xs text-[var(--text-muted)]">
                                    {loading ? t('common.loading') : t('issues.statusActions.noAvailableTransitions')}
                                </p>
                            )}
                        </div>
                    </div>

                    <div className="relative overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)]">
                        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-surface)]/70 px-3 py-2 text-xs">
                            <label className="inline-flex cursor-pointer items-center gap-2">
                                <Checkbox
                                    checked={showLabels}
                                    onCheckedChange={(checked) => setShowLabels(Boolean(checked))}
                                />
                                <span>{t('issues.statusActions.showTransitionLabels')}</span>
                            </label>
                            <div className="flex items-center gap-1.5">
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    className="h-7 w-7"
                                    onClick={() => setZoom((z) => Math.max(60, z - 15))}
                                    aria-label={t('issues.statusActions.zoomOut')}
                                >
                                    <ZoomOut className="size-3.5" />
                                </Button>
                                <span className="w-10 text-center font-mono text-[11px] text-[var(--text-muted)]">
                                    {zoom}%
                                </span>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    className="h-7 w-7"
                                    onClick={() => setZoom((z) => Math.min(140, z + 15))}
                                    aria-label={t('issues.statusActions.zoomIn')}
                                >
                                    <ZoomIn className="size-3.5" />
                                </Button>
                            </div>
                        </div>

                        {loading ? (
                            <div className="flex h-64 items-center justify-center gap-2 text-xs text-[var(--text-muted)]">
                                <Loader2 className="size-4 animate-spin" />
                                <span>{t('common.loading')}</span>
                            </div>
                        ) : error ? (
                            <div className="flex h-64 items-center justify-center text-xs text-[var(--danger-fg)]">
                                {error}
                            </div>
                        ) : (
                            <div className="max-h-[420px] overflow-auto p-4">
                                <div
                                    style={{
                                        width: `${(canvasWidth * zoom) / 100}px`,
                                        height: `${(canvasHeight * zoom) / 100}px`,
                                    }}
                                >
                                    <svg
                                        width={canvasWidth}
                                        height={canvasHeight}
                                        viewBox={`0 0 ${canvasWidth} ${canvasHeight}`}
                                        style={{
                                            transform: `scale(${zoom / 100})`,
                                            transformOrigin: 'top left',
                                        }}
                                        data-testid="workflow-graph-svg"
                                    >
                                        <defs>
                                            <marker
                                                id="wf-arrow"
                                                viewBox="0 0 10 10"
                                                refX="9"
                                                refY="5"
                                                markerWidth="6"
                                                markerHeight="6"
                                                orient="auto-start-reverse"
                                            >
                                                <path d="M 0 1 L 10 5 L 0 9 z" fill="#64748b" />
                                            </marker>
                                        </defs>

                                        {initialNode && (
                                            <g>
                                                <circle
                                                    cx={Math.max(36, initialNode.x - 95)}
                                                    cy={initialNode.y}
                                                    r="12"
                                                    fill="#0f172a"
                                                />
                                                <text
                                                    x={Math.max(36, initialNode.x - 95)}
                                                    y={initialNode.y + 26}
                                                    textAnchor="middle"
                                                    fontSize="9"
                                                    fontWeight="700"
                                                    fill="#64748b"
                                                >
                                                    {t('issues.statusActions.startNode')}
                                                </text>
                                                <line
                                                    x1={Math.max(48, initialNode.x - 83)}
                                                    y1={initialNode.y}
                                                    x2={initialNode.x - 68}
                                                    y2={initialNode.y}
                                                    stroke="#64748b"
                                                    strokeWidth="1.5"
                                                    markerEnd="url(#wf-arrow)"
                                                />
                                            </g>
                                        )}

                                        {explicitTransitions.map((tr) => {
                                            const from = nodeByStatusId.get(tr.from_status_id!);
                                            const to = nodeByStatusId.get(tr.to_status_id);
                                            if (!from || !to) return null;
                                            const dx = to.x - from.x;
                                            const dy = to.y - from.y;
                                            const startX = dx >= 0 ? from.x + 64 : from.x - 64;
                                            const endX = dx >= 0 ? to.x - 68 : to.x + 68;
                                            const midX = (startX + endX) / 2;
                                            const curveOffset = Math.abs(dy) < 20 ? -24 : 0;
                                            const midY = (from.y + to.y) / 2 + curveOffset;
                                            const path = `M ${startX} ${from.y} Q ${midX} ${midY} ${endX} ${to.y}`;
                                            return (
                                                <g key={tr.id}>
                                                    <path
                                                        d={path}
                                                        fill="none"
                                                        stroke="#94a3b8"
                                                        strokeWidth="1.5"
                                                        markerEnd="url(#wf-arrow)"
                                                    />
                                                    {showLabels && (
                                                        <text
                                                            x={midX}
                                                            y={midY - 6}
                                                            textAnchor="middle"
                                                            fontSize="10"
                                                            fill="#475569"
                                                        >
                                                            {tr.name}
                                                        </text>
                                                    )}
                                                </g>
                                            );
                                        })}

                                        {laidOutNodes.map((node) => {
                                            const isCurrent = node.status_id === currentStatus.id;
                                            const isGlobal = globalTargetIds.has(node.status_id);
                                            const fill =
                                                node.status.category === 'done'
                                                    ? '#dcfce7'
                                                    : node.status.category === 'in_progress'
                                                      ? '#dbeafe'
                                                      : '#f1f5f9';
                                            const stroke = isCurrent
                                                ? '#1868DB'
                                                : node.status.category === 'done'
                                                  ? '#86efac'
                                                  : node.status.category === 'in_progress'
                                                    ? '#93c5fd'
                                                    : '#cbd5e1';
                                            const textFill =
                                                node.status.category === 'done'
                                                    ? '#14532d'
                                                    : node.status.category === 'in_progress'
                                                      ? '#1e3a8a'
                                                      : '#1e293b';
                                            return (
                                                <g key={node.id}>
                                                    {isGlobal && (
                                                        <g>
                                                            <rect
                                                                x={node.x - 24}
                                                                y={node.y - 60}
                                                                width="48"
                                                                height="18"
                                                                rx="9"
                                                                fill="#1e293b"
                                                            />
                                                            <text
                                                                x={node.x}
                                                                y={node.y - 48}
                                                                textAnchor="middle"
                                                                fontSize="9"
                                                                fontWeight="600"
                                                                fill="#ffffff"
                                                            >
                                                                {t('issues.statusActions.anyTransition')}
                                                            </text>
                                                            <line
                                                                x1={node.x}
                                                                y1={node.y - 42}
                                                                x2={node.x}
                                                                y2={node.y - 24}
                                                                stroke="#64748b"
                                                                strokeWidth="1.5"
                                                                markerEnd="url(#wf-arrow)"
                                                            />
                                                        </g>
                                                    )}
                                                    <rect
                                                        x={node.x - 64}
                                                        y={node.y - 20}
                                                        width="128"
                                                        height="40"
                                                        rx="8"
                                                        fill={fill}
                                                        stroke={stroke}
                                                        strokeWidth={isCurrent ? 2.5 : 1.5}
                                                    />
                                                    <text
                                                        x={node.x}
                                                        y={node.y + 4}
                                                        textAnchor="middle"
                                                        fontSize="11"
                                                        fontWeight="700"
                                                        fill={textFill}
                                                    >
                                                        {node.status.name.length > 16
                                                            ? `${node.status.name.slice(0, 15)}…`
                                                            : node.status.name}
                                                    </text>
                                                </g>
                                            );
                                        })}
                                    </svg>
                                </div>
                            </div>
                        )}
                    </div>
                </div>

                <div className="flex items-center justify-between gap-2 pt-2">
                    {payload?.can_manage ? (
                        <Button variant="outline" size="sm" asChild>
                            <Link
                                href={editUrl}
                                onClick={() => onOpenChange(false)}
                                data-testid="view-workflow-edit-link"
                                className="gap-1.5 text-xs"
                            >
                                <span>{t('issues.statusActions.editWorkflow')}</span>
                                <ExternalLink className="size-3" />
                            </Link>
                        </Button>
                    ) : (
                        <span />
                    )}
                    <Button type="button" onClick={() => onOpenChange(false)}>
                        {t('common.close')}
                    </Button>
                </div>
            </DialogContent>
        </Dialog>
    );
}
