import { Head, Link, usePage } from '@inertiajs/react';
import { ArrowRight, Building2, CheckSquare, FolderPlus, Shield, Target, Users } from 'lucide-react';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssueTypeIcon, PriorityIcon, ProjectAvatar, StatusBadge } from '@/components/icons/JiraIcons';
import { ReviewRequestsCard } from '@/components/merge-requests/ReviewRequestsCard';
import { OnboardingChecklist } from '@/components/onboarding/OnboardingChecklist';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { formatShortDate } from '@/components/boards/boardView';
import { useTranslation } from '@/i18n';
import { isModuleEnabled } from '@/lib/modules';
import { AppShell } from '@/layouts/AppShell';
import type { SharedPageProps } from '@/types/auth';
import type { IssueTypeDto, PriorityDto, StatusDto } from '@/types/issue';
import type { Organization, Project, TeamSummaryDto } from '@/types/org';
import { getInitials } from '@/lib/utils';

interface WorkItemDto {
    id: number;
    key: string;
    summary: string;
    issue_type: IssueTypeDto;
    status: StatusDto;
    priority: PriorityDto;
    due_date: string | null;
    is_overdue: boolean;
    updated_at: string;
}

function WorkItemRow({ item }: { item: WorkItemDto }) {
    const { t, locale } = useTranslation();
    return (
        <Link
            href={`/browse/${item.key}`}
            data-testid={`work-item-${item.key}`}
            className="-mx-2 flex items-center gap-2 rounded-md px-2 py-2 text-sm hover:bg-[var(--bg-surface)]"
        >
            <IssueTypeIcon
                slug={item.issue_type.slug}
                icon={item.issue_type.icon}
                color={item.issue_type.color}
                size={16}
            />
            <span className="shrink-0 font-mono text-xs text-[var(--text-muted)]">{item.key}</span>
            <span className="min-w-0 flex-1">
                <span className="block truncate font-medium">{item.summary}</span>
                {item.due_date && (
                    <span
                        className={`block truncate text-xs ${
                            item.is_overdue ? 'font-semibold text-[var(--danger-fg)]' : 'text-[var(--text-muted)]'
                        }`}
                    >
                        {item.is_overdue && `${t('yourWork.overdue')} · `}
                        {t('yourWork.dueOn', { date: formatShortDate(item.due_date, locale) })}
                    </span>
                )}
            </span>
            <span className="hidden shrink-0 sm:inline-flex">
                <StatusBadge name={item.status.name} category={item.status.category} />
            </span>
            <span className="inline-flex shrink-0" role="img" aria-label={item.priority.name}>
                <PriorityIcon slug={item.priority.slug} color={item.priority.color} size={16} />
            </span>
        </Link>
    );
}

export default function YourWorkIndex({
    organization,
    recentProjects,
    teams,
    assignedIssues,
    assignedTotal,
    recentIssues,
}: {
    organization: Organization;
    recentProjects: Project[];
    teams: TeamSummaryDto[];
    assignedIssues: WorkItemDto[];
    assignedTotal: number;
    recentIssues: WorkItemDto[];
}) {
    const { t } = useTranslation();
    const { auth, canCreateProject, enabledModules, onboarding } = usePage<SharedPageProps>().props;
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

                <div className="grid gap-6 lg:grid-cols-2">
                    <Card data-testid="your-work-assigned">
                        <CardHeader className="flex-row items-center justify-between space-y-0">
                            <CardTitle className="text-base">{t('yourWork.assignedToMe')}</CardTitle>
                            <Link
                                href={`/my-tasks?org_id=${organization.id}`}
                                className="text-xs font-medium text-[var(--accent-fg)] hover:underline"
                            >
                                {t('yourWork.viewAllTasks', { count: assignedTotal })}
                            </Link>
                        </CardHeader>
                        <CardContent>
                            {assignedIssues.length === 0 ? (
                                <p className="py-4 text-sm text-[var(--text-muted)]">{t('yourWork.assignedEmpty')}</p>
                            ) : (
                                assignedIssues.map((item) => <WorkItemRow key={item.id} item={item} />)
                            )}
                        </CardContent>
                    </Card>

                    <Card data-testid="your-work-recent">
                        <CardHeader>
                            <CardTitle className="text-base">{t('yourWork.recentlyUpdated')}</CardTitle>
                            <CardDescription className="text-xs">{t('yourWork.recentlyUpdatedHint')}</CardDescription>
                        </CardHeader>
                        <CardContent>
                            {recentIssues.length === 0 ? (
                                <p className="py-4 text-sm text-[var(--text-muted)]">{t('yourWork.recentEmpty')}</p>
                            ) : (
                                recentIssues.map((item) => <WorkItemRow key={item.id} item={item} />)
                            )}
                        </CardContent>
                    </Card>
                </div>

                <ReviewRequestsCard organizationId={organization.id} />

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
                                                <CardDescription className="text-xs">
                                                    <span className="font-mono uppercase">{project.key}</span> ·{' '}
                                                    {project.template === 'kanban'
                                                        ? t('projects.kanban')
                                                        : t('projects.scrum')}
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
                                                    {getInitials(team.name)}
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
                            {isModuleEnabled(enabledModules, '/goals') && (
                                <Button asChild variant="outline" className="w-full justify-start">
                                    <Link href="/goals" data-testid="quick-link-goals">
                                        <Target className="h-4 w-4" />
                                        <span>{t('views.goals.title')}</span>
                                    </Link>
                                </Button>
                            )}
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
