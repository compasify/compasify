import { Head, Link } from '@inertiajs/react';
import { FolderKanban, FolderPlus, Settings } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { Organization, ProjectListItem } from '@/types/org';

export default function ProjectsIndex({
    organization,
    projects,
}: {
    organization: Organization;
    projects: ProjectListItem[];
}) {
    const { t } = useTranslation();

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
                    <Button asChild size="sm">
                        <Link href="/projects/create">
                            <FolderPlus className="h-4 w-4" />
                            <span>{t('projects.createProject')}</span>
                        </Link>
                    </Button>
                </div>

                {projects.length === 0 ? (
                    <Card>
                        <CardContent className="flex flex-col items-center justify-center py-12 text-center gap-3">
                            <FolderKanban className="h-8 w-8 text-[var(--text-muted)]" />
                            <p className="text-sm text-[var(--text-muted)]">{t('yourWork.noProjects')}</p>
                            <Button asChild size="sm">
                                <Link href="/projects/create">{t('yourWork.createFirstProject')}</Link>
                            </Button>
                        </CardContent>
                    </Card>
                ) : (
                    <Card className="overflow-hidden">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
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
                                            <td className="px-4 py-3">
                                                <Link
                                                    href={`/projects/${p.id}/issues`}
                                                    className="flex items-center gap-2.5 font-medium hover:text-[var(--accent-fg)]"
                                                >
                                                    <span
                                                        className="flex h-7 w-7 shrink-0 items-center justify-center rounded text-[11px] font-bold text-white"
                                                        style={{ backgroundColor: p.avatar_color }}
                                                    >
                                                        {p.key.slice(0, 2)}
                                                    </span>
                                                    <span>{p.name}</span>
                                                    {p.archived_at && (
                                                        <Badge variant="warning" className="text-[10px]">
                                                            {t('projects.archivedBadge')}
                                                        </Badge>
                                                    )}
                                                </Link>
                                            </td>
                                            <td className="px-4 py-3 font-mono text-xs">{p.key}</td>
                                            <td className="px-4 py-3">
                                                <Badge variant={p.template === 'scrum' ? 'primary' : 'default'}>
                                                    {p.template}
                                                </Badge>
                                            </td>
                                            <td className="px-4 py-3 text-xs text-[var(--text-secondary)]">
                                                {p.lead_name || '—'}
                                            </td>
                                            <td className="px-4 py-3 text-right">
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
