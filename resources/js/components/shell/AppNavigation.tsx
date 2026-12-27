import { Link, usePage } from '@inertiajs/react';
import {
    Activity,
    BookOpen,
    Bot,
    Briefcase,
    Brush,
    ChevronRight,
    Clock,
    Compass,
    DollarSign,
    FileCheck2,
    Filter,
    FolderKanban,
    GitFork,
    House,
    Inbox,
    Kanban,
    Layers,
    LayoutDashboard,
    Lightbulb,
    ListChecks,
    ListTodo,
    MessagesSquare,
    Plus,
    Scale,
    Settings,
    SlidersHorizontal,
    Star,
    Target,
    Trash2,
    UserCheck,
    Users,
    Zap,
} from 'lucide-react';
import { useChatWaiting } from '@/lib/chat/store';
import { useWaitingApprovals } from '@/components/approvals/useWaitingApprovals';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { PluginIcon } from '@/components/integrations/PluginUiSlotRenderer';
import { type TranslationKey, useTranslation } from '@/i18n';
import { isModuleEnabled } from '@/lib/modules';
import type { SharedPageProps } from '@/types/auth';
import type { Project } from '@/types/org';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

const linkClass =
    'flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-[13px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] aria-[current=page]:bg-[var(--accent-subtle)] aria-[current=page]:text-[var(--accent-fg)] aria-[current=page]:font-medium';

export function AppNavigation({ project, onNavigate }: { project?: Project | null; onNavigate?: () => void }) {
    const { t } = useTranslation();
    const { url, props } = usePage<SharedPageProps>();
    const [path] = url.split('?');
    const isAvailable = ({ href }: { href: string }) => isModuleEnabled(props.enabledModules, href);
    const organization = props.auth?.activeOrganization ?? null;
    const isGuest = props.auth?.isGuest === true;
    const waiting = useWaitingApprovals(isGuest ? null : (organization?.id ?? null));
    const chatWaiting = useChatWaiting(organization?.id ?? null);

    const starred = new Set(props.starredProjectIds);
    const projects = (props.navProjects ?? [])
        .map((p) => ({ ...p, starred: p.is_starred || starred.has(p.id) }))
        .sort((a, b) => Number(b.starred) - Number(a.starred));
    const links: { href: string; icon: typeof House; label: string; count?: number; countLabel?: TranslationKey }[] = [
        { href: '/your-work', icon: House, label: t('nav.yourWork') },
        { href: '/my-tasks', icon: ListChecks, label: t('nav.myTasks') },
        ...(isGuest
            ? []
            : [
                  {
                      href: '/chat',
                      icon: MessagesSquare,
                      label: t('chat.title'),
                      count: chatWaiting,
                      countLabel: 'chat.unreadCount' as const,
                  },
              ]),
        ...(isGuest ? [] : [{ href: '/approvals/inbox', icon: FileCheck2, label: t('nav.approvals'), count: waiting }]),
        { href: '/issues', icon: ListTodo, label: t('nav.allIssues') },
        { href: '/filters', icon: Filter, label: t('nav.filters') },
        { href: '/dashboards', icon: LayoutDashboard, label: t('nav.dashboards') },
        { href: '/goals', icon: Target, label: t('nav.goals') },
        { href: '/docs', icon: DocsLineIcon, label: t('docs.nav') },
        { href: '/designs', icon: Brush, label: t('design.library.title') },
        { href: '/teams', icon: Users, label: t('nav.teams') },
    ];
    const workspaceOpsLinks = [
        { href: '/boards', icon: Kanban, label: t('workspaceNav.crossProjectBoards') },
        { href: '/timesheets', icon: Clock, label: t('workspaceNav.timesheets') },
        { href: '/resource-planner', icon: UserCheck, label: t('workspaceNav.resourcePlanner') },
        { href: '/mission-control', icon: Compass, label: t('workspaceNav.missionControl') },
        { href: '/blueprints', icon: Layers, label: t('workspaceNav.blueprints') },
        { href: '/crm', icon: Briefcase, label: t('workspaceNav.crm') },
    ];
    const base = `/projects/${project?.id}`;
    const onProjectSettings = Boolean(project) && path === `${base}/settings`;

    const tools = project
        ? [
              { href: `${base}/inbox`, icon: Inbox, label: t('workspaceNav.projectInbox') },
              { href: `${base}/discovery`, icon: Lightbulb, label: t('workspaceNav.projectDiscovery') },
              { href: `${base}/financials`, icon: DollarSign, label: t('workspaceNav.projectFinancials') },
              { href: `${base}/governance`, icon: Scale, label: t('workspaceNav.projectGovernance') },
              { href: `${base}/board/settings`, icon: SlidersHorizontal, label: t('agile.board.boardSettings') },
              {
                  href: `/organizations/workflows?project_id=${project.id}`,
                  icon: GitFork,
                  label: t('agile.board.workflowSettings'),
              },
              { href: `${base}/automation`, icon: Zap, label: t('nav.automation') },
              { href: `${base}/agent-runs`, icon: Activity, label: t('agentConsole.title') },
              { href: `${base}/agents`, icon: Bot, label: t('projects.agents.title') },
              { href: `${base}/confluence`, icon: BookOpen, label: t('enterpriseIntegrations.sidebar.confluence') },
              { href: `${base}/trash`, icon: Trash2, label: t('trash.sidebarLink') },
          ]
        : [];
    return (
        <nav aria-label={t('nav.menu')} className="space-y-3 py-2">
            <div>
                {links.filter(isAvailable).map(({ href, icon: Icon, label, count = 0, countLabel }) => (
                    <Link
                        key={href}
                        href={href}
                        onClick={onNavigate}
                        data-testid={`${onNavigate ? 'mobile-' : ''}nav-${href.split('/')[1]}`}
                        aria-current={
                            path === href || path.startsWith(`${href}/`) || (path === '/' && href === '/your-work')
                                ? 'page'
                                : undefined
                        }
                        className={linkClass}
                    >
                        <Icon className="size-4 shrink-0" />
                        {label}
                        {count > 0 && (
                            <span className="ml-auto rounded-full bg-[var(--accent-subtle)] px-1.5 text-[11px] font-semibold text-[var(--accent-fg)]">
                                <span aria-hidden="true">{count > 99 ? '99+' : count}</span>
                                <span className="sr-only">
                                    {t(countLabel ?? 'approvalInbox.waitingCount', { count })}
                                </span>
                            </span>
                        )}
                    </Link>
                ))}
            </div>
            <details
                className="group border-t border-[var(--border-subtle)] pt-2"
                open={workspaceOpsLinks.some((item) => path === item.href || path.startsWith(`${item.href}/`))}
            >
                <summary className={`${linkClass} cursor-pointer list-none font-medium`}>
                    <Compass className="size-4 shrink-0" />
                    <span className="truncate">{t('workspaceNav.operationsSection')}</span>
                    <ChevronRight className="ml-auto size-4 shrink-0 group-open:rotate-90" />
                </summary>
                <div className="mt-0.5 space-y-0.5">
                    {workspaceOpsLinks.filter(isAvailable).map(({ href, icon: Icon, label }) => (
                        <Link
                            key={href}
                            href={href}
                            onClick={onNavigate}
                            data-testid={`${onNavigate ? 'mobile-' : ''}nav-${href.slice(1)}`}
                            aria-current={path === href || path.startsWith(`${href}/`) ? 'page' : undefined}
                            className={linkClass}
                        >
                            <Icon className="size-4 shrink-0" />
                            {label}
                        </Link>
                    ))}
                </div>
            </details>
            <div className="border-t border-[var(--border-subtle)] pt-2">
                <div className="flex items-center">
                    <Link
                        href="/projects"
                        onClick={onNavigate}
                        aria-current={path === '/projects' ? 'page' : undefined}
                        className={`${linkClass} flex-1 font-medium`}
                    >
                        <FolderKanban className="size-4" />
                        {t('nav.projects')}
                    </Link>
                    {props.canCreateProject && (
                        <Link
                            href="/projects/create"
                            onClick={onNavigate}
                            aria-label={t('nav.createProject')}
                            title={t('nav.createProject')}
                            className={linkClass}
                        >
                            <Plus className="size-4" />
                        </Link>
                    )}
                </div>
                {projects.map((p) => (
                    <Link
                        key={p.id}
                        href={`/projects/${p.id}/issues`}
                        onClick={onNavigate}
                        className={linkClass}
                        aria-current={path.startsWith(`/projects/${p.id}/`) ? 'page' : undefined}
                    >
                        <ProjectAvatar
                            projectId={p.id}
                            projectKey={p.key}
                            name={p.name}
                            color={p.avatar_color}
                            avatarUrl={p.avatar_url}
                            size="xs"
                        />
                        <span className="flex-1 truncate">{p.name}</span>
                        {p.starred && (
                            <Star
                                data-testid={`topnav-project-star-${p.id}`}
                                className="size-3.5 fill-amber-400 text-amber-400"
                            />
                        )}
                    </Link>
                ))}
            </div>
            {project && (
                <details
                    className="group border-t border-[var(--border-subtle)] pt-2"
                    open={
                        onProjectSettings ||
                        tools.some((item) => path === item.href) ||
                        path.startsWith(`${base}/apps/`)
                    }
                >
                    <summary className={`${linkClass} cursor-pointer list-none`}>
                        <Settings className="size-4 shrink-0" />
                        <span className="truncate">{t('projects.sidebar.tools')}</span>
                        <ChevronRight className="ml-auto size-4 shrink-0 group-open:rotate-90" />
                    </summary>
                    <div className="mt-0.5 space-y-0.5">
                        <Link
                            href={`${base}/settings`}
                            onClick={onNavigate}
                            data-testid="project-settings-link"
                            aria-current={onProjectSettings ? 'page' : undefined}
                            className={linkClass}
                        >
                            <Settings className="size-4 shrink-0" />
                            {t('projects.sidebar.settings')}
                        </Link>
                    </div>
                    {tools.filter(isAvailable).map(({ href, icon: Icon, label }) => (
                        <Link
                            key={href}
                            href={href}
                            onClick={onNavigate}
                            className={linkClass}
                            aria-current={path === href ? 'page' : undefined}
                        >
                            <Icon className="size-4 shrink-0" />
                            {label}
                        </Link>
                    ))}
                    {props.pluginSidebarTabs?.map((tab) => (
                        <Link
                            key={`${tab.plugin_id}:${tab.slot_id}`}
                            href={`${base}/apps/${tab.plugin_id}`}
                            onClick={onNavigate}
                            data-testid={`sidebar-plugin-tab-${tab.plugin_id}`}
                            className={linkClass}
                        >
                            <PluginIcon icon={tab.icon} className="size-4 shrink-0" />
                            {tab.title}
                        </Link>
                    ))}
                </details>
            )}
        </nav>
    );
}
