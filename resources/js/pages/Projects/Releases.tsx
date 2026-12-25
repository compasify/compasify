import { Head, Link, router, useForm } from '@inertiajs/react';
import { Archive, CheckCircle2, Pencil, Plus, Trash2 } from 'lucide-react';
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
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { Project } from '@/types/org';

interface VersionSummaryDto {
    id: number;
    project_id: number;
    name: string;
    description: string | null;
    status: 'unreleased' | 'released' | 'archived';
    sharing_scope?: 'none' | 'descendants' | 'hierarchy' | 'tree' | 'system';
    start_date: string | null;
    release_date: string | null;
    released_at: string | null;
    lead_id: number | null;
    lead: Pick<UserSummary, 'id' | 'name'> | null;
    total_count: number;
    to_do_count: number;
    in_progress_count: number;
    done_count: number;
}

export default function ProjectReleases({
    project,
    versions,
    users = [],
    canAdminister,
}: {
    project: Project;
    versions: VersionSummaryDto[];
    users?: Pick<UserSummary, 'id' | 'name'>[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();
    const search = useProjectSearch();
    const visible = versions.filter(
        (v) => search.includes(v.status) && search.matches(v.name, v.description, v.lead?.name),
    );
    const [open, setOpen] = useState(false);
    const [editingId, setEditingId] = useState<number | null>(null);
    const [deleteVersionId, setDeleteVersionId] = useState<number | null>(null);

    const form = useForm({
        name: '',
        description: '',
        start_date: '',
        release_date: '',
        lead_id: 'none',
        sharing_scope: 'none' as 'none' | 'descendants' | 'hierarchy' | 'tree' | 'system',
    });

    const openEditor = (version?: VersionSummaryDto) => {
        form.clearErrors();
        form.setData({
            name: version?.name ?? '',
            description: version?.description ?? '',
            start_date: version?.start_date ?? '',
            release_date: version?.release_date ?? '',
            lead_id: version?.lead_id == null ? 'none' : String(version.lead_id),
            sharing_scope: version?.sharing_scope ?? 'none',
        });
        setEditingId(version?.id ?? null);
        setOpen(true);
    };

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.transform((data) => ({
            ...data,
            start_date: data.start_date || null,
            release_date: data.release_date || null,
            lead_id: data.lead_id === 'none' ? null : Number(data.lead_id),
        }));
        const baseUrl = `/projects/${project.id}/releases`;
        const options = { preserveScroll: true, onSuccess: () => setOpen(false) };
        if (editingId === null) form.post(baseUrl, options);
        else form.patch(`${baseUrl}/${editingId}`, options);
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
                <div className="flex flex-wrap items-center justify-end empty:hidden gap-3">
                    {versions.length > 0 && (
                        <ProjectSearch
                            {...search.controls}
                            empty={!visible.length}
                            options={{
                                unreleased: t('agile.releases.statusUnreleased'),
                                released: t('agile.releases.statusReleased'),
                                archived: t('agile.releases.statusArchived'),
                            }}
                        />
                    )}
                    {canAdminister && (
                        <Button type="button" size="sm" onClick={() => openEditor()} data-testid="create-version-btn">
                            <Plus className="h-4 w-4" />
                            <span>{t('agile.releases.createVersion')}</span>
                        </Button>
                    )}
                </div>

                {versions.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('agile.releases.noVersions')}
                        description={t('agile.releases.noVersionsHint')}
                        actionLabel={canAdminister ? t('agile.releases.createVersion') : undefined}
                        onAction={canAdminister ? () => openEditor() : undefined}
                    />
                ) : visible.length === 0 ? (
                    <p className="py-8 text-center text-sm text-[var(--text-muted)]">{t('common.noResults')}</p>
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
                                        <th className="px-4 py-2.5">{t('agile.releases.lead')}</th>
                                        <th className="px-4 py-2.5 text-right">{t('common.actions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {visible.map((v) => {
                                        const total = v.total_count || 0;
                                        const donePct = total > 0 ? Math.round((v.done_count / total) * 100) : 0;
                                        const inProgPct =
                                            total > 0 ? Math.round((v.in_progress_count / total) * 100) : 0;
                                        const progressLabel = [
                                            t('ui.releaseDoneCount', { done: v.done_count, total: v.total_count }),
                                            v.in_progress_count > 0 &&
                                                t('ui.releaseInProgressCount', { count: v.in_progress_count }),
                                        ]
                                            .filter(Boolean)
                                            .join(' · ');
                                        return (
                                            <tr key={v.id} className="hover:bg-[var(--bg-surface)]">
                                                <td className="px-4 py-3">
                                                    <div className="flex flex-wrap items-center gap-1.5">
                                                        <Link
                                                            href={`/projects/${project.id}/releases/${v.id}`}
                                                            className="font-semibold text-[var(--accent-fg)] hover:underline"
                                                            data-testid={`release-link-${v.id}`}
                                                        >
                                                            {v.name}
                                                        </Link>
                                                        {v.sharing_scope && v.sharing_scope !== 'none' && (
                                                            <Badge variant="outline" className="text-[10px]">
                                                                {t(`releaseSharing.${v.sharing_scope}` as never)}
                                                            </Badge>
                                                        )}
                                                    </div>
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
                                                    <Tooltip>
                                                        <TooltipTrigger asChild>
                                                            <Link
                                                                href={`/projects/${project.id}/issues?fix_version_id=${v.id}`}
                                                                aria-label={`${t('agile.openInList')} — ${v.name}: ${progressLabel}`}
                                                                className="block text-[11px] text-[var(--accent-fg)] hover:underline"
                                                                data-testid={`release-progress-${v.id}`}
                                                            >
                                                                <span className="flex h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                                                    <span
                                                                        className="h-full bg-[#1F845A]"
                                                                        style={{ width: `${donePct}%` }}
                                                                    />
                                                                    <span
                                                                        className="h-full bg-[#0C66E4]"
                                                                        style={{ width: `${inProgPct}%` }}
                                                                    />
                                                                </span>
                                                                <span className="mt-1 block">{progressLabel}</span>
                                                            </Link>
                                                        </TooltipTrigger>
                                                        <TooltipContent>
                                                            <ul className="space-y-1">
                                                                {[
                                                                    {
                                                                        label: t('ui.statusDoneCount', {
                                                                            count: v.done_count,
                                                                        }),
                                                                        color: 'bg-[#1F845A]',
                                                                    },
                                                                    {
                                                                        label: t('ui.statusInProgressCount', {
                                                                            count: v.in_progress_count,
                                                                        }),
                                                                        color: 'bg-[#0C66E4]',
                                                                    },
                                                                    {
                                                                        label: t('ui.statusToDoCount', {
                                                                            count: v.to_do_count,
                                                                        }),
                                                                        color: 'bg-[var(--bg-subtle)]',
                                                                    },
                                                                ].map(({ label, color }) => (
                                                                    <li
                                                                        key={label}
                                                                        className="flex items-center gap-1.5"
                                                                    >
                                                                        <span
                                                                            className={`h-2 w-2 rounded-full border border-[var(--border-default)] ${color}`}
                                                                        />
                                                                        {label}
                                                                    </li>
                                                                ))}
                                                            </ul>
                                                        </TooltipContent>
                                                    </Tooltip>
                                                </td>
                                                <td className="px-4 py-3 text-xs text-[var(--text-muted)]">
                                                    {v.release_date ?? '—'}
                                                </td>
                                                <td className="px-4 py-3 text-xs text-[var(--text-secondary)]">
                                                    {v.lead?.name ?? '—'}
                                                </td>
                                                <td className="px-4 py-3 text-right">
                                                    {canAdminister && (
                                                        <div className="inline-flex items-center gap-1">
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                className="h-7 w-7"
                                                                aria-label={t('common.edit')}
                                                                onClick={() => openEditor(v)}
                                                            >
                                                                <Pencil className="h-3.5 w-3.5" />
                                                            </Button>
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
                        <DialogTitle>
                            {t(editingId === null ? 'agile.releases.createVersion' : 'agile.releases.editVersion')}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submit} className="space-y-4">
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
                            <Label htmlFor="version-lead">{t('agile.releases.lead')}</Label>
                            <Select value={form.data.lead_id} onValueChange={(id) => form.setData('lead_id', id)}>
                                <SelectTrigger id="version-lead">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="none">{t('common.none')}</SelectItem>
                                    {users.map((user) => (
                                        <SelectItem key={user.id} value={String(user.id)}>
                                            {user.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="version-sharing">{t('releaseSharing.label')}</Label>
                            <Select
                                value={form.data.sharing_scope}
                                onValueChange={(scope) =>
                                    form.setData(
                                        'sharing_scope',
                                        scope as 'none' | 'descendants' | 'hierarchy' | 'tree' | 'system',
                                    )
                                }
                            >
                                <SelectTrigger id="version-sharing" data-testid="version-sharing-select">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="none">{t('releaseSharing.none')}</SelectItem>
                                    <SelectItem value="descendants">{t('releaseSharing.descendants')}</SelectItem>
                                    <SelectItem value="hierarchy">{t('releaseSharing.hierarchy')}</SelectItem>
                                    <SelectItem value="tree">{t('releaseSharing.tree')}</SelectItem>
                                    <SelectItem value="system">{t('releaseSharing.system')}</SelectItem>
                                </SelectContent>
                            </Select>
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
                                {t(editingId === null ? 'common.create' : 'common.save')}
                            </Button>
                        </div>
                        {Object.entries(form.errors).map(([field, message]) => (
                            <p key={field} className="text-xs text-[var(--danger-fg)]" role="alert">
                                {message}
                            </p>
                        ))}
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
