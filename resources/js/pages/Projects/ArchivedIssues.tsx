import { Head, Link, router } from '@inertiajs/react';
import { ArchiveRestore, Search, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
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
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { IssueTypeDto, PriorityDto, StatusDto } from '@/types/issue';
import type { Project } from '@/types/org';

interface ArchivedIssueRow {
    id: number;
    key: string;
    summary: string;
    issue_type: IssueTypeDto;
    status: StatusDto;
    priority: PriorityDto;
    assignee: UserSummary | null;
    archived_at: string | null;
    archived_by: number | null;
    archived_by_user: UserSummary | null;
    updated_at: string;
    can_restore: boolean;
    can_delete: boolean;
}

export default function ProjectArchivedIssues({
    project,
    issues = [],
    searchQuery = '',
}: {
    project: Project;
    issues?: ArchivedIssueRow[];
    searchQuery?: string;
}) {
    const { t, locale } = useTranslation();
    const [q, setQ] = useState(searchQuery);
    const [deleteTarget, setDeleteTarget] = useState<ArchivedIssueRow | null>(null);

    const submitSearch = (e: React.FormEvent) => {
        e.preventDefault();
        router.get(`/projects/${project.id}/archived`, q.trim() ? { q: q.trim() } : {}, {
            preserveState: true,
            replace: true,
        });
    };

    const handleRestore = (item: ArchivedIssueRow) => {
        router.delete(`/issues/${item.id}/archive`, {
            preserveScroll: true,
            onSuccess: () => toast.success(t('projects.archivedPage.restoreSuccess', { key: item.key })),
        });
    };

    const confirmPermanentDelete = () => {
        if (!deleteTarget) return;
        const target = deleteTarget;
        router.delete(`/issues/${target.id}?redirect_back=1`, {
            preserveScroll: true,
            onSuccess: () => toast.success(t('projects.archivedPage.deleteSuccess', { key: target.key })),
            onFinish: () => setDeleteTarget(null),
        });
    };

    return (
        <ProjectLayout project={project} activeTab="archived" tabs>
            <Head title={`${project.key} · ${t('projects.archivedPage.title')}`} />
            <div className="space-y-5" data-testid="project-archived-page">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <form onSubmit={submitSearch} className="flex max-w-full items-center gap-1.5">
                        <div className="relative">
                            <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                            <Input
                                value={q}
                                onChange={(e) => setQ(e.target.value)}
                                placeholder={t('projects.archivedPage.searchPlaceholder')}
                                type="search"
                                aria-label={t('projects.archivedPage.searchPlaceholder')}
                                className="h-8 w-48 max-w-full pl-7 text-[13px]"
                                data-testid="archived-search-input"
                            />
                        </div>
                        <Button type="submit" size="sm" variant="outline" className="h-8 text-xs">
                            {t('common.search')}
                        </Button>
                    </form>
                </div>

                {issues.length === 0 && searchQuery ? (
                    <p role="status">{t('common.noResults')}</p>
                ) : issues.length === 0 ? (
                    <EmptyState
                        variant="issues"
                        title={t('projects.archivedPage.emptyTitle')}
                        description={t('projects.archivedPage.emptyDesc')}
                    />
                ) : (
                    <Card className="overflow-hidden">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('ui.colKey')}</th>
                                        <th className="px-4 py-2.5">{t('globalCreate.summaryLabel')}</th>
                                        <th className="px-4 py-2.5">{t('issues.status')}</th>
                                        <th className="px-4 py-2.5">{t('issues.priority')}</th>
                                        <th className="px-4 py-2.5">{t('projects.archivedPage.archivedAt')}</th>
                                        <th className="px-4 py-2.5">{t('projects.archivedPage.archivedBy')}</th>
                                        <th className="px-4 py-2.5 text-right">{t('common.actions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {issues.map((item) => (
                                        <tr
                                            key={item.id}
                                            data-testid={`archived-row-${item.key}`}
                                            className="hover:bg-[var(--bg-surface)]"
                                        >
                                            <td className="px-4 py-2.5 font-mono text-xs font-semibold">
                                                <Link
                                                    href={`/browse/${item.key}`}
                                                    className="inline-flex items-center gap-1.5 text-[var(--accent-fg)] hover:underline"
                                                >
                                                    <IssueTypeIcon
                                                        slug={item.issue_type.slug}
                                                        icon={item.issue_type.icon}
                                                        color={item.issue_type.color}
                                                        size={14}
                                                    />
                                                    <span>{item.key}</span>
                                                </Link>
                                            </td>
                                            <td className="px-4 py-2.5 font-medium">
                                                <Link href={`/browse/${item.key}`} className="hover:underline">
                                                    {item.summary}
                                                </Link>
                                            </td>
                                            <td className="px-4 py-2.5">
                                                <StatusBadge
                                                    name={item.status.name}
                                                    category={item.status.category}
                                                    className="text-[10px]"
                                                />
                                            </td>
                                            <td className="px-4 py-2.5 text-xs text-[var(--text-secondary)]">
                                                <span className="inline-flex items-center gap-1.5">
                                                    <PriorityIcon
                                                        slug={item.priority.slug}
                                                        color={item.priority.color}
                                                        size={13}
                                                    />
                                                    <span>{item.priority.name}</span>
                                                </span>
                                            </td>
                                            <td className="px-4 py-2.5 text-xs text-[var(--text-muted)]">
                                                {item.archived_at
                                                    ? new Date(item.archived_at).toLocaleString(locale)
                                                    : '—'}
                                            </td>
                                            <td className="px-4 py-2.5 text-xs text-[var(--text-secondary)]">
                                                {item.archived_by_user?.name ?? '—'}
                                            </td>
                                            <td className="px-4 py-2.5 text-right">
                                                <div className="inline-flex items-center gap-1">
                                                    {item.can_restore && (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            onClick={() => handleRestore(item)}
                                                            data-testid={`restore-issue-${item.key}`}
                                                            className="h-7 gap-1 text-xs"
                                                        >
                                                            <ArchiveRestore className="h-3.5 w-3.5" />
                                                            <span>{t('projects.archivedPage.restore')}</span>
                                                        </Button>
                                                    )}
                                                    {item.can_delete && (
                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            onClick={() => setDeleteTarget(item)}
                                                            data-testid={`delete-archived-issue-${item.key}`}
                                                            aria-label={t('projects.archivedPage.permanentDelete')}
                                                            className="h-7 w-7 text-[var(--danger-fg)]"
                                                        >
                                                            <Trash2 className="h-3.5 w-3.5" />
                                                        </Button>
                                                    )}
                                                </div>
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    </Card>
                )}
            </div>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent data-testid="delete-archived-issue-dialog">
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {deleteTarget
                                ? t('projects.archivedPage.permanentDeleteTitle', { key: deleteTarget.key })
                                : t('common.confirmDeleteTitle')}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {deleteTarget
                                ? t('projects.archivedPage.permanentDeleteDesc', { key: deleteTarget.key })
                                : t('common.confirmDeleteDesc')}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            onClick={confirmPermanentDelete}
                            data-testid="confirm-delete-archived-issue-btn"
                        >
                            {t('projects.archivedPage.permanentDelete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
