import { Head, Link, router, useForm } from '@inertiajs/react';
import { Archive, CheckCircle2, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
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
import { Card, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { Project } from '@/types/org';

interface VersionSummaryDto {
    id: number;
    project_id: number;
    name: string;
    description: string | null;
    status: 'unreleased' | 'released' | 'archived';
    start_date: string | null;
    release_date: string | null;
    released_at: string | null;
    total_count: number;
    to_do_count: number;
    in_progress_count: number;
    done_count: number;
}

export default function ProjectReleases({
    project,
    versions,
    canAdminister,
}: {
    project: Project;
    versions: VersionSummaryDto[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [deleteVersionId, setDeleteVersionId] = useState<number | null>(null);

    const form = useForm({
        name: '',
        description: '',
        start_date: '',
        release_date: '',
    });

    const submitCreate = (e: React.FormEvent) => {
        e.preventDefault();
        form.transform((data) => ({
            ...data,
            start_date: data.start_date || null,
            release_date: data.release_date || null,
        }));
        form.post(`/projects/${project.id}/releases`, {
            onSuccess: () => {
                form.reset();
                setOpen(false);
            },
        });
    };

    const setStatus = (versionId: number, status: 'unreleased' | 'released' | 'archived') => {
        router.patch(`/projects/${project.id}/releases/${versionId}`, { status }, { preserveScroll: true });
    };

    const confirmDeleteVersion = () => {
        if (deleteVersionId === null) return;
        router.delete(`/projects/${project.id}/releases/${deleteVersionId}`, {
            preserveScroll: true,
            onFinish: () => setDeleteVersionId(null),
        });
    };

    return (
        <ProjectLayout project={project} tabs>
            <Head title={`${project.key} · ${t('agile.releases.title')}`} />
            <div className="space-y-5">
                <div className="flex items-center justify-between gap-3">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="releases-title">
                            {t('agile.releases.title')}
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {project.name} ({project.key})
                        </p>
                    </div>
                    {canAdminister && (
                        <Button type="button" size="sm" onClick={() => setOpen(true)} data-testid="create-version-btn">
                            <Plus className="h-4 w-4" />
                            <span>{t('agile.releases.createVersion')}</span>
                        </Button>
                    )}
                </div>

                {versions.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('agile.releases.noVersions')}
                        description={t('agile.releases.title')}
                        actionLabel={canAdminister ? t('agile.releases.createVersion') : undefined}
                        onAction={canAdminister ? () => setOpen(true) : undefined}
                    />
                ) : (
                    <Card className="overflow-hidden">
                        <CardHeader className="py-3 px-4 border-b border-[var(--border-default)]">
                            <CardTitle className="text-sm">{t('agile.releases.title')}</CardTitle>
                        </CardHeader>
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('agile.releases.versionName')}</th>
                                        <th className="px-4 py-2.5">{t('issues.status')}</th>
                                        <th className="px-4 py-2.5">{t('agile.releases.progress')}</th>
                                        <th className="px-4 py-2.5">{t('agile.releases.releaseDate')}</th>
                                        <th className="px-4 py-2.5 text-right">{t('common.actions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {versions.map((v) => {
                                        const total = v.total_count || 0;
                                        const donePct = total > 0 ? Math.round((v.done_count / total) * 100) : 0;
                                        const inProgPct =
                                            total > 0 ? Math.round((v.in_progress_count / total) * 100) : 0;
                                        return (
                                            <tr key={v.id} className="hover:bg-[var(--bg-surface)]">
                                                <td className="px-4 py-3">
                                                    <Link
                                                        href={`/projects/${project.id}/releases/${v.id}`}
                                                        className="font-semibold text-[var(--accent-fg)] hover:underline"
                                                        data-testid={`release-link-${v.id}`}
                                                    >
                                                        {v.name}
                                                    </Link>
                                                    {v.description && (
                                                        <p className="text-xs text-[var(--text-muted)] line-clamp-1">
                                                            {v.description}
                                                        </p>
                                                    )}
                                                </td>
                                                <td className="px-4 py-3">
                                                    <Badge
                                                        variant={
                                                            v.status === 'released'
                                                                ? 'success'
                                                                : v.status === 'archived'
                                                                  ? 'outline'
                                                                  : 'primary'
                                                        }
                                                    >
                                                        {v.status === 'released'
                                                            ? t('agile.releases.statusReleased')
                                                            : v.status === 'archived'
                                                              ? t('agile.releases.statusArchived')
                                                              : t('agile.releases.statusUnreleased')}
                                                    </Badge>
                                                </td>
                                                <td className="px-4 py-3 min-w-[180px]">
                                                    <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)] flex">
                                                        <div
                                                            className="h-full bg-[#1F845A]"
                                                            style={{ width: `${donePct}%` }}
                                                        />
                                                        <div
                                                            className="h-full bg-[#0C66E4]"
                                                            style={{ width: `${inProgPct}%` }}
                                                        />
                                                    </div>
                                                    <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                                        {t('ui.releaseDoneCount', {
                                                            done: v.done_count,
                                                            total: v.total_count,
                                                        })}
                                                    </p>
                                                </td>
                                                <td className="px-4 py-3 text-xs text-[var(--text-muted)]">
                                                    {v.release_date ?? '—'}
                                                </td>
                                                <td className="px-4 py-3 text-right">
                                                    {canAdminister && (
                                                        <div className="inline-flex items-center gap-1">
                                                            {v.status !== 'released' ? (
                                                                <Button
                                                                    type="button"
                                                                    size="sm"
                                                                    variant="outline"
                                                                    onClick={() => setStatus(v.id, 'released')}
                                                                    className="h-7 gap-1 text-xs"
                                                                >
                                                                    <CheckCircle2 className="h-3.5 w-3.5" />
                                                                    <span>{t('agile.releases.markReleased')}</span>
                                                                </Button>
                                                            ) : (
                                                                <Button
                                                                    type="button"
                                                                    size="sm"
                                                                    variant="ghost"
                                                                    onClick={() => setStatus(v.id, 'unreleased')}
                                                                    className="h-7 text-xs"
                                                                >
                                                                    {t('agile.releases.markUnreleased')}
                                                                </Button>
                                                            )}
                                                            {v.status !== 'archived' && (
                                                                <Button
                                                                    type="button"
                                                                    size="icon"
                                                                    variant="ghost"
                                                                    onClick={() => setStatus(v.id, 'archived')}
                                                                    className="h-7 w-7"
                                                                    title={t('agile.releases.archive')}
                                                                >
                                                                    <Archive className="h-3.5 w-3.5" />
                                                                </Button>
                                                            )}
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                aria-label={t('common.delete')}
                                                                onClick={() => setDeleteVersionId(v.id)}
                                                                className="h-7 w-7 text-[var(--danger-fg)]"
                                                            >
                                                                <Trash2 className="h-3.5 w-3.5" />
                                                            </Button>
                                                        </div>
                                                    )}
                                                </td>
                                            </tr>
                                        );
                                    })}
                                </tbody>
                            </table>
                        </div>
                    </Card>
                )}
            </div>

            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent className="max-w-md" data-testid="create-version-modal">
                    <DialogHeader>
                        <DialogTitle>{t('agile.releases.createVersion')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitCreate} className="space-y-4">
                        <div className="space-y-1">
                            <Label>{t('agile.releases.versionName')}</Label>
                            <Input
                                value={form.data.name}
                                onChange={(e) => form.setData('name', e.target.value)}
                                placeholder="v1.0.0"
                                required
                                data-testid="version-name-input"
                            />
                        </div>
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('agile.releases.startDate')}</Label>
                                <Input
                                    type="date"
                                    value={form.data.start_date}
                                    onChange={(e) => form.setData('start_date', e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('agile.releases.releaseDate')}</Label>
                                <Input
                                    type="date"
                                    value={form.data.release_date}
                                    onChange={(e) => form.setData('release_date', e.target.value)}
                                />
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('common.description')}</Label>
                            <Textarea
                                value={form.data.description}
                                onChange={(e) => form.setData('description', e.target.value)}
                                rows={3}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={form.processing} data-testid="version-submit-btn">
                                {t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={deleteVersionId !== null} onOpenChange={(o) => !o && setDeleteVersionId(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('ui.releasesDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('ui.releasesDeleteDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmDeleteVersion}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
