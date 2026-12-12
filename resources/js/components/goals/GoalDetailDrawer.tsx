import { Link, router } from '@inertiajs/react';
import {
    ExternalLink,
    FolderKanban,
    Layers,
    Link2,
    Pencil,
    Plus,
    RefreshCw,
    Search,
    Target,
    Trash2,
    Unlink,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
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
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import { cn } from '@/lib/utils';
import type { UserSummary } from '@/types/auth';
import type {
    GoalDto,
    GoalEntityType,
    GoalLevel,
    GoalLinkableTargetsDto,
    GoalLinkDto,
    GoalStatus,
    KeyResultDto,
    KeyResultMetricType,
} from '@/types/views';
import { goalLevelLabelKey, goalProgressBarClass, goalStatusBadgeClass, goalStatusLabelKey } from './GoalTree';

async function extractErrorMessage(res: Response, fallback: string): Promise<string> {
    try {
        const data = (await res.json()) as {
            message?: string;
            errors?: Record<string, string | string[]>;
        };
        if (data.errors) {
            const first = Object.values(data.errors)[0];
            if (Array.isArray(first) && first[0]) return first[0];
            if (typeof first === 'string' && first) return first;
        }
        if (data.message) return data.message;
    } catch {
        // ignore non-json responses
    }
    return fallback;
}

function formatKrValue(value: number, metricType: KeyResultMetricType): string {
    const rounded = Math.round(value * 100) / 100;
    switch (metricType) {
        case 'percentage':
            return `${rounded}%`;
        case 'currency':
            return `$${rounded.toLocaleString()}`;
        case 'boolean':
            return rounded >= 1 ? 'Yes' : 'No';
        case 'number':
            return `${rounded}`;
    }
}

function LinkRow({
    link,
    canEdit,
    onUnlink,
    busy,
}: {
    link: GoalLinkDto;
    canEdit: boolean;
    onUnlink: (linkId: number) => void;
    busy: boolean;
}) {
    const { t } = useTranslation();
    const entity = link.entity;
    const typeLabel =
        link.entity_type === 'project'
            ? t('views.goals.entityProject')
            : link.entity_type === 'epic'
              ? t('views.goals.entityEpic')
              : t('views.goals.entityIssue');

    return (
        <div
            className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2 text-xs"
            data-testid={`goal-link-row-${link.id}`}
        >
            <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                    <Badge variant="outline" className="text-[10px]">
                        {typeLabel}
                    </Badge>
                    {entity ? (
                        <>
                            <span className="font-mono text-[11px] font-medium text-[var(--text-secondary)]">
                                {entity.key_or_code}
                            </span>
                            {entity.url ? (
                                <Link
                                    href={entity.url}
                                    className="truncate font-medium text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline"
                                >
                                    {entity.title}
                                </Link>
                            ) : (
                                <span className="truncate font-medium text-[var(--text-primary)]">{entity.title}</span>
                            )}
                            {entity.status_label && (
                                <Badge variant="default" className="text-[10px]">
                                    {entity.status_label}
                                </Badge>
                            )}
                        </>
                    ) : (
                        <span className="text-[var(--text-muted)]">#{link.entity_id}</span>
                    )}
                </div>
            </div>
            <div className="flex shrink-0 items-center gap-2">
                {entity && (
                    <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[11px] font-semibold tabular-nums text-[var(--text-secondary)]">
                        {Math.round(entity.progress_percent * 10) / 10}%
                    </span>
                )}
                {canEdit && (
                    <Button
                        type="button"
                        size="icon"
                        variant="ghost"
                        disabled={busy}
                        onClick={() => onUnlink(link.id)}
                        aria-label={t('common.remove')}
                        data-testid={`unlink-work-${link.id}`}
                        className="h-6 w-6 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                    >
                        <Unlink className="h-3.5 w-3.5" />
                    </Button>
                )}
            </div>
        </div>
    );
}

export function GoalDetailPanel({
    goal,
    members,
    linkableTargets,
    availableParents = [],
    projects = [],
    childGoals,
    onMutated,
    onDeleted,
    showOpenFullLink = false,
}: {
    goal: GoalDto;
    members: UserSummary[];
    linkableTargets: GoalLinkableTargetsDto;
    availableParents?: { id: number; title: string; level: GoalLevel; timeframe: string }[];
    projects?: { id: number; key: string; name: string }[];
    childGoals?: GoalDto[];
    onMutated?: () => void;
    onDeleted?: () => void;
    showOpenFullLink?: boolean;
}) {
    const { t } = useTranslation();
    const reload = onMutated ?? (() => router.reload());

    const [recalculating, setRecalculating] = useState(false);
    const [deleteGoalOpen, setDeleteGoalOpen] = useState(false);
    const [deletingGoal, setDeletingGoal] = useState(false);

    // Edit Goal dialog state
    const [editOpen, setEditOpen] = useState(false);
    const [editSaving, setEditSaving] = useState(false);
    const [editTitle, setEditTitle] = useState(goal.title);
    const [editDescription, setEditDescription] = useState(goal.description ?? '');
    const [editTimeframe, setEditTimeframe] = useState(goal.timeframe);
    const [editLevel, setEditLevel] = useState<GoalLevel>(goal.level);
    const [editStatus, setEditStatus] = useState<GoalStatus>(goal.status);
    const [editOwnerId, setEditOwnerId] = useState(String(goal.owner_id));
    const [editProjectId, setEditProjectId] = useState(goal.project_id ? String(goal.project_id) : '__none__');
    const [editParentId, setEditParentId] = useState(goal.parent_goal_id ? String(goal.parent_goal_id) : '__none__');
    const [editDueDate, setEditDueDate] = useState(goal.due_date ?? '');
    const [editAutoCalc, setEditAutoCalc] = useState(goal.auto_calculate);
    const [editProgress, setEditProgress] = useState(String(goal.progress_percent));

    useEffect(() => {
        setEditTitle(goal.title);
        setEditDescription(goal.description ?? '');
        setEditTimeframe(goal.timeframe);
        setEditLevel(goal.level);
        setEditStatus(goal.status);
        setEditOwnerId(String(goal.owner_id));
        setEditProjectId(goal.project_id ? String(goal.project_id) : '__none__');
        setEditParentId(goal.parent_goal_id ? String(goal.parent_goal_id) : '__none__');
        setEditDueDate(goal.due_date ?? '');
        setEditAutoCalc(goal.auto_calculate);
        setEditProgress(String(goal.progress_percent));
    }, [goal]);

    // Key Result dialog state
    const [krDialogOpen, setKrDialogOpen] = useState(false);
    const [editingKr, setEditingKr] = useState<KeyResultDto | null>(null);
    const [krSaving, setKrSaving] = useState(false);
    const [krTitle, setKrTitle] = useState('');
    const [krMetricType, setKrMetricType] = useState<KeyResultMetricType>('percentage');
    const [krStart, setKrStart] = useState('0');
    const [krTarget, setKrTarget] = useState('100');
    const [krCurrent, setKrCurrent] = useState('0');
    const [krWeight, setKrWeight] = useState('1');
    const [krOwnerId, setKrOwnerId] = useState(String(goal.owner_id));
    const [krAutoCalc, setKrAutoCalc] = useState(true);
    const [deleteKrTarget, setDeleteKrTarget] = useState<KeyResultDto | null>(null);
    const [deletingKr, setDeletingKr] = useState(false);
    const [inlineKrValues, setInlineKrValues] = useState<Record<number, string>>({});
    const [savingInlineKrId, setSavingInlineKrId] = useState<number | null>(null);

    useEffect(() => {
        const next: Record<number, string> = {};
        for (const kr of goal.key_results) {
            next[kr.id] = String(kr.current_value);
        }
        setInlineKrValues(next);
    }, [goal.key_results]);

    // Link Work state
    const [linkEntityType, setLinkEntityType] = useState<GoalEntityType>('issue');
    const [linkTargetId, setLinkTargetId] = useState<string>('');
    const [linkKrId, setLinkKrId] = useState<string>('__direct__');
    const [linkSearch, setLinkSearch] = useState('');
    const [linking, setLinking] = useState(false);
    const [unlinkingId, setUnlinkingId] = useState<number | null>(null);

    const filteredTargets = useMemo(() => {
        const q = linkSearch.trim().toLowerCase();
        if (linkEntityType === 'project') {
            return linkableTargets.projects
                .filter((p) => !q || p.key.toLowerCase().includes(q) || p.name.toLowerCase().includes(q))
                .map((p) => ({ id: p.id, label: `${p.key} · ${p.name}` }));
        }
        const source = linkEntityType === 'epic' ? linkableTargets.epics : linkableTargets.issues;
        return source
            .filter((i) => !q || i.key.toLowerCase().includes(q) || i.summary.toLowerCase().includes(q))
            .map((i) => ({ id: i.id, label: `${i.key} · ${i.summary}` }));
    }, [linkEntityType, linkSearch, linkableTargets]);

    useEffect(() => {
        if (filteredTargets.length === 0) {
            setLinkTargetId('');
        } else if (!filteredTargets.some((tItem) => String(tItem.id) === linkTargetId)) {
            setLinkTargetId(String(filteredTargets[0].id));
        }
    }, [filteredTargets, linkTargetId]);

    const handleRecalculate = async () => {
        if (recalculating) return;
        setRecalculating(true);
        try {
            const res = await fetch(`/goals/${goal.id}/recalculate`, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
            });
            if (!res.ok) {
                toast.error(await extractErrorMessage(res, t('errors.serverErrorTitle')));
                return;
            }
            toast.success(t('views.goals.recalculated'));
            reload();
        } finally {
            setRecalculating(false);
        }
    };

    const handleEditGoalSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!editTitle.trim() || editSaving) return;
        setEditSaving(true);
        try {
            const payload: Record<string, unknown> = {
                title: editTitle.trim(),
                description: editDescription.trim() || null,
                timeframe: editTimeframe.trim() || 'Q1 2027',
                level: editLevel,
                status: editStatus,
                owner_id: Number(editOwnerId),
                project_id: editProjectId === '__none__' ? null : Number(editProjectId),
                parent_goal_id: editParentId === '__none__' ? null : Number(editParentId),
                due_date: editDueDate || null,
                auto_calculate: editAutoCalc,
            };
            if (!editAutoCalc) {
                const parsed = Number(editProgress);
                if (!Number.isNaN(parsed)) {
                    payload.progress_percent = Math.max(0, Math.min(100, parsed));
                }
            }
            const res = await fetch(`/goals/${goal.id}`, {
                method: 'PATCH',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify(payload),
            });
            if (!res.ok) {
                toast.error(await extractErrorMessage(res, t('errors.serverErrorTitle')));
                return;
            }
            toast.success(t('views.goals.goalUpdated'));
            setEditOpen(false);
            reload();
        } finally {
            setEditSaving(false);
        }
    };

    const handleDeleteGoal = async () => {
        if (deletingGoal) return;
        setDeletingGoal(true);
        try {
            const res = await fetch(`/goals/${goal.id}`, {
                method: 'DELETE',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
            });
            if (!res.ok) {
                toast.error(await extractErrorMessage(res, t('errors.serverErrorTitle')));
                return;
            }
            toast.success(t('views.goals.goalDeleted'));
            setDeleteGoalOpen(false);
            if (onDeleted) {
                onDeleted();
            } else {
                reload();
            }
        } finally {
            setDeletingGoal(false);
        }
    };

    const openAddKr = () => {
        setEditingKr(null);
        setKrTitle('');
        setKrMetricType('percentage');
        setKrStart('0');
        setKrTarget('100');
        setKrCurrent('0');
        setKrWeight('1');
        setKrOwnerId(String(goal.owner_id));
        setKrAutoCalc(true);
        setKrDialogOpen(true);
    };

    const openEditKr = (kr: KeyResultDto) => {
        setEditingKr(kr);
        setKrTitle(kr.title);
        setKrMetricType(kr.metric_type);
        setKrStart(String(kr.start_value));
        setKrTarget(String(kr.target_value));
        setKrCurrent(String(kr.current_value));
        setKrWeight(String(kr.weight));
        setKrOwnerId(String(kr.owner_id));
        setKrAutoCalc(kr.auto_calculate);
        setKrDialogOpen(true);
    };

    const handleKrSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!krTitle.trim() || krSaving) return;
        setKrSaving(true);
        try {
            const url = editingKr ? `/goals/${goal.id}/key-results/${editingKr.id}` : `/goals/${goal.id}/key-results`;
            const method = editingKr ? 'PATCH' : 'POST';
            const res = await fetch(url, {
                method,
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    title: krTitle.trim(),
                    metric_type: krMetricType,
                    start_value: Number(krStart) || 0,
                    target_value: Number(krTarget) || (krMetricType === 'boolean' ? 1 : 100),
                    current_value: Number(krCurrent) || 0,
                    weight: Math.max(0.01, Number(krWeight) || 1),
                    owner_id: Number(krOwnerId),
                    auto_calculate: krAutoCalc,
                }),
            });
            if (!res.ok) {
                toast.error(await extractErrorMessage(res, t('errors.serverErrorTitle')));
                return;
            }
            toast.success(t('views.goals.goalUpdated'));
            setKrDialogOpen(false);
            reload();
        } finally {
            setKrSaving(false);
        }
    };

    const handleInlineKrSave = async (kr: KeyResultDto, nextVal: number) => {
        if (savingInlineKrId === kr.id) return;
        setSavingInlineKrId(kr.id);
        try {
            const res = await fetch(`/goals/${goal.id}/key-results/${kr.id}`, {
                method: 'PATCH',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ current_value: nextVal }),
            });
            if (!res.ok) {
                toast.error(await extractErrorMessage(res, t('errors.serverErrorTitle')));
                return;
            }
            toast.success(t('views.goals.goalUpdated'));
            reload();
        } finally {
            setSavingInlineKrId(null);
        }
    };

    const handleDeleteKr = async () => {
        if (!deleteKrTarget || deletingKr) return;
        setDeletingKr(true);
        try {
            const res = await fetch(`/goals/${goal.id}/key-results/${deleteKrTarget.id}`, {
                method: 'DELETE',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
            });
            if (!res.ok) {
                toast.error(await extractErrorMessage(res, t('errors.serverErrorTitle')));
                return;
            }
            toast.success(t('views.goals.goalUpdated'));
            setDeleteKrTarget(null);
            reload();
        } finally {
            setDeletingKr(false);
        }
    };

    const handleLinkSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!linkTargetId || linking) return;
        setLinking(true);
        try {
            const res = await fetch(`/goals/${goal.id}/links`, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    entity_type: linkEntityType,
                    entity_id: Number(linkTargetId),
                    key_result_id: linkKrId === '__direct__' ? null : Number(linkKrId),
                }),
            });
            if (!res.ok) {
                toast.error(await extractErrorMessage(res, t('errors.serverErrorTitle')));
                return;
            }
            toast.success(t('views.goals.goalUpdated'));
            reload();
        } finally {
            setLinking(false);
        }
    };

    const handleUnlink = async (linkId: number) => {
        if (unlinkingId === linkId) return;
        setUnlinkingId(linkId);
        try {
            const res = await fetch(`/goals/${goal.id}/links/${linkId}`, {
                method: 'DELETE',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
            });
            if (!res.ok) {
                toast.error(await extractErrorMessage(res, t('errors.serverErrorTitle')));
                return;
            }
            toast.success(t('views.goals.goalUpdated'));
            reload();
        } finally {
            setUnlinkingId(null);
        }
    };

    const pct = Math.max(0, Math.min(100, Math.round(goal.progress_percent * 10) / 10));
    const resolvedChildren = childGoals ?? goal.child_goals ?? [];
    const parentChoices = availableParents.filter((p) => p.id !== goal.id);

    return (
        <div className="space-y-6" data-testid={`goal-detail-panel-${goal.id}`}>
            {/* Summary Card */}
            <div className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-surface)] p-4 space-y-3">
                <div className="flex flex-wrap items-start justify-between gap-2">
                    <div className="space-y-1.5">
                        <div className="flex flex-wrap items-center gap-1.5">
                            <Badge variant="outline" className="gap-1 text-xs">
                                <Layers className="h-3 w-3" />
                                <span>{t(goalLevelLabelKey(goal.level))}</span>
                            </Badge>
                            <Badge variant="outline" className={cn('text-xs', goalStatusBadgeClass(goal.status))}>
                                {t(goalStatusLabelKey(goal.status))}
                            </Badge>
                            <Badge variant="default" className="text-xs">
                                {goal.timeframe}
                            </Badge>
                            {goal.project && (
                                <Link
                                    href={`/projects/${goal.project.id}/goals`}
                                    className="inline-flex items-center gap-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2 py-0.5 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                                >
                                    <FolderKanban className="h-3 w-3" />
                                    <span>
                                        {goal.project.key} · {goal.project.name}
                                    </span>
                                </Link>
                            )}
                        </div>
                        <h2 className="text-lg font-semibold text-[var(--text-primary)]">{goal.title}</h2>
                        {goal.description && (
                            <p className="text-sm text-[var(--text-secondary)] whitespace-pre-wrap">
                                {goal.description}
                            </p>
                        )}
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5">
                        {showOpenFullLink && (
                            <Button asChild size="sm" variant="outline" className="h-8 gap-1.5 text-xs">
                                <Link href={`/goals/${goal.id}`} data-testid="drawer-open-full-goal">
                                    <ExternalLink className="h-3.5 w-3.5" />
                                    <span>{t('views.goals.title')}</span>
                                </Link>
                            </Button>
                        )}
                        {goal.can_edit && (
                            <>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => void handleRecalculate()}
                                    disabled={recalculating}
                                    data-testid="goal-recalculate-btn"
                                    className="h-8 gap-1.5 text-xs"
                                >
                                    <RefreshCw className={cn('h-3.5 w-3.5', recalculating && 'animate-spin')} />
                                    <span>{t('views.goals.recalculate')}</span>
                                </Button>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => setEditOpen(true)}
                                    data-testid="goal-edit-btn"
                                    className="h-8 gap-1.5 text-xs"
                                >
                                    <Pencil className="h-3.5 w-3.5" />
                                    <span>{t('common.edit')}</span>
                                </Button>
                            </>
                        )}
                        {goal.can_delete && (
                            <Button
                                type="button"
                                size="sm"
                                variant="ghost"
                                onClick={() => setDeleteGoalOpen(true)}
                                data-testid="goal-panel-delete-btn"
                                className="h-8 gap-1 text-xs text-[var(--danger-fg)] hover:text-[var(--danger-fg)]"
                            >
                                <Trash2 className="h-3.5 w-3.5" />
                                <span>{t('common.delete')}</span>
                            </Button>
                        )}
                    </div>
                </div>

                {/* Progress Bar */}
                <div className="space-y-1.5 pt-1">
                    <div className="flex items-center justify-between text-xs">
                        <span className="text-[var(--text-muted)]">
                            {t('views.goals.progress')} · {goal.owner.name}
                            {goal.due_date ? ` · ${goal.due_date}` : ''}
                        </span>
                        <span
                            className="text-sm font-bold tabular-nums text-[var(--text-primary)]"
                            data-testid="goal-panel-progress"
                        >
                            {pct}%
                        </span>
                    </div>
                    <div className="h-2.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                        <div
                            className={cn('h-full rounded-full transition-all', goalProgressBarClass(goal.status, pct))}
                            style={{ width: `${pct}%` }}
                        />
                    </div>
                </div>
            </div>

            {/* Key Results Section */}
            <section className="space-y-3">
                <div className="flex items-center justify-between">
                    <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                        {t('views.goals.keyResults')} ({goal.key_results.length})
                    </h3>
                    {goal.can_edit && (
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={openAddKr}
                            data-testid="add-kr-btn"
                            className="h-7 gap-1 text-xs"
                        >
                            <Plus className="h-3.5 w-3.5" />
                            <span>{t('views.goals.addKeyResult')}</span>
                        </Button>
                    )}
                </div>

                {goal.key_results.length === 0 ? (
                    <div className="rounded-lg border border-dashed border-[var(--border-default)] p-4 text-center text-xs text-[var(--text-muted)]">
                        {t('views.goals.keyResults')}: 0
                    </div>
                ) : (
                    <div className="space-y-2.5">
                        {goal.key_results.map((kr) => {
                            const krPct = Math.max(0, Math.min(100, Math.round(kr.progress_percent * 10) / 10));
                            const isManual = !kr.auto_calculate || kr.links.length === 0;
                            return (
                                <div
                                    key={kr.id}
                                    className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5 space-y-2.5"
                                    data-testid={`kr-card-${kr.id}`}
                                >
                                    <div className="flex items-start justify-between gap-2">
                                        <div className="min-w-0 flex-1 space-y-1">
                                            <div className="flex flex-wrap items-center gap-1.5">
                                                <span className="text-sm font-medium text-[var(--text-primary)]">
                                                    {kr.title}
                                                </span>
                                                <Badge variant="outline" className="text-[10px]">
                                                    {kr.metric_type === 'percentage'
                                                        ? t('views.goals.metricPercentage')
                                                        : kr.metric_type === 'number'
                                                          ? t('views.goals.metricNumber')
                                                          : kr.metric_type === 'currency'
                                                            ? t('views.goals.metricCurrency')
                                                            : t('views.goals.metricBoolean')}
                                                </Badge>
                                                <Badge variant="default" className="text-[10px]">
                                                    {t('views.goals.weight')}: {kr.weight}
                                                </Badge>
                                            </div>
                                            <div className="text-xs text-[var(--text-muted)]">
                                                {formatKrValue(kr.current_value, kr.metric_type)} /{' '}
                                                {formatKrValue(kr.target_value, kr.metric_type)} · {kr.owner.name}
                                            </div>
                                        </div>
                                        <div className="flex items-center gap-1.5">
                                            <span
                                                className="text-xs font-bold tabular-nums text-[var(--text-primary)]"
                                                data-testid={`kr-progress-${kr.id}`}
                                            >
                                                {krPct}%
                                            </span>
                                            {goal.can_edit && (
                                                <>
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        onClick={() => openEditKr(kr)}
                                                        aria-label={t('views.goals.editKeyResult')}
                                                        data-testid={`edit-kr-${kr.id}`}
                                                        className="h-7 w-7 text-[var(--text-muted)]"
                                                    >
                                                        <Pencil className="h-3.5 w-3.5" />
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        onClick={() => setDeleteKrTarget(kr)}
                                                        aria-label={t('common.delete')}
                                                        data-testid={`delete-kr-${kr.id}`}
                                                        className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                    >
                                                        <Trash2 className="h-3.5 w-3.5" />
                                                    </Button>
                                                </>
                                            )}
                                        </div>
                                    </div>

                                    <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                        <div
                                            className="h-full rounded-full bg-[var(--accent-primary)] transition-all"
                                            style={{ width: `${krPct}%` }}
                                        />
                                    </div>

                                    {goal.can_edit && isManual && (
                                        <div className="flex items-center gap-2 pt-0.5">
                                            {kr.metric_type === 'boolean' ? (
                                                <div className="flex items-center gap-2">
                                                    <Switch
                                                        checked={kr.current_value >= 1}
                                                        disabled={savingInlineKrId === kr.id}
                                                        onCheckedChange={(checked) =>
                                                            void handleInlineKrSave(kr, checked ? 1 : 0)
                                                        }
                                                        data-testid={`kr-boolean-toggle-${kr.id}`}
                                                    />
                                                    <span className="text-xs text-[var(--text-secondary)]">
                                                        {kr.current_value >= 1 ? t('ui.yes') : t('ui.no')}
                                                    </span>
                                                </div>
                                            ) : (
                                                <div className="flex items-center gap-1.5">
                                                    <Input
                                                        type="number"
                                                        step="any"
                                                        value={inlineKrValues[kr.id] ?? String(kr.current_value)}
                                                        onChange={(e) =>
                                                            setInlineKrValues((prev) => ({
                                                                ...prev,
                                                                [kr.id]: e.target.value,
                                                            }))
                                                        }
                                                        className="h-7 w-28 text-xs"
                                                        data-testid={`kr-inline-input-${kr.id}`}
                                                    />
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        disabled={savingInlineKrId === kr.id}
                                                        onClick={() =>
                                                            void handleInlineKrSave(
                                                                kr,
                                                                Number(inlineKrValues[kr.id] ?? kr.current_value) || 0,
                                                            )
                                                        }
                                                        className="h-7 px-2.5 text-xs"
                                                        data-testid={`kr-inline-save-${kr.id}`}
                                                    >
                                                        {t('common.save')}
                                                    </Button>
                                                </div>
                                            )}
                                        </div>
                                    )}

                                    {kr.links.length > 0 && (
                                        <div className="space-y-1.5 pt-1">
                                            {kr.links.map((link) => (
                                                <LinkRow
                                                    key={link.id}
                                                    link={link}
                                                    canEdit={goal.can_edit}
                                                    busy={unlinkingId === link.id}
                                                    onUnlink={(id) => void handleUnlink(id)}
                                                />
                                            ))}
                                        </div>
                                    )}
                                </div>
                            );
                        })}
                    </div>
                )}
            </section>

            {/* Linked Projects, Epics & Issues */}
            <section className="space-y-3">
                <div className="flex items-center gap-2">
                    <Link2 className="h-4 w-4 text-[var(--text-muted)]" />
                    <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                        {t('views.goals.linkedWork')} ({goal.links.length})
                    </h3>
                </div>

                {goal.links.length > 0 && (
                    <div className="space-y-1.5">
                        {goal.links.map((link) => (
                            <LinkRow
                                key={link.id}
                                link={link}
                                canEdit={goal.can_edit}
                                busy={unlinkingId === link.id}
                                onUnlink={(id) => void handleUnlink(id)}
                            />
                        ))}
                    </div>
                )}

                {goal.can_edit && (
                    <form
                        onSubmit={(e) => void handleLinkSubmit(e)}
                        className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 space-y-2.5"
                        data-testid="link-work-form"
                    >
                        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label className="text-xs">{t('views.goals.entityType')}</Label>
                                <Select
                                    value={linkEntityType}
                                    onValueChange={(v) => setLinkEntityType(v as GoalEntityType)}
                                >
                                    <SelectTrigger className="h-8 text-xs" data-testid="link-entity-type-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="project">{t('views.goals.entityProject')}</SelectItem>
                                        <SelectItem value="epic">{t('views.goals.entityEpic')}</SelectItem>
                                        <SelectItem value="issue">{t('views.goals.entityIssue')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>

                            <div className="space-y-1">
                                <Label className="text-xs">{t('views.goals.attachToKr')}</Label>
                                <Select value={linkKrId} onValueChange={setLinkKrId}>
                                    <SelectTrigger className="h-8 text-xs" data-testid="link-kr-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="__direct__">{t('views.goals.directGoalLink')}</SelectItem>
                                        {goal.key_results.map((kr) => (
                                            <SelectItem key={kr.id} value={String(kr.id)}>
                                                {kr.title}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>

                        <div className="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_1.4fr_auto]">
                            <div className="relative">
                                <Search className="pointer-events-none absolute top-2 left-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
                                <Input
                                    value={linkSearch}
                                    onChange={(e) => setLinkSearch(e.target.value)}
                                    placeholder={t('common.search')}
                                    className="h-8 pl-8 text-xs"
                                    data-testid="link-target-search"
                                />
                            </div>
                            <Select value={linkTargetId} onValueChange={setLinkTargetId}>
                                <SelectTrigger className="h-8 text-xs" data-testid="link-target-select">
                                    <SelectValue placeholder={t('views.goals.selectTarget')} />
                                </SelectTrigger>
                                <SelectContent>
                                    {filteredTargets.length === 0 ? (
                                        <SelectItem value="__empty__" disabled>
                                            {t('common.noResults')}
                                        </SelectItem>
                                    ) : (
                                        filteredTargets.map((item) => (
                                            <SelectItem key={item.id} value={String(item.id)}>
                                                {item.label}
                                            </SelectItem>
                                        ))
                                    )}
                                </SelectContent>
                            </Select>
                            <Button
                                type="submit"
                                size="sm"
                                disabled={!linkTargetId || linkTargetId === '__empty__' || linking}
                                className="h-8 gap-1 text-xs"
                                data-testid="link-work-submit"
                            >
                                <Plus className="h-3.5 w-3.5" />
                                <span>{t('views.goals.addLink')}</span>
                            </Button>
                        </div>
                    </form>
                )}
            </section>

            {/* Aligned Child Goals */}
            {resolvedChildren.length > 0 && (
                <section className="space-y-2.5">
                    <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                        {t('views.goals.childGoals')} ({resolvedChildren.length})
                    </h3>
                    <div className="space-y-2">
                        {resolvedChildren.map((child) => {
                            const childPct = Math.max(0, Math.min(100, Math.round(child.progress_percent * 10) / 10));
                            return (
                                <Link
                                    key={child.id}
                                    href={`/goals/${child.id}`}
                                    className="flex items-center justify-between gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2.5 text-xs hover:border-[var(--accent-primary)]"
                                >
                                    <div className="flex min-w-0 items-center gap-2">
                                        <Target className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                        <span className="truncate font-medium text-[var(--text-primary)]">
                                            {child.title}
                                        </span>
                                        <Badge variant="outline" className="text-[10px]">
                                            {t(goalLevelLabelKey(child.level))}
                                        </Badge>
                                    </div>
                                    <span className="shrink-0 font-semibold tabular-nums text-[var(--text-secondary)]">
                                        {childPct}%
                                    </span>
                                </Link>
                            );
                        })}
                    </div>
                </section>
            )}

            {/* Edit Goal Dialog */}
            <Dialog open={editOpen} onOpenChange={setEditOpen}>
                <DialogContent className="max-w-lg max-h-[90vh] overflow-y-auto" data-testid="edit-goal-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('views.goals.editGoal')}</DialogTitle>
                        <DialogDescription>{goal.title}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleEditGoalSubmit(e)} className="space-y-3.5">
                        <div className="space-y-1">
                            <Label htmlFor="edit-goal-title">{t('views.goals.goalTitle')}</Label>
                            <Input
                                id="edit-goal-title"
                                value={editTitle}
                                onChange={(e) => setEditTitle(e.target.value)}
                                required
                                maxLength={255}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="edit-goal-desc">{t('views.goals.description')}</Label>
                            <Textarea
                                id="edit-goal-desc"
                                value={editDescription}
                                onChange={(e) => setEditDescription(e.target.value)}
                                rows={3}
                            />
                        </div>
                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                            <div className="space-y-1">
                                <Label>{t('views.goals.level')}</Label>
                                <Select value={editLevel} onValueChange={(v) => setEditLevel(v as GoalLevel)}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="organization">
                                            {t('views.goals.levelOrganization')}
                                        </SelectItem>
                                        <SelectItem value="portfolio">{t('views.goals.levelPortfolio')}</SelectItem>
                                        <SelectItem value="quarterly">{t('views.goals.levelQuarterly')}</SelectItem>
                                        <SelectItem value="project">{t('views.goals.levelProject')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('views.goals.status')}</Label>
                                <Select value={editStatus} onValueChange={(v) => setEditStatus(v as GoalStatus)}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="on_track">{t('views.goals.statusOnTrack')}</SelectItem>
                                        <SelectItem value="at_risk">{t('views.goals.statusAtRisk')}</SelectItem>
                                        <SelectItem value="behind">{t('views.goals.statusBehind')}</SelectItem>
                                        <SelectItem value="completed">{t('views.goals.statusCompleted')}</SelectItem>
                                        <SelectItem value="paused">{t('views.goals.statusPaused')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="edit-goal-timeframe">{t('views.goals.timeframe')}</Label>
                                <Input
                                    id="edit-goal-timeframe"
                                    value={editTimeframe}
                                    onChange={(e) => setEditTimeframe(e.target.value)}
                                    maxLength={64}
                                />
                            </div>
                        </div>

                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('views.goals.owner')}</Label>
                                <Select value={editOwnerId} onValueChange={setEditOwnerId}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {members.map((m) => (
                                            <SelectItem key={m.id} value={String(m.id)}>
                                                {m.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="edit-goal-due">{t('views.goals.dueDate')}</Label>
                                <Input
                                    id="edit-goal-due"
                                    type="date"
                                    value={editDueDate}
                                    onChange={(e) => setEditDueDate(e.target.value)}
                                />
                            </div>
                        </div>

                        {projects.length > 0 && (
                            <div className="space-y-1">
                                <Label>{t('views.goals.project')}</Label>
                                <Select value={editProjectId} onValueChange={setEditProjectId}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="__none__">{t('views.goals.noProject')}</SelectItem>
                                        {projects.map((p) => (
                                            <SelectItem key={p.id} value={String(p.id)}>
                                                {p.key} · {p.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        {parentChoices.length > 0 && (
                            <div className="space-y-1">
                                <Label>{t('views.goals.parentGoal')}</Label>
                                <Select value={editParentId} onValueChange={setEditParentId}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="__none__">{t('views.goals.noParentGoal')}</SelectItem>
                                        {parentChoices.map((p) => (
                                            <SelectItem key={p.id} value={String(p.id)}>
                                                {p.title} ({p.timeframe})
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        <div className="flex items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] px-3 py-2">
                            <Label htmlFor="edit-goal-autocalc" className="text-xs font-normal cursor-pointer">
                                {t('views.goals.autoCalculate')}
                            </Label>
                            <Switch id="edit-goal-autocalc" checked={editAutoCalc} onCheckedChange={setEditAutoCalc} />
                        </div>

                        {!editAutoCalc && (
                            <div className="space-y-1">
                                <Label htmlFor="edit-goal-progress">{t('views.goals.progress')} (%)</Label>
                                <Input
                                    id="edit-goal-progress"
                                    type="number"
                                    min={0}
                                    max={100}
                                    step="0.1"
                                    value={editProgress}
                                    onChange={(e) => setEditProgress(e.target.value)}
                                />
                            </div>
                        )}

                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setEditOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={editSaving} data-testid="save-edit-goal-btn">
                                {editSaving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Add / Edit Key Result Dialog */}
            <Dialog open={krDialogOpen} onOpenChange={setKrDialogOpen}>
                <DialogContent className="max-w-md" data-testid="kr-dialog">
                    <DialogHeader>
                        <DialogTitle>
                            {editingKr ? t('views.goals.editKeyResult') : t('views.goals.addKeyResult')}
                        </DialogTitle>
                        <DialogDescription>{goal.title}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleKrSubmit(e)} className="space-y-3.5">
                        <div className="space-y-1">
                            <Label htmlFor="kr-title">{t('views.goals.krTitle')}</Label>
                            <Input
                                id="kr-title"
                                value={krTitle}
                                onChange={(e) => setKrTitle(e.target.value)}
                                required
                                maxLength={255}
                                data-testid="kr-title-input"
                            />
                        </div>

                        <div className="grid grid-cols-2 gap-3">
                            <div className="space-y-1">
                                <Label>{t('views.goals.metricType')}</Label>
                                <Select
                                    value={krMetricType}
                                    onValueChange={(v) => setKrMetricType(v as KeyResultMetricType)}
                                >
                                    <SelectTrigger className="h-9 text-xs" data-testid="kr-metric-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="percentage">{t('views.goals.metricPercentage')}</SelectItem>
                                        <SelectItem value="number">{t('views.goals.metricNumber')}</SelectItem>
                                        <SelectItem value="currency">{t('views.goals.metricCurrency')}</SelectItem>
                                        <SelectItem value="boolean">{t('views.goals.metricBoolean')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="kr-weight">{t('views.goals.weight')}</Label>
                                <Input
                                    id="kr-weight"
                                    type="number"
                                    min="0.01"
                                    step="0.1"
                                    value={krWeight}
                                    onChange={(e) => setKrWeight(e.target.value)}
                                />
                            </div>
                        </div>

                        <div className="grid grid-cols-3 gap-2">
                            <div className="space-y-1">
                                <Label htmlFor="kr-start">{t('views.goals.startValue')}</Label>
                                <Input
                                    id="kr-start"
                                    type="number"
                                    step="any"
                                    value={krStart}
                                    onChange={(e) => setKrStart(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="kr-current">{t('views.goals.currentValue')}</Label>
                                <Input
                                    id="kr-current"
                                    type="number"
                                    step="any"
                                    value={krCurrent}
                                    onChange={(e) => setKrCurrent(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="kr-target">{t('views.goals.targetValue')}</Label>
                                <Input
                                    id="kr-target"
                                    type="number"
                                    step="any"
                                    value={krTarget}
                                    onChange={(e) => setKrTarget(e.target.value)}
                                />
                            </div>
                        </div>

                        <div className="space-y-1">
                            <Label>{t('views.goals.owner')}</Label>
                            <Select value={krOwnerId} onValueChange={setKrOwnerId}>
                                <SelectTrigger className="h-9 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {members.map((m) => (
                                        <SelectItem key={m.id} value={String(m.id)}>
                                            {m.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="flex items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] px-3 py-2">
                            <Label htmlFor="kr-autocalc" className="text-xs font-normal cursor-pointer">
                                {t('views.goals.autoCalculate')}
                            </Label>
                            <Switch id="kr-autocalc" checked={krAutoCalc} onCheckedChange={setKrAutoCalc} />
                        </div>

                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setKrDialogOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={krSaving} data-testid="save-kr-btn">
                                {krSaving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Delete Goal AlertDialog */}
            <AlertDialog open={deleteGoalOpen} onOpenChange={setDeleteGoalOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('views.goals.deleteGoal')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('common.confirmDeleteDesc')} ({goal.title})
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={deletingGoal}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            onClick={() => void handleDeleteGoal()}
                            disabled={deletingGoal}
                            className="bg-[var(--danger-primary,var(--danger-fg))] text-white hover:opacity-90"
                            data-testid="confirm-panel-delete-goal"
                        >
                            {deletingGoal ? t('common.loading') : t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            {/* Delete Key Result AlertDialog */}
            <AlertDialog open={deleteKrTarget !== null} onOpenChange={(open) => !open && setDeleteKrTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('common.confirmDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('common.confirmDeleteDesc')}
                            {deleteKrTarget ? ` (${deleteKrTarget.title})` : ''}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={deletingKr}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            onClick={() => void handleDeleteKr()}
                            disabled={deletingKr}
                            className="bg-[var(--danger-primary,var(--danger-fg))] text-white hover:opacity-90"
                            data-testid="confirm-delete-kr-btn"
                        >
                            {deletingKr ? t('common.loading') : t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}

export function GoalDetailDrawer({
    goal,
    open,
    onOpenChange,
    members,
    linkableTargets,
    availableParents = [],
    projects = [],
    onMutated,
}: {
    goal: GoalDto | null;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    members: UserSummary[];
    linkableTargets: GoalLinkableTargetsDto;
    availableParents?: { id: number; title: string; level: GoalLevel; timeframe: string }[];
    projects?: { id: number; key: string; name: string }[];
    onMutated?: () => void;
}) {
    const { t } = useTranslation();

    return (
        <Sheet open={open && goal !== null} onOpenChange={onOpenChange}>
            <SheetContent side="right" className="w-full sm:max-w-2xl overflow-y-auto" data-testid="goal-detail-drawer">
                {goal && (
                    <>
                        <SheetHeader className="border-b border-[var(--border-subtle)] pb-3">
                            <SheetTitle className="flex items-center gap-2">
                                <Target className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span className="truncate">{goal.title}</span>
                            </SheetTitle>
                            <SheetDescription>
                                {t(goalLevelLabelKey(goal.level))} · {goal.timeframe}
                            </SheetDescription>
                        </SheetHeader>
                        <GoalDetailPanel
                            goal={goal}
                            members={members}
                            linkableTargets={linkableTargets}
                            availableParents={availableParents}
                            projects={projects}
                            onMutated={onMutated}
                            onDeleted={() => {
                                onOpenChange(false);
                                onMutated?.();
                            }}
                            showOpenFullLink
                        />
                    </>
                )}
            </SheetContent>
        </Sheet>
    );
}
