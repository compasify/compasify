import { Link, usePage } from '@inertiajs/react';
import { BookOpen, ChevronLeft, ChevronRight, GitFork, Settings, SlidersHorizontal, Trash2, Zap } from 'lucide-react';
import { useState } from 'react';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { PluginIcon } from '@/components/integrations/PluginUiSlotRenderer';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { Project } from '@/types/org';
import { resolveProjectTabs } from './projectViews';

export function ProjectSidebar({ project }: { project: Project }) {
    const { t } = useTranslation();
    const { url, props } = usePage<SharedPageProps>();
    const pluginSidebarTabs = props.pluginSidebarTabs ?? [];
    const [collapsed, setCollapsed] = useState(false);

    const boardUrl = `/projects/${project.id}/board`;
    const confluenceUrl = `/projects/${project.id}/confluence`;
    const settingsUrl = `/projects/${project.id}/settings`;
    const boardSettingsUrl = `/projects/${project.id}/board/settings`;
    const workflowsUrl = `/organizations/workflows?project_id=${project.id}`;
    const automationUrl = `/projects/${project.id}/automation`;
    const trashUrl = `/projects/${project.id}/trash`;

    const resolvedTabs = resolveProjectTabs(project, t);
    const docsTab = resolvedTabs.find((tab) => tab.key === 'docs');
    const deploymentsTab = resolvedTabs.find((tab) => tab.key === 'deployments');
    const planningItems = resolvedTabs.filter((tab) => tab.key !== 'docs' && tab.key !== 'deployments');

    const deliveryItems = [
        ...(docsTab
            ? [
                  {
                      label: docsTab.label,
                      icon: docsTab.icon,
                      href: docsTab.href,
                      testId: 'sidebar-link-docs',
                  },
              ]
            : []),
        {
            label: t('enterpriseIntegrations.sidebar.confluence'),
            icon: BookOpen,
            href: confluenceUrl,
            testId: 'sidebar-link-confluence',
        },
        ...(deploymentsTab
            ? [
                  {
                      label: deploymentsTab.label,
                      icon: deploymentsTab.icon,
                      href: deploymentsTab.href,
                      testId: 'sidebar-link-deployments',
                  },
              ]
            : []),
    ];

    const settingsItems = [
        {
            label: t('agile.board.boardSettings'),
            icon: SlidersHorizontal,
            href: boardSettingsUrl,
            matchPrefix: boardSettingsUrl,
        },
        {
            label: t('agile.board.workflowSettings'),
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
        {
            label: t('trash.sidebarLink'),
            icon: Trash2,
            href: trashUrl,
            matchPrefix: trashUrl,
            testId: 'sidebar-link-trash',
        },
        {
            label: t('projects.sidebar.settings'),
            icon: Settings,
            href: settingsUrl,
            matchPrefix: settingsUrl,
            testId: 'sidebar-link-settings',
        },
    ];

    return (
        <aside
            data-testid="project-sidebar"
            className={`relative flex shrink-0 flex-col border-r border-[var(--border-default)] bg-[var(--bg-surface)] transition-all duration-150 ${
                collapsed ? 'w-14 md:w-16' : 'w-14 md:w-60'
            }`}
        >
            <div className="flex items-center justify-center gap-2.5 border-b border-[var(--border-default)] px-2 py-3.5 md:justify-start md:px-3">
                <ProjectAvatar projectKey={project.key} name={project.name} color={project.avatar_color} size="md" />
                {!collapsed && (
                    <div className="hidden min-w-0 flex-1 md:block">
                        <p className="truncate text-sm font-semibold text-[var(--text-primary)]">{project.name}</p>
                        <p className="text-[11px] font-mono uppercase text-[var(--text-muted)]">
                            {project.key} · {project.template}
                        </p>
                    </div>
                )}
            </div>

            <div className="flex-1 overflow-y-auto p-1.5 space-y-4 md:p-2.5">
                {planningItems.length > 0 && (
                    <div>
                        {!collapsed && (
                            <p className="hidden px-2 pb-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)] md:block">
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
                                        key={item.key}
                                        href={item.href}
                                        title={item.label}
                                        aria-label={item.label}
                                        data-testid={`sidebar-link-${item.key}`}
                                        className={`flex items-center justify-center gap-2.5 rounded-md px-2 py-2 text-sm font-medium transition-colors md:justify-start md:px-2.5 ${
                                            active
                                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                        }`}
                                    >
                                        <Icon className="h-4 w-4 shrink-0" />
                                        {!collapsed && (
                                            <span className="hidden flex-1 truncate md:inline">{item.label}</span>
                                        )}
                                    </Link>
                                );
                            })}
                        </div>
                    </div>
                )}

                {deliveryItems.length > 0 && (
                    <div className="border-t border-[var(--border-default)] pt-3 space-y-0.5">
                        {deliveryItems.map((item) => {
                            const Icon = item.icon;
                            const active = url.startsWith(item.href);
                            return (
                                <Link
                                    key={item.href}
                                    href={item.href}
                                    title={item.label}
                                    aria-label={item.label}
                                    data-testid={item.testId}
                                    className={`flex items-center justify-center gap-2.5 rounded-md px-2 py-2 text-sm font-medium transition-colors md:justify-start md:px-2.5 ${
                                        active
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <Icon className="h-4 w-4 shrink-0" />
                                    {!collapsed && <span className="hidden truncate md:inline">{item.label}</span>}
                                </Link>
                            );
                        })}
                    </div>
                )}

                <div className="border-t border-[var(--border-default)] pt-3 space-y-0.5">
                    {settingsItems.map((item) => {
                        const Icon = item.icon;
                        const active = url.startsWith(item.matchPrefix);
                        return (
                            <Link
                                key={item.href}
                                href={item.href}
                                title={item.label}
                                aria-label={item.label}
                                data-testid={'testId' in item ? item.testId : undefined}
                                className={`flex items-center justify-center gap-2.5 rounded-md px-2 py-2 text-sm font-medium transition-colors md:justify-start md:px-2.5 ${
                                    active
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                }`}
                            >
                                <Icon className="h-4 w-4 shrink-0" />
                                {!collapsed && <span className="hidden truncate md:inline">{item.label}</span>}
                            </Link>
                        );
                    })}
                </div>

                {pluginSidebarTabs.length > 0 && (
                    <div
                        className="border-t border-[var(--border-default)] pt-3 space-y-0.5"
                        data-testid="project-sidebar-plugin-tabs"
                    >
                        {!collapsed && (
                            <p className="hidden px-2 pb-1 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)] md:block">
                                {t('integrations.slots.projectAppsSection')}
                            </p>
                        )}
                        {pluginSidebarTabs.map((tab) => {
                            const href = `/projects/${project.id}/apps/${tab.plugin_id}`;
                            const active = url.startsWith(href);
                            return (
                                <Link
                                    key={`${tab.plugin_id}:${tab.slot_id}`}
                                    href={href}
                                    title={tab.title}
                                    aria-label={tab.title}
                                    data-testid={`sidebar-plugin-tab-${tab.plugin_id}`}
                                    className={`flex items-center justify-center gap-2.5 rounded-md px-2 py-2 text-sm font-medium transition-colors md:justify-start md:px-2.5 ${
                                        active
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <PluginIcon icon={tab.icon} className="h-4 w-4 shrink-0" />
                                    {!collapsed && <span className="hidden truncate md:inline">{tab.title}</span>}
                                </Link>
                            );
                        })}
                    </div>
                )}
            </div>

            <button
                type="button"
                onClick={() => setCollapsed((c) => !c)}
                aria-label={t('projects.sidebar.collapse')}
                data-testid="sidebar-collapse-btn"
                className="hidden items-center justify-center gap-1.5 border-t border-[var(--border-default)] py-2.5 text-xs text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer md:flex"
            >
                {collapsed ? <ChevronRight className="h-4 w-4" /> : <ChevronLeft className="h-4 w-4" />}
                {!collapsed && <span>{t('projects.sidebar.collapse')}</span>}
            </button>
        </aside>
    );
}
