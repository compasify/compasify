import { Link, usePage } from '@inertiajs/react';
import { BarChart3, Columns3, FileText, List, ListTodo, Package, Rocket, Tag } from 'lucide-react';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { useTranslation } from '@/i18n';
import type { Project } from '@/types/org';

export function ProjectTabs({ project }: { project: Project }) {
    const { t } = useTranslation();
    const { url } = usePage();
    const base = `/projects/${project.id}`;
    const path = url.split('?')[0];

    const enabledViews =
        project.enabled_views && project.enabled_views.length > 0
            ? project.enabled_views
            : project.template === 'scrum'
              ? ['backlog', 'board', 'issues', 'releases', 'components', 'reports']
              : ['board', 'issues', 'releases', 'components', 'reports'];

    const tabs = [
        { key: 'backlog', label: t('projects.sidebar.backlog'), icon: ListTodo, href: `${base}/backlog` },
        { key: 'board', label: t('projects.sidebar.board'), icon: Columns3, href: `${base}/board` },
        { key: 'issues', label: t('projects.tabs.list'), icon: List, href: `${base}/issues` },
        { key: 'releases', label: t('projects.sidebar.releases'), icon: Tag, href: `${base}/releases` },
        { key: 'components', label: t('projects.sidebar.components'), icon: Package, href: `${base}/components` },
        { key: 'reports', label: t('projects.sidebar.reports'), icon: BarChart3, href: `${base}/reports` },
    ].filter((tab) => enabledViews.includes(tab.key));

    const extraTabs = [
        { key: 'docs', label: t('docs.projectDocs'), icon: FileText, href: `${base}/docs` },
        { key: 'deployments', label: t('m7.sidebar.deployments'), icon: Rocket, href: `${base}/deployments` },
    ];

    const isActive = (href: string) =>
        href === `${base}/board` ? path === href : path === href || path.startsWith(`${href}/`);

    return (
        <header className="mb-4" data-testid="project-tabs">
            <nav className="text-xs text-[var(--text-muted)]" aria-label="breadcrumb">
                <Link href="/projects" className="hover:text-[var(--text-primary)] hover:underline">
                    {t('projects.tabs.breadcrumb')}
                </Link>
            </nav>
            <div className="mt-1.5 flex items-center gap-2">
                <ProjectAvatar projectKey={project.key} name={project.name} color={project.avatar_color} size="sm" />
                <h1 className="truncate text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                    {project.name}
                </h1>
            </div>
            <div
                role="tablist"
                aria-label={t('projects.tabs.nav')}
                className="mt-3 flex items-center gap-1 overflow-x-auto overflow-y-hidden border-b border-[var(--border-default)]"
            >
                {[...tabs, ...extraTabs].map((tab) => {
                    const Icon = tab.icon;
                    const active = isActive(tab.href);
                    return (
                        <Link
                            key={tab.key}
                            href={tab.href}
                            role="tab"
                            aria-selected={active}
                            data-testid={`project-tab-${tab.key}`}
                            className={`relative -mb-px flex shrink-0 items-center gap-1.5 border-b-2 px-2 pt-1 pb-2 text-sm font-medium whitespace-nowrap transition-colors ${
                                active
                                    ? 'border-[var(--accent-primary)] text-[var(--accent-fg)]'
                                    : 'border-transparent text-[var(--text-secondary)] hover:border-[var(--border-strong,var(--border-default))] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            <Icon className="h-3.5 w-3.5" />
                            {tab.label}
                        </Link>
                    );
                })}
            </div>
        </header>
    );
}
