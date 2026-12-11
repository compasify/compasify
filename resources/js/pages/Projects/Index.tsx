import { Head, Link, usePage } from '@inertiajs/react';
import { FolderPlus, Settings } from 'lucide-react';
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
    const { canCreateProject } = usePage<SharedPageProps>().props;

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
                                        <th className="px-4 py-3">{t('projects.nameLabel')}</th>
                                        <th className="px-4 py-3">{t('projects.keyLabel')}</th>
                                        <th className="px-4 py-3">{t('projects.templateLabel')}</th>
                                        <th className="px-4 py-3">{t('projects.leadLabel')}</th>
                                        <th className="px-4 py-3 text-right">{t('common.actions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {projects.map((p) => (
                                        <tr key={p.id} className="hover:bg-[var(--bg-surface)]">
                                            <td className="px-4" style={{ paddingBlock: 'var(--density-row-py)' }}>
                                                <Link
                                                    href={`/projects/${p.id}/issues`}
                                                    className="flex items-center gap-2.5 font-medium hover:text-[var(--accent-fg)]"
                                                >
                                                    <ProjectAvatar
                                                        projectKey={p.key}
                                                        name={p.name}
                                                        color={p.avatar_color}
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
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    </Card>
                )}
            </div>
        </AppShell>
    );
}
