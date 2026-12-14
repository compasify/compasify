import { Head, Link, router, usePage } from '@inertiajs/react';
import { FolderPlus, Settings, Star } from 'lucide-react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { SharedPageProps } from '@/types/auth';
import type { Organization, ProjectListItem } from '@/types/org';

export default function ProjectsIndex({
    organization,
    projects,
}: {
    organization: Organization;
    projects: ProjectListItem[];
}) {
    const { t } = useTranslation();
    const { canCreateProject, starredProjectIds = [] } = usePage<SharedPageProps>().props;
    const starredSet = new Set(starredProjectIds);

    const sortedProjects = [...projects].sort((a, b) => {
        const aStar = starredSet.has(a.id) ? 1 : 0;
        const bStar = starredSet.has(b.id) ? 1 : 0;
        if (aStar !== bStar) return bStar - aStar;
        return a.name.localeCompare(b.name);
    });

    const toggleStar = (projectId: number, isStarred: boolean) => {
        if (isStarred) {
            router.delete(`/projects/${projectId}/favorite`, {
                preserveScroll: true,
                onSuccess: () => toast.success(t('projects.menu.unstarredToast')),
            });
        } else {
            router.post(
                `/projects/${projectId}/favorite`,
                {},
                {
                    preserveScroll: true,
                    onSuccess: () => toast.success(t('projects.menu.starredToast')),
                },
            );
        }
    };

    return (
        <AppShell>
            <Head title={t('projects.title')} />
            <div className="space-y-6">
                <div className="flex items-center justify-between">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight">{t('projects.title')}</h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {t('projects.subtitle', { org: organization.name })}
                        </p>
                    </div>
                    {canCreateProject && (
                        <Button asChild size="sm">
                            <Link href="/projects/create">
                                <FolderPlus className="h-4 w-4" />
                                <span>{t('projects.createProject')}</span>
                            </Link>
                        </Button>
                    )}
                </div>

                {projects.length === 0 ? (
                    <EmptyState
                        variant="projects"
                        actionLabel={t('empty.projects.cta')}
                        actionHref={canCreateProject ? '/projects/create' : undefined}
                    />
                ) : (
                    <Card className="overflow-hidden">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="sticky top-0 z-10 border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="w-10 px-3 py-3" />
                                        <th className="px-4 py-3">{t('projects.nameLabel')}</th>
                                        <th className="px-4 py-3">{t('projects.keyLabel')}</th>
                                        <th className="px-4 py-3">{t('projects.templateLabel')}</th>
                                        <th className="px-4 py-3">{t('projects.leadLabel')}</th>
                                        <th className="px-4 py-3 text-right">{t('common.actions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {sortedProjects.map((p) => {
                                        const isStarred = starredSet.has(p.id);
                                        return (
                                            <tr key={p.id} className="hover:bg-[var(--bg-surface)]">
                                                <td
                                                    className="px-3 text-center"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    <button
                                                        type="button"
                                                        onClick={() => toggleStar(p.id, isStarred)}
                                                        aria-label={
                                                            isStarred
                                                                ? t('projects.menu.unstarProject')
                                                                : t('projects.menu.starProject')
                                                        }
                                                        title={
                                                            isStarred
                                                                ? t('projects.menu.unstarProject')
                                                                : t('projects.menu.starProject')
                                                        }
                                                        data-testid={`project-star-btn-${p.id}`}
                                                        className="inline-flex h-7 w-7 items-center justify-center rounded-md text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer"
                                                    >
                                                        <Star
                                                            className={`h-4 w-4 ${
                                                                isStarred
                                                                    ? 'fill-amber-400 text-amber-400'
                                                                    : 'text-[var(--text-muted)]'
                                                            }`}
                                                        />
                                                    </button>
                                                </td>
                                                <td className="px-4" style={{ paddingBlock: 'var(--density-row-py)' }}>
                                                    <Link
                                                        href={`/projects/${p.id}/issues`}
                                                        className="flex items-center gap-2.5 font-medium hover:text-[var(--accent-fg)]"
                                                    >
                                                        <ProjectAvatar
                                                            projectId={p.id}
                                                            projectKey={p.key}
                                                            name={p.name}
                                                            color={p.avatar_color}
                                                            avatarUrl={p.avatar_url}
                                                            size="sm"
                                                        />
                                                        <span>{p.name}</span>
                                                        {p.archived_at && (
                                                            <Badge variant="warning" className="text-[10px]">
                                                                {t('projects.archivedBadge')}
                                                            </Badge>
                                                        )}
                                                    </Link>
                                                </td>
                                                <td
                                                    className="px-4 font-mono text-xs"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    {p.key}
                                                </td>
                                                <td className="px-4" style={{ paddingBlock: 'var(--density-row-py)' }}>
                                                    <Badge variant={p.template === 'scrum' ? 'primary' : 'default'}>
                                                        {p.template}
                                                    </Badge>
                                                </td>
                                                <td
                                                    className="px-4 text-xs text-[var(--text-secondary)]"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    {p.lead_name || '—'}
                                                </td>
                                                <td
                                                    className="px-4 text-right"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    <Button asChild size="sm" variant="ghost">
                                                        <Link href={`/projects/${p.id}/settings`}>
                                                            <Settings className="h-4 w-4" />
                                                        </Link>
                                                    </Button>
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
        </AppShell>
    );
}
