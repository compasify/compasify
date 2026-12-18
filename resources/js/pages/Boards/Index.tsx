import { Head, Link, router } from '@inertiajs/react';
import { Columns3, ExternalLink, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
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
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { apiRequest } from '@/lib/http';
import type { BoardColumnAxis, BoardDto, BoardType } from '@/types/board';
import type { Organization } from '@/types/org';

interface CrossProjectBoardListItem extends BoardDto {
    columns_count: number;
    saved_filter_name: string | null;
    can_delete: boolean;
}

interface SavedFilterOption {
    id: number;
    name: string;
    jql: string;
}

export default function BoardsIndex({
    organization,
    boards,
    savedFilters,
}: {
    organization: Organization;
    boards: CrossProjectBoardListItem[];
    savedFilters: SavedFilterOption[];
}) {
    const { t } = useTranslation();
    const [createOpen, setCreateOpen] = useState(false);
    const [name, setName] = useState('');
    const [boardType, setBoardType] = useState<BoardType>('kanban');
    const [columnAxis, setColumnAxis] = useState<BoardColumnAxis>('status');
    const [savedFilterId, setSavedFilterId] = useState<string>('none');
    const [filterJql, setFilterJql] = useState('');
    const [submitting, setSubmitting] = useState(false);

    const [deleteTarget, setDeleteTarget] = useState<CrossProjectBoardListItem | null>(null);
    const [deleting, setDeleting] = useState(false);

    const axisLabel = (axis?: BoardColumnAxis) => {
        if (axis === 'priority') return t('planning.axisPriority');
        if (axis === 'assignee') return t('planning.axisAssignee');
        if (axis === 'fix_version') return t('planning.axisFixVersion');
        if (axis === 'parent') return t('planning.axisParent');
        return t('planning.axisStatus');
    };

    const handleCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        const trimmedName = name.trim();
        const trimmedJql = filterJql.trim();
        const selectedFilterId = savedFilterId !== 'none' ? Number(savedFilterId) : null;

        if (!trimmedName) return;
        if (!selectedFilterId && !trimmedJql) {
            toast.error(t('planning.jqlOrFilterRequired'));
            return;
        }

        setSubmitting(true);
        try {
            const res = await apiRequest<BoardDto>('/boards', {
                method: 'POST',
                body: {
                    name: trimmedName,
                    board_type: boardType,
                    column_axis: columnAxis,
                    saved_filter_id: selectedFilterId,
                    filter_jql: trimmedJql || null,
                },
                fallbackError: t('errors.serverErrorTitle'),
            });
            if (!res.ok || !res.data?.id) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('planning.boardCreatedToast'));
            setCreateOpen(false);
            setName('');
            setFilterJql('');
            setSavedFilterId('none');
            router.visit(`/boards/${res.data.id}`);
        } finally {
            setSubmitting(false);
        }
    };

    const handleDelete = async () => {
        if (!deleteTarget) return;
        setDeleting(true);
        try {
            const res = await apiRequest(`/boards/${deleteTarget.id}`, {
                method: 'DELETE',
                fallbackError: t('errors.serverErrorTitle'),
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('planning.boardDeletedToast'));
            setDeleteTarget(null);
            router.reload({ only: ['boards'] });
        } finally {
            setDeleting(false);
        }
    };

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('planning.crossProjectBoard')}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                            <Columns3 className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('planning.crossProjectBoard')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">{t('planning.crossProjectBoardsSubtitle')}</p>
                    </div>
                    <Button type="button" size="sm" onClick={() => setCreateOpen(true)} data-testid="create-board-btn">
                        <Plus className="h-4 w-4" />
                        <span>{t('planning.createCrossBoard')}</span>
                    </Button>
                </div>

                {boards.length === 0 ? (
                    <Card>
                        <CardContent className="flex flex-col items-center justify-center gap-3 py-12 text-center">
                            <Columns3 className="h-8 w-8 text-[var(--text-muted)]" />
                            <p className="max-w-md text-sm text-[var(--text-muted)]">{t('planning.noBoardsYet')}</p>
                            <Button type="button" size="sm" onClick={() => setCreateOpen(true)}>
                                <Plus className="h-4 w-4" />
                                <span>{t('planning.createCrossBoard')}</span>
                            </Button>
                        </CardContent>
                    </Card>
                ) : (
                    <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-3">
                        {boards.map((board) => (
                            <Card key={board.id} className="flex flex-col justify-between">
                                <CardHeader className="space-y-2">
                                    <div className="flex items-start justify-between gap-2">
                                        <CardTitle className="text-base text-[var(--text-primary)]">
                                            <Link
                                                href={`/boards/${board.id}`}
                                                className="hover:text-[var(--accent-fg)] hover:underline"
                                            >
                                                {board.name}
                                            </Link>
                                        </CardTitle>
                                        <Badge variant="outline" className="text-[11px] uppercase">
                                            {board.board_type}
                                        </Badge>
                                    </div>
                                    <CardDescription className="flex flex-wrap items-center gap-1.5 text-xs">
                                        <Badge variant="default">{axisLabel(board.column_axis)}</Badge>
                                        <Badge variant="outline">{board.columns_count}</Badge>
                                        {board.saved_filter_name && (
                                            <Badge variant="primary">{board.saved_filter_name}</Badge>
                                        )}
                                    </CardDescription>
                                </CardHeader>
                                <CardContent className="space-y-3">
                                    {board.filter_jql && (
                                        <code className="block truncate rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-2 py-1 text-xs text-[var(--text-secondary)]">
                                            {board.filter_jql}
                                        </code>
                                    )}
                                    <div className="flex items-center justify-between gap-2">
                                        <Button type="button" size="sm" variant="outline" asChild>
                                            <Link href={`/boards/${board.id}`}>
                                                <ExternalLink className="h-3.5 w-3.5" />
                                                <span>{t('planning.openBoard')}</span>
                                            </Link>
                                        </Button>
                                        {board.can_delete && (
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('common.delete')}
                                                onClick={() => setDeleteTarget(board)}
                                                className="h-8 w-8 text-[var(--danger-fg)]"
                                            >
                                                <Trash2 className="h-4 w-4" />
                                            </Button>
                                        )}
                                    </div>
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                )}
            </div>

            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>{t('planning.createCrossBoard')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleCreate(e)} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label htmlFor="board-name">{t('planning.boardNameLabel')}</Label>
                            <Input
                                id="board-name"
                                value={name}
                                onChange={(e) => setName(e.target.value)}
                                required
                                maxLength={120}
                            />
                        </div>
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label>{t('planning.boardTypeLabel')}</Label>
                                <Select value={boardType} onValueChange={(v) => setBoardType(v as BoardType)}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="kanban">{t('planning.boardTypeKanban')}</SelectItem>
                                        <SelectItem value="scrum">{t('planning.boardTypeScrum')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1.5">
                                <Label>{t('planning.columnAxisLabel')}</Label>
                                <Select value={columnAxis} onValueChange={(v) => setColumnAxis(v as BoardColumnAxis)}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="status">{t('planning.axisStatus')}</SelectItem>
                                        <SelectItem value="priority">{t('planning.axisPriority')}</SelectItem>
                                        <SelectItem value="assignee">{t('planning.axisAssignee')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>
                        <div className="space-y-1.5">
                            <Label>{t('planning.savedFilterLabel')}</Label>
                            <Select value={savedFilterId} onValueChange={setSavedFilterId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="none">{t('common.none')}</SelectItem>
                                    {savedFilters.map((sf) => (
                                        <SelectItem key={sf.id} value={String(sf.id)}>
                                            {sf.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="board-jql">{t('planning.customJqlLabel')}</Label>
                            <Input
                                id="board-jql"
                                value={filterJql}
                                onChange={(e) => setFilterJql(e.target.value)}
                                placeholder={t('agile.board.jqlPlaceholder')}
                                className="font-mono text-xs"
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={submitting || !name.trim()}>
                                {submitting ? t('common.creating') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={deleteTarget !== null} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('planning.deleteBoardConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('planning.deleteBoardConfirmDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={deleting}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction disabled={deleting} onClick={() => void handleDelete()}>
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </AppShell>
    );
}
