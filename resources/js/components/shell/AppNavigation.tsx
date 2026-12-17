import { Link, router, usePage } from '@inertiajs/react';
import {
    Activity,
    AlertTriangle,
    Blocks,
    BookOpen,
    Bot,
    Briefcase,
    ChevronRight,
    Clock,
    Compass,
    DollarSign,
    FileText,
    Files,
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
    Palette,
    PenTool,
    Plus,
    Scale,
    Settings,
    Shield,
    SlidersHorizontal,
    Star,
    Tag,
    Target,
    Trash2,
    UserCheck,
    Users,
    Zap,
} from 'lucide-react';
import { type MouseEvent, useEffect, useState } from 'react';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { PluginIcon } from '@/components/integrations/PluginUiSlotRenderer';
import { AdminSidebarMenu, type AdminSubMenuItem } from '@/components/shell/AdminSidebarMenu';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { Project } from '@/types/org';

const linkClass =
    'flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-[13px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] aria-[current=page]:bg-[var(--accent-subtle)] aria-[current=page]:text-[var(--accent-fg)] aria-[current=page]:font-medium';

export function AppNavigation({ project, onNavigate }: { project?: Project | null; onNavigate?: () => void }) {
    const { t } = useTranslation();
    const { url, props } = usePage<SharedPageProps>();
    const [path, queryString = ''] = url.split('?');
    const [liveSettingsSection, setLiveSettingsSection] = useState<string | null>(() =>
        new URLSearchParams(queryString).get('section'),
    );

    useEffect(() => {
        setLiveSettingsSection(new URLSearchParams(queryString).get('section'));
    }, [queryString]);

    useEffect(() => {
        function onSectionChange(event: Event) {
            const next = (event as CustomEvent<string>).detail;
            if (typeof next === 'string') setLiveSettingsSection(next);
        }
        window.addEventListener('compasify:project-settings-section', onSectionChange);
        return () => window.removeEventListener('compasify:project-settings-section', onSectionChange);
    }, []);

    const starred = new Set(props.starredProjectIds);
    const projects = (props.navProjects ?? [])
        .map((p) => ({ ...p, starred: p.is_starred || starred.has(p.id) }))
        .sort((a, b) => Number(b.starred) - Number(a.starred));
    const links = [
        { href: '/your-work', icon: House, label: t('nav.yourWork') },
        { href: '/my-tasks', icon: ListChecks, label: t('nav.myTasks') },
        { href: '/issues', icon: ListTodo, label: t('nav.allIssues') },
        { href: '/filters', icon: Filter, label: t('nav.filters') },
        { href: '/dashboards', icon: LayoutDashboard, label: t('nav.dashboards') },
        { href: '/goals', icon: Target, label: t('nav.goals') },
        { href: '/docs', icon: Files, label: t('docs.nav') },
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
    const activeSettingsSection = onProjectSettings ? liveSettingsSection || 'general' : null;

    function navigateSettings(event: MouseEvent<HTMLAnchorElement>, href: string, onSelect?: () => void) {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) {
            return;
        }
        if (onSelect) {
            event.preventDefault();
            onSelect();
            onNavigate?.();
            return;
        }
        if (typeof router.visit === 'function') {
            event.preventDefault();
            onNavigate?.();
            router.visit(href);
        }
    }

    function selectProjectSettingsSection(section: string) {
        setLiveSettingsSection(section);
        if (typeof window !== 'undefined') {
            const nextUrl = new URL(window.location.href);
            nextUrl.searchParams.set('section', section);
            window.history.replaceState(window.history.state, '', nextUrl.toString());
            window.dispatchEvent(new CustomEvent('compasify:project-settings-section', { detail: section }));
        }
    }

    const projectSettingsItems: AdminSubMenuItem[] = project
        ? [
              { id: 'general', label: t('projects.settingsNav.general'), icon: Settings },
              { id: 'schemes', label: t('projects.settingsNav.schemes'), icon: Shield },
              { id: 'issues', label: t('projects.settingsNav.issues'), icon: Tag },
              { id: 'access', label: t('projects.settingsNav.access'), icon: Users },
              { id: 'integrations', label: t('projects.settingsNav.integrations'), icon: Blocks },
              { id: 'appearance', label: t('projects.settingsNav.appearance'), icon: Palette },
              { id: 'templates', label: t('projects.settingsNav.templates'), icon: FileText },
              { id: 'agents', label: t('projects.settingsNav.agents'), icon: Bot },
              { id: 'danger', label: t('projects.settingsNav.danger'), icon: AlertTriangle },
          ].map((item) => ({
              id: `project-settings-${item.id}`,
              label: item.label,
              href: `${base}/settings?section=${item.id}`,
              icon: item.icon,
              active: activeSettingsSection === item.id,
              onSelect: onProjectSettings ? () => selectProjectSettingsSection(item.id) : undefined,
          }))
        : [];

    const tools = project
        ? [
              { href: `${base}/inbox`, icon: Inbox, label: t('workspaceNav.projectInbox') },
              { href: `${base}/discovery`, icon: Lightbulb, label: t('workspaceNav.projectDiscovery') },
              { href: `${base}/financials`, icon: DollarSign, label: t('workspaceNav.projectFinancials') },
              { href: `${base}/governance`, icon: Scale, label: t('workspaceNav.projectGovernance') },
              { href: `${base}/whiteboards`, icon: PenTool, label: t('workspaceNav.projectWhiteboards') },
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
                {links.map(({ href, icon: Icon, label }) => (
                    <Link
                        key={href}
                        href={href}
                        onClick={onNavigate}
                        data-testid={`${onNavigate ? 'mobile-' : ''}nav-${href.slice(1)}`}
                        aria-current={
                            path === href || path.startsWith(`${href}/`) || (path === '/' && href === '/your-work')
                                ? 'page'
                                : undefined
                        }
                        className={linkClass}
                    >
                        <Icon className="size-4 shrink-0" />
                        {label}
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
                    {workspaceOpsLinks.map(({ href, icon: Icon, label }) => (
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
                        <AdminSidebarMenu
                            id="project-settings"
                            label={t('projects.sidebar.settings')}
                            icon={Settings}
                            items={projectSettingsItems}
                            onNavigate={navigateSettings}
                        />
                    </div>
                    {tools.map(({ href, icon: Icon, label }) => (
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
