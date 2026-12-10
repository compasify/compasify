import { Link, usePage } from '@inertiajs/react';
import {
    BarChart3,
    ChevronLeft,
    ChevronRight,
    Columns3,
    GitFork,
    Layers,
    ListTodo,
    Package,
    Settings,
    SlidersHorizontal,
    Tag,
    Zap,
} from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from '@/i18n';
import type { Project } from '@/types/org';

export function ProjectSidebar({ project }: { project: Project }) {
    const { t } = useTranslation();
    const { url } = usePage();
    const [collapsed, setCollapsed] = useState(false);

    const backlogUrl = `/projects/${project.id}/backlog`;
    const boardUrl = `/projects/${project.id}/board`;
    const issuesUrl = `/projects/${project.id}/issues`;
    const releasesUrl = `/projects/${project.id}/releases`;
    const componentsUrl = `/projects/${project.id}/components`;
    const reportsUrl = `/projects/${project.id}/reports`;
    const settingsUrl = `/projects/${project.id}/settings`;
    const boardSettingsUrl = `/projects/${project.id}/board/settings`;
    const workflowsUrl = `/organizations/workflows?project_id=${project.id}`;
    const automationUrl = `/projects/${project.id}/automation`;

    const planningItems = [
        ...(project.template === 'scrum'
            ? [{ label: t('projects.sidebar.backlog'), icon: ListTodo, href: backlogUrl }]
            : []),
        { label: t('projects.sidebar.board'), icon: Columns3, href: boardUrl },
        { label: t('projects.sidebar.issues'), icon: Layers, href: issuesUrl },
        { label: t('projects.sidebar.releases'), icon: Tag, href: releasesUrl },
        { label: t('projects.sidebar.components'), icon: Package, href: componentsUrl },
        { label: t('projects.sidebar.reports'), icon: BarChart3, href: reportsUrl },
    ];

    const settingsItems = [
        {
            label: t('m2.board.boardSettings'),
            icon: SlidersHorizontal,
            href: boardSettingsUrl,
            matchPrefix: boardSettingsUrl,
        },
        {
            label: t('m2.board.workflowSettings'),
            icon: GitFork,
            href: workflowsUrl,
            matchPrefix: '/organizations/workflow',
        },
        {
            label: t('nav.automation'),
            icon: Zap,
            href: automationUrl,
            matchPrefix: automationUrl,
        },
        { label: t('projects.sidebar.settings'), icon: Settings, href: settingsUrl, matchPrefix: settingsUrl },
    ];

    return (
        <aside
            data-testid="project-sidebar"
            className={`relative flex shrink-0 flex-col border-r border-[var(--border-default)] bg-[var(--bg-surface)] transition-all duration-150 ${
                collapsed ? 'w-16' : 'w-60'
            }`}
        >
            <div className="flex items-center gap-2.5 border-b border-[var(--border-default)] px-3 py-3.5">
                <span
                    className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md text-xs font-bold text-white"
                    style={{ backgroundColor: project.avatar_color }}
                >
                    {project.key.slice(0, 2)}
                </span>
                {!collapsed && (
                    <div className="min-w-0 flex-1">
                        <p className="truncate text-sm font-semibold text-[var(--text-primary)]">{project.name}</p>
                        <p className="text-[11px] font-mono uppercase text-[var(--text-muted)]">
                            {project.key} · {project.template}
                        </p>
                    </div>
                )}
            </div>

            <div className="flex-1 overflow-y-auto p-2.5 space-y-4">
                <div>
                    {!collapsed && (
                        <p className="px-2 pb-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                            {t('projects.sidebar.planning')}
                        </p>
                    )}
                    <div className="space-y-0.5">
                        {planningItems.map((item) => {
                            const Icon = item.icon;
                            const active =
                                item.href === boardUrl
                                    ? url === boardUrl || url.startsWith(`${boardUrl}?`)
                                    : url.startsWith(item.href);
                            return (
                                <Link
                                    key={item.href}
                                    href={item.href}
                                    className={`flex items-center gap-2.5 rounded-md px-2.5 py-2 text-sm font-medium transition-colors ${
                                        active
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <Icon className="h-4 w-4 shrink-0" />
                                    {!collapsed && <span className="flex-1 truncate">{item.label}</span>}
                                </Link>
                            );
                        })}
                    </div>
                </div>

                <div className="border-t border-[var(--border-default)] pt-3 space-y-0.5">
                    {settingsItems.map((item) => {
                        const Icon = item.icon;
                        const active = url.startsWith(item.matchPrefix);
                        return (
                            <Link
                                key={item.href}
                                href={item.href}
                                className={`flex items-center gap-2.5 rounded-md px-2.5 py-2 text-sm font-medium transition-colors ${
                                    active
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                }`}
                            >
                                <Icon className="h-4 w-4 shrink-0" />
                                {!collapsed && <span className="truncate">{item.label}</span>}
                            </Link>
                        );
                    })}
                </div>
            </div>

            <button
                type="button"
                onClick={() => setCollapsed((c) => !c)}
                aria-label={t('projects.sidebar.collapse')}
                data-testid="sidebar-collapse-btn"
                className="flex items-center justify-center gap-1.5 border-t border-[var(--border-default)] py-2.5 text-xs text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
                {collapsed ? <ChevronRight className="h-4 w-4" /> : <ChevronLeft className="h-4 w-4" />}
                {!collapsed && <span>{t('projects.sidebar.collapse')}</span>}
            </button>
        </aside>
    );
}
