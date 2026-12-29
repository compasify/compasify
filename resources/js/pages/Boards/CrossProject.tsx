import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, Columns3, Search, Trash2 } from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { PersonSelect } from '@/components/people/PersonSelect';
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
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { apiRequest } from '@/lib/http';
import type { UserSummary } from '@/types/auth';
import type { BoardColumnDto, BoardDto } from '@/types/board';
import type { PriorityDto, StatusDto } from '@/types/issue';

interface CrossProjectIssue {
    id: number;
    key: string;
    summary: string;
    status_id: number;
    priority_id: number;
    assignee_id: number | null;
    status?: { id: number; name: string };
    priority?: { id: number; name: string; color: string };
    assignee?: { id: number; name: string } | null;
}

interface AxisColumn {
    key: string;
    title: string;
    targetId: number | null;
    statusIds?: number[];
    issues: CrossProjectIssue[];
}

interface Props {
    boardData: {
        board: BoardDto;
        columns: BoardColumnDto[];
        issues: CrossProjectIssue[];
        cql: string;
        statuses?: StatusDto[];
        priorities?: PriorityDto[];
        members?: UserSummary[];
        canEdit?: boolean;
        canDelete?: boolean;
    };
}

export default function CrossProjectBoard({ boardData }: Props) {
    const { t } = useTranslation();
    const {
        board,
        columns,
        issues,
        cql,
        statuses = [],
        priorities = [],
        members = [],
        canEdit = false,
        canDelete = false,
    } = boardData;

    const [search, setSearch] = useState('');
    const [movingIssueId, setMovingIssueId] = useState<number | null>(null);
    const [deleteOpen, setDeleteOpen] = useState(false);
    const [deleting, setDeleting] = useState(false);

    const axis = board.column_axis ?? 'status';

    const filteredIssues = useMemo(() => {
        const q = search.trim().toLowerCase();
        if (!q) return issues;
        return issues.filter(
            (i) =>
                i.key.toLowerCase().includes(q) ||
                i.summary.toLowerCase().includes(q) ||
                (i.assignee?.name.toLowerCase().includes(q) ?? false),
        );
    }, [issues, search]);

    const derivedColumns: AxisColumn[] = useMemo(() => {
        if (axis === 'priority') {
            return priorities.map((p) => ({
                key: `prio-${p.id}`,
                title: p.name,
                targetId: p.id,
                issues: filteredIssues.filter((i) => i.priority_id === p.id),
            }));
        }
        if (axis === 'assignee') {
            const cols: AxisColumn[] = [
                {
                    key: 'assignee-none',
                    title: t('agile.board.unassignedLane'),
                    targetId: null,
                    issues: filteredIssues.filter((i) => i.assignee_id === null),
                },
                ...members.map((m) => ({
                    key: `assignee-${m.id}`,
                    title: m.name,
                    targetId: m.id,
                    issues: filteredIssues.filter((i) => i.assignee_id === m.id),
                })),
            ];
            return cols;
        }
        return columns.map((col) => {
            const statusSet = new Set(col.status_ids);
            return {
                key: `col-${col.id}`,
                title: col.name,
                targetId: col.status_ids[0] ?? null,
                statusIds: col.status_ids,
                issues: filteredIssues.filter((i) => statusSet.has(i.status_id)),
            };
        });
    }, [axis, columns, filteredIssues, members, priorities, t]);

    const statusOptionsForAxis = useMemo(() => {
        if (axis !== 'status') return [];
        const statusById = new Map(statuses.map((s) => [s.id, s]));
        return columns
            .map((col) => {
                const targetStatusId = col.status_ids[0];
                if (!targetStatusId) return null;
                const st = statusById.get(targetStatusId);
                return {
                    value: String(targetStatusId),
                    label: st ? `${col.name} (${st.name})` : col.name,
                };
            })
            .filter((x): x is { value: string; label: string } => x !== null);
    }, [axis, columns, statuses]);

    const handleMoveCard = async (issue: CrossProjectIssue, rawTarget: string) => {
        setMovingIssueId(issue.id);
        try {
            if (axis === 'status') {
                const toStatusId = Number(rawTarget);
                if (!toStatusId || toStatusId === issue.status_id) return;
                const res = await apiRequest<{
                    message?: string;
                    missing_fields?: string[];
                    requires_comment?: boolean;
                    requires_screen?: boolean;
                }>(`/issues/${issue.id}/transitions`, {
                    method: 'POST',
                    body: { to_status_id: toStatusId },
                    fallbackError: t('ui.transitionNotAllowed'),
                });
                if (!res.ok) {
                    const details = res.data?.missing_fields?.length
                        ? `${res.error ?? t('ui.transitionNotAllowed')} (${res.data.missing_fields.join(', ')})`
                        : (res.error ?? t('ui.transitionNotAllowed'));
                    toast.error(details);
                    return;
                }
            } else {
                const targetId = rawTarget === 'unassigned' ? null : Number(rawTarget);
                const res = await apiRequest(`/boards/${board.id}/cards/${issue.id}/axis-move`, {
                    method: 'POST',
                    body: { axis, target_id: targetId },
                    fallbackError: t('errors.serverErrorTitle'),
                });
                if (!res.ok) {
                    toast.error(res.error ?? t('errors.serverErrorTitle'));
                    return;
                }
            }
            toast.success(t('planning.cardMovedToast'));
            router.reload({ only: ['boardData'] });
        } finally {
            setMovingIssueId(null);
        }
    };

    const handleDeleteBoard = async () => {
        setDeleting(true);
        try {
            const res = await apiRequest(`/boards/${board.id}`, {
                method: 'DELETE',
                fallbackError: t('errors.serverErrorTitle'),
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('planning.boardDeletedToast'));
            router.visit('/boards');
        } finally {
            setDeleting(false);
        }
    };

    const axisBadgeLabel =
        axis === 'priority'
            ? t('planning.axisPriority')
            : axis === 'assignee'
              ? t('planning.axisAssignee')
              : t('planning.axisStatus');

    return (
        <AppShell>
            <Head title={board.name} />
            <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-default)] pb-3">
                    <div className="space-y-1">
                        <Link
                            href="/boards"
                            className="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-muted)] hover:text-[var(--accent-fg)]"
                        >
                            <ArrowLeft className="h-3.5 w-3.5" />
                            <span>{t('planning.backToBoards')}</span>
                        </Link>
                        <div className="flex flex-wrap items-center gap-2">
                            <Columns3 className="h-5 w-5 text-[var(--accent-fg)]" />
                            <h1 className="text-xl font-semibold text-[var(--text-primary)]">{board.name}</h1>
                            <Badge variant="outline" className="text-xs">
                                {t('planning.crossProjectBoard')}
                            </Badge>
                            <Badge variant="default" className="text-xs">
                                {axisBadgeLabel}
                            </Badge>
                        </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                        {cql && (
                            <code className="max-w-xs truncate rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-xs text-[var(--text-secondary)]">
                                {cql}
                            </code>
                        )}
                        <div className="relative w-60">
                            <Search className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
                            <Input
                                value={search}
                                onChange={(e) => setSearch(e.target.value)}
                                placeholder={t('planning.searchCardsPlaceholder')}
                                className="h-8 pl-8 text-xs"
                            />
                        </div>
                        {canDelete && (
                            <Button
                                type="button"
                                size="sm"
                                variant="ghost"
                                onClick={() => setDeleteOpen(true)}
                                className="text-[var(--danger-fg)]"
                            >
                                <Trash2 className="h-4 w-4" />
                                <span>{t('common.delete')}</span>
                            </Button>
                        )}
                    </div>
                </div>

                {derivedColumns.length === 0 ? (
                    <Card>
                        <CardContent className="py-10 text-center text-sm text-[var(--text-muted)]">
                            {t('planning.empty')}
                        </CardContent>
                    </Card>
                ) : (
                    <div className="grid gap-3 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
                        {derivedColumns.map((col) => (
                            <div
                                key={col.key}
                                className="flex flex-col gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3"
                            >
                                <div className="flex items-center justify-between text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    <span className="truncate">{col.title}</span>
                                    <Badge variant="outline" className="text-[10px]">
                                        {col.issues.length}
                                    </Badge>
                                </div>

                                {col.issues.length === 0 ? (
                                    <div className="rounded-md border border-dashed border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-6 text-center text-xs text-[var(--text-muted)]">
                                        {t('planning.emptyColumn')}
                                    </div>
                                ) : (
                                    <div className="space-y-2">
                                        {col.issues.map((iss) => {
                                            const currentTargetValue =
                                                axis === 'priority'
                                                    ? String(iss.priority_id)
                                                    : axis === 'assignee'
                                                      ? iss.assignee_id !== null
                                                          ? String(iss.assignee_id)
                                                          : 'unassigned'
                                                      : String(col.targetId ?? iss.status_id);

                                            return (
                                                <div
                                                    key={iss.id}
                                                    className="space-y-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5 text-xs transition hover:border-[var(--accent-primary)]"
                                                >
                                                    <Link href={`/browse/${iss.key}`} className="block space-y-1">
                                                        <div className="flex items-center justify-between gap-2">
                                                            <span className="font-mono font-semibold text-[var(--accent-fg)]">
                                                                {iss.key}
                                                            </span>
                                                            {iss.priority && (
                                                                <span className="text-[10px] text-[var(--text-muted)]">
                                                                    {iss.priority.name}
                                                                </span>
                                                            )}
                                                        </div>
                                                        <p className="line-clamp-2 text-[var(--text-primary)]">
                                                            {iss.summary}
                                                        </p>
                                                        {iss.assignee && (
                                                            <p className="text-[10px] text-[var(--text-muted)]">
                                                                {iss.assignee.name}
                                                            </p>
                                                        )}
                                                    </Link>

                                                    {canEdit &&
                                                        (axis === 'assignee' ? (
                                                            <PersonSelect
                                                                people={members}
                                                                value={currentTargetValue}
                                                                disabled={movingIssueId === iss.id}
                                                                onValueChange={(v) => void handleMoveCard(iss, v)}
                                                                aria-label={t('planning.moveColumn')}
                                                                className="h-7 text-[11px]"
                                                                extraOptions={[
                                                                    {
                                                                        value: 'unassigned',
                                                                        label: t('agile.board.unassignedLane'),
                                                                    },
                                                                ]}
                                                            />
                                                        ) : (
                                                            <Select
                                                                value={currentTargetValue}
                                                                disabled={movingIssueId === iss.id}
                                                                onValueChange={(v) => void handleMoveCard(iss, v)}
                                                            >
                                                                <SelectTrigger
                                                                    aria-label={t('planning.moveColumn')}
                                                                    className="h-7 text-[11px]"
                                                                >
                                                                    <SelectValue
                                                                        placeholder={t('planning.moveColumn')}
                                                                    />
                                                                </SelectTrigger>
                                                                <SelectContent>
                                                                    {axis === 'status' &&
                                                                        statusOptionsForAxis.map((opt) => (
                                                                            <SelectItem
                                                                                key={opt.value}
                                                                                value={opt.value}
                                                                            >
                                                                                {opt.label}
                                                                            </SelectItem>
                                                                        ))}
                                                                    {axis === 'priority' &&
                                                                        priorities.map((p) => (
                                                                            <SelectItem key={p.id} value={String(p.id)}>
                                                                                {p.name}
                                                                            </SelectItem>
                                                                        ))}
                                                                </SelectContent>
                                                            </Select>
                                                        ))}
                                                </div>
                                            );
                                        })}
                                    </div>
                                )}
                            </div>
                        ))}
                    </div>
                )}
            </div>

            <AlertDialog open={deleteOpen} onOpenChange={setDeleteOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('planning.deleteBoardConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('planning.deleteBoardConfirmDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={deleting}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction disabled={deleting} onClick={() => void handleDeleteBoard()}>
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </AppShell>
    );
}
