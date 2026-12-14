import { Head, Link, usePage } from '@inertiajs/react';
import { ArrowRight, Building2, CheckSquare, FolderPlus, Shield, Target, Users } from 'lucide-react';
import { EmptyState } from '@/components/empty/EmptyState';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { OnboardingChecklist } from '@/components/onboarding/OnboardingChecklist';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { SharedPageProps } from '@/types/auth';
import type { Organization, Project, TeamSummaryDto } from '@/types/org';

export default function YourWorkIndex({
    organization,
    recentProjects,
    teams,
}: {
    organization: Organization;
    recentProjects: Project[];
    teams: TeamSummaryDto[];
}) {
    const { t } = useTranslation();
    const { auth, canCreateProject, onboarding } = usePage<SharedPageProps>().props;
    const user = auth.user;

    return (
        <AppShell>
            <Head title={t('yourWork.title')} />
            <div className="space-y-6">
                <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight">{t('yourWork.title')}</h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {t('yourWork.subtitle', { name: user?.name ?? '' })}
                        </p>
                    </div>
                    {canCreateProject && (
                        <Button asChild variant="outline" size="sm">
                            <Link href="/projects/create">
                                <FolderPlus className="h-4 w-4" />
                                <span>{t('projects.createProject')}</span>
                            </Link>
                        </Button>
                    )}
                </div>

                <OnboardingChecklist onboarding={onboarding} />

                <section className="space-y-3">
                    <div className="flex items-center justify-between">
                        <h2 className="text-sm font-semibold uppercase tracking-wider text-[var(--text-secondary)]">
                            {t('yourWork.recentProjects', { org: organization.name })}
                        </h2>
                        <Link href="/projects" className="text-xs font-medium text-[var(--accent-fg)] hover:underline">
                            {t('nav.viewAllProjects')}
                        </Link>
                    </div>

                    {recentProjects.length === 0 ? (
                        <EmptyState
                            variant="projects"
                            title={t('empty.projects.title')}
                            description={t('yourWork.noProjects')}
                            actionLabel={t('yourWork.createFirstProject')}
                            actionHref={canCreateProject ? '/projects/create' : undefined}
                        />
                    ) : (
                        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                            {recentProjects.map((project) => (
                                <Link key={project.id} href={`/projects/${project.id}/board`}>
                                    <Card className="h-full transition-colors hover:border-[var(--accent-primary)]">
                                        <CardHeader className="flex-row items-start gap-3 space-y-0 pb-2">
                                            <ProjectAvatar
                                                projectId={project.id}
                                                projectKey={project.key}
                                                name={project.name}
                                                color={project.avatar_color}
                                                avatarUrl={project.avatar_url}
                                                avatarPath={project.avatar_path}
                                                size="md"
                                            />
                                            <div className="min-w-0 flex-1">
                                                <CardTitle className="truncate text-sm">{project.name}</CardTitle>
                                                <CardDescription className="text-xs font-mono uppercase">
                                                    {project.key} · {project.template}
                                                </CardDescription>
                                            </div>
                                        </CardHeader>
                                        <CardContent>
                                            <p className="line-clamp-2 text-xs text-[var(--text-muted)]">
                                                {project.description ||
                                                    (project.template === 'scrum'
                                                        ? t('projects.scrumDesc')
                                                        : t('projects.kanbanDesc'))}
                                            </p>
                                        </CardContent>
                                    </Card>
                                </Link>
                            ))}
                        </div>
                    )}
                </section>

                <div className="grid gap-6 lg:grid-cols-3">
                    <Card className="lg:col-span-2">
                        <CardHeader className="flex-row items-center justify-between space-y-0">
                            <CardTitle className="text-base">{t('yourWork.yourTeams')}</CardTitle>
                            <Link href="/teams" className="text-xs font-medium text-[var(--accent-fg)] hover:underline">
                                {t('nav.teams')}
                            </Link>
                        </CardHeader>
                        <CardContent>
                            {teams.length === 0 ? (
                                <p className="py-4 text-sm text-[var(--text-muted)]">{t('yourWork.noTeams')}</p>
                            ) : (
                                <div className="divide-y divide-[var(--border-subtle)]">
                                    {teams.map((team) => (
                                        <Link
                                            key={team.id}
                                            href={`/teams/${team.id}`}
                                            className="flex items-center justify-between py-2.5 hover:bg-[var(--bg-surface)] px-2 rounded-md -mx-2"
                                        >
                                            <div className="flex items-center gap-3">
                                                <span
                                                    className="flex h-7 w-7 items-center justify-center rounded-full text-[11px] font-bold text-white"
                                                    style={{ backgroundColor: team.avatar_color }}
                                                >
                                                    {team.name.slice(0, 2).toUpperCase()}
                                                </span>
                                                <div>
                                                    <p className="text-sm font-medium">{team.name}</p>
                                                    <p className="text-xs font-mono text-[var(--text-muted)]">
                                                        @{team.handle}
                                                    </p>
                                                </div>
                                            </div>
                                            <ArrowRight className="h-4 w-4 text-[var(--text-muted)]" />
                                        </Link>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('yourWork.quickLinks')}</CardTitle>
                            <CardDescription className="text-xs">
                                <Badge variant="primary">{organization.name}</Badge>
                            </CardDescription>
                        </CardHeader>
                        <CardContent className="space-y-2">
                            <Button asChild variant="outline" className="w-full justify-start">
                                <Link href="/my-tasks" data-testid="quick-link-my-tasks">
                                    <CheckSquare className="h-4 w-4" />
                                    <span>{t('views.myTasks.title')}</span>
                                </Link>
                            </Button>
                            <Button asChild variant="outline" className="w-full justify-start">
                                <Link href="/goals" data-testid="quick-link-goals">
                                    <Target className="h-4 w-4" />
                                    <span>{t('views.goals.title')}</span>
                                </Link>
                            </Button>
                            <Button asChild variant="outline" className="w-full justify-start">
                                <Link href="/organizations/settings">
                                    <Building2 className="h-4 w-4" />
                                    <span>{t('yourWork.goToOrgSettings')}</span>
                                </Link>
                            </Button>
                            <Button asChild variant="outline" className="w-full justify-start">
                                <Link href="/organizations/members">
                                    <Users className="h-4 w-4" />
                                    <span>{t('yourWork.goToMembers')}</span>
                                </Link>
                            </Button>
                            <Button asChild variant="outline" className="w-full justify-start">
                                <Link href="/organizations/permission-schemes">
                                    <Shield className="h-4 w-4" />
                                    <span>{t('yourWork.goToSchemes')}</span>
                                </Link>
                            </Button>
                        </CardContent>
                    </Card>
                </div>
            </div>
        </AppShell>
    );
}
