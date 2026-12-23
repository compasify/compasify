import { router, usePage } from '@inertiajs/react';
import {
    Activity,
    ArrowLeft,
    Bell,
    Blocks,
    BookOpen,
    Bot,
    ChevronRight,
    Columns3,
    FileCode2,
    FileText,
    FolderKanban,
    GitBranch,
    GitMerge,
    Globe,
    KeyRound,
    Layers,
    LayoutDashboard,
    Lock,
    Mail,
    MessageSquare,
    RefreshCw,
    Server,
    Settings,
    Shield,
    ShieldCheck,
    SlidersHorizontal,
    Sparkles,
    Users,
    UsersRound,
    Webhook,
    Zap,
} from 'lucide-react';
import type { ComponentType, MouseEvent, ReactNode } from 'react';
import { AdminSidebarMenu, type AdminSubMenuItem } from '@/components/shell/AdminSidebarMenu';
import { useTranslation } from '@/i18n';
import { isModuleEnabled } from '@/lib/modules';
import { AppShell } from '@/layouts/AppShell';
import { cn } from '@/lib/utils';
import type { SharedPageProps } from '@/types/auth';

interface OrgNavItem {
    href: string;
    label: string;
    icon: ComponentType<{ className?: string }>;
    matchPrefix?: boolean;
}

interface OrgNavGroup {
    id: string;
    label: string;
    items: OrgNavItem[];
}

export type OrgOverviewTab = 'dashboard' | 'projects';

export function OrgAdminLayout({
    children,
    maxWidth = 'max-w-6xl',
    activeIntegrationTab,
    onSelectIntegrationTab,
    activeOverviewTab,
    onSelectOverviewTab,
}: {
    children: ReactNode;
    maxWidth?: string;
    activeIntegrationTab?: string;
    onSelectIntegrationTab?: (tab: string) => void;
    activeOverviewTab?: OrgOverviewTab;
    onSelectOverviewTab?: (tab: OrgOverviewTab) => void;
}) {
    const { t } = useTranslation();
    const { url, props } = usePage<SharedPageProps>();
    const [withoutHash] = url.split('#');
    const [path, queryString = ''] = withoutHash.split('?');
    const queryTab = new URLSearchParams(queryString).get('tab');
    const activeOrg = props.auth?.activeOrganization ?? null;
    const user = props.auth?.user ?? null;

    const showAdmin = user?.is_super_admin === true || activeOrg?.role === 'owner' || activeOrg?.role === 'admin';

    const currentIntegrationTab =
        activeIntegrationTab ?? (path === '/admin/integrations' ? queryTab || 'marketplace' : undefined);
    const currentOverviewTab = activeOverviewTab ?? (path === '/admin/overview' ? queryTab || 'dashboard' : undefined);

    const overviewItems: AdminSubMenuItem[] = [
        ...(showAdmin
            ? [
                  {
                      id: 'org-overview-dashboard',
                      label: t('orgAdmin.overview.dashboard'),
                      href: '/admin/overview?tab=dashboard',
                      icon: LayoutDashboard,
                      active: path === '/admin/overview' && currentOverviewTab === 'dashboard',
                      onSelect: onSelectOverviewTab ? () => onSelectOverviewTab('dashboard') : undefined,
                  },
                  {
                      id: 'org-overview-projects',
                      label: t('orgAdmin.overview.projects'),
                      href: '/admin/overview?tab=projects',
                      icon: FolderKanban,
                      active: path === '/admin/overview' && currentOverviewTab === 'projects',
                      onSelect: onSelectOverviewTab ? () => onSelectOverviewTab('projects') : undefined,
                  },
              ]
            : []),
        {
            id: 'org-overview-members',
            label: t('nav.orgMembers'),
            href: '/organizations/members',
            icon: Users,
            active: path === '/organizations/members',
        },
        {
            id: 'org-overview-groups',
            label: t('nav.orgGroups'),
            href: '/organizations/groups',
            icon: UsersRound,
            active: path === '/organizations/groups',
        },
    ];

    const integrationItems: AdminSubMenuItem[] = [
        {
            id: 'int-marketplace',
            label: t('integrations.hub.tabMarketplace'),
            href: '/admin/integrations?tab=marketplace',
            icon: Blocks,
            active: path === '/admin/integrations' && currentIntegrationTab === 'marketplace',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('marketplace') : undefined,
        },
        {
            id: 'int-sync',
            label: 'Sync',
            href: '/admin/integrations?tab=sync',
            icon: RefreshCw,
            active: path === '/admin/integrations' && currentIntegrationTab === 'sync',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('sync') : undefined,
        },
        {
            id: 'int-directory',
            label: t('integrations.hub.tabDirectory'),
            href: '/admin/integrations?tab=directory',
            icon: Server,
            active: path === '/admin/integrations' && currentIntegrationTab === 'directory',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('directory') : undefined,
        },
        {
            id: 'int-oidc',
            label: t('integrations.hub.tabOidc'),
            href: '/admin/integrations?tab=oidc',
            icon: Globe,
            active: path === '/admin/integrations' && currentIntegrationTab === 'oidc',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('oidc') : undefined,
        },
        {
            id: 'int-oauth',
            label: t('integrations.hub.tabOAuth'),
            href: '/admin/integrations?tab=oauth',
            icon: KeyRound,
            active: path === '/admin/integrations' && currentIntegrationTab === 'oauth',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('oauth') : undefined,
        },
        {
            id: 'int-confluence',
            label: t('enterpriseIntegrations.hub.tabConfluence'),
            href: '/admin/integrations?tab=confluence',
            icon: BookOpen,
            active: path === '/admin/integrations' && currentIntegrationTab === 'confluence',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('confluence') : undefined,
        },
        {
            id: 'int-gitlab',
            label: t('enterpriseIntegrations.hub.tabGitlab'),
            href: '/admin/integrations?tab=gitlab',
            icon: GitMerge,
            active: path === '/admin/integrations' && currentIntegrationTab === 'gitlab',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('gitlab') : undefined,
        },
        {
            id: 'int-chatops',
            label: t('enterpriseIntegrations.hub.tabChatops'),
            href: '/admin/integrations?tab=chatops',
            icon: MessageSquare,
            active: path === '/admin/integrations' && currentIntegrationTab === 'chatops',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('chatops') : undefined,
        },
        {
            id: 'int-mail',
            label: t('enterpriseIntegrations.hub.tabMail'),
            href: '/admin/integrations?tab=mail',
            icon: Mail,
            active: path === '/admin/integrations' && currentIntegrationTab === 'mail',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('mail') : undefined,
        },
        {
            id: 'int-ci-alerts',
            label: t('enterpriseIntegrations.hub.tabCiAlerts'),
            href: '/admin/integrations?tab=ci_alerts',
            icon: Activity,
            active: path === '/admin/integrations' && currentIntegrationTab === 'ci_alerts',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('ci_alerts') : undefined,
        },
        {
            id: 'int-git',
            label: t('integrations.hub.tabGit'),
            href: '/admin/integrations?tab=git',
            icon: GitBranch,
            active: path === '/admin/integrations' && currentIntegrationTab === 'git',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('git') : undefined,
        },
        {
            id: 'int-logs',
            label: t('integrations.hub.tabLogs'),
            href: '/admin/integrations?tab=logs',
            icon: FileText,
            active: path === '/admin/integrations' && currentIntegrationTab === 'logs',
            onSelect: onSelectIntegrationTab ? () => onSelectIntegrationTab('logs') : undefined,
        },
    ];

    const groups: OrgNavGroup[] = [
        {
            id: 'organization',
            label: t('orgAdmin.groups.organization'),
            items: [
                { href: '/organizations/settings', label: t('nav.orgSettings'), icon: Settings },
                ...(showAdmin
                    ? [{ href: '/organizations/settings?tab=ai', label: t('nav.aiSettings'), icon: Sparkles }]
                    : []),
                { href: '/organizations/permission-schemes', label: t('nav.permissionSchemes'), icon: Shield },
                { href: '/organizations/notification-schemes', label: t('nav.notificationSchemes'), icon: Bell },
            ],
        },
        ...(showAdmin
            ? [
                  {
                      id: 'fields-security',
                      label: t('orgAdmin.groups.fieldsSecurity'),
                      items: [
                          { href: '/admin/custom-fields', label: t('nav.customFields'), icon: SlidersHorizontal },
                          { href: '/admin/field-screens', label: t('nav.fieldScreens'), icon: Columns3 },
                          { href: '/admin/security-schemes', label: t('nav.securitySchemes'), icon: Lock },
                      ],
                  },
                  {
                      id: 'apps-automation',
                      label: t('orgAdmin.groups.appsAutomation'),
                      items: [
                          {
                              href: '/admin/automation',
                              label: t('nav.automation'),
                              icon: Zap,
                              matchPrefix: true,
                          },
                          { href: '/admin/webhooks', label: t('nav.webhooks'), icon: Webhook },
                          {
                              href: '/admin/agent-fleet',
                              label: t('workspaceNav.adminAgentFleet'),
                              icon: Bot,
                          },
                      ],
                  },
                  {
                      id: 'operations',
                      label: t('orgAdmin.groups.operations'),
                      items: [
                          { href: '/admin/audit-log', label: t('nav.auditLog'), icon: FileCode2 },
                          ...(isModuleEnabled(props.enabledModules, '/admin/governance-bundles')
                              ? [
                                    {
                                        href: '/admin/governance-bundles',
                                        label: t('workspaceNav.adminGovernanceBundles'),
                                        icon: Layers,
                                    },
                                ]
                              : []),
                          {
                              href: '/admin/compliance',
                              label: t('workspaceNav.adminCompliance'),
                              icon: ShieldCheck,
                          },
                      ],
                  },
              ]
            : []),
    ];

    const mobileItems = [
        ...overviewItems.map((i) => ({
            href: i.href,
            label: i.label,
            icon: i.icon ?? LayoutDashboard,
            active: i.active,
            onSelect: i.onSelect,
        })),
        ...groups.flatMap((g) =>
            g.items.map((i) => ({
                href: i.href,
                label: i.label,
                icon: i.icon,
                active: isActive(i),
                onSelect: undefined,
            })),
        ),
        ...(showAdmin
            ? [
                  {
                      href: '/admin/integrations',
                      label: t('nav.integrations'),
                      icon: Blocks,
                      active: path === '/admin/integrations',
                      onSelect: undefined,
                  },
              ]
            : []),
    ];

    function isActive(item: OrgNavItem) {
        if (item.matchPrefix) {
            return path === item.href || path.startsWith(`${item.href}/`);
        }
        // Items that name a tab are only current on that tab, and the plain page only without one.
        return (queryTab && path === '/organizations/settings' ? `${path}?tab=${queryTab}` : path) === item.href;
    }

    function navigate(event: MouseEvent<HTMLAnchorElement>, href: string, onSelect?: () => void) {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) {
            return;
        }
        if (onSelect) {
            event.preventDefault();
            onSelect();
            return;
        }
        if (typeof router.visit === 'function') {
            event.preventDefault();
            router.visit(href);
        }
    }

    return (
        <AppShell fullBleed hideSidebar>
            <div className="flex min-w-0 flex-1 flex-col md:flex-row">
                {/* Mobile / tablet horizontal bar */}
                <div
                    className="sticky top-14 z-20 flex items-center gap-1.5 overflow-x-auto border-b border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 md:hidden"
                    role="navigation"
                    aria-label={t('orgAdmin.mobileMenuLabel')}
                >
                    <a
                        href="/your-work"
                        onClick={(e) => navigate(e, '/your-work')}
                        aria-label={t('systemSettings.backToWorkspace')}
                        className="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-2 py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    >
                        <ArrowLeft className="size-3.5" />
                    </a>
                    {mobileItems.map((item) => {
                        const Icon = item.icon;
                        return (
                            <a
                                key={item.href}
                                href={item.href}
                                onClick={(e) => navigate(e, item.href, item.onSelect)}
                                aria-current={item.active ? 'page' : undefined}
                                className={cn(
                                    'inline-flex shrink-0 items-center gap-1.5 rounded-md px-2.5 py-1.5 text-xs font-medium transition-colors',
                                    item.active
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]',
                                )}
                            >
                                <Icon className="size-3.5 shrink-0" />
                                <span>{item.label}</span>
                            </a>
                        );
                    })}
                </div>

                {/* Dedicated Organization Admin Sidebar */}
                <aside
                    id="org-admin-sidebar"
                    data-testid="org-admin-sidebar"
                    className="sticky top-14 hidden h-[calc(100dvh-3.5rem)] w-64 shrink-0 flex-col border-r border-[var(--border-default)] bg-[var(--bg-surface)] md:flex"
                >
                    <div className="flex items-center gap-2 border-b border-[var(--border-subtle)] px-3 py-3">
                        <a
                            href="/your-work"
                            onClick={(e) => navigate(e, '/your-work')}
                            data-testid="org-admin-back-link"
                            aria-label={t('systemSettings.backToWorkspace')}
                            title={t('systemSettings.backToWorkspace')}
                            className="inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                        >
                            <ArrowLeft className="size-4" />
                        </a>
                        <span className="truncate text-sm font-semibold tracking-tight text-[var(--text-primary)]">
                            Admin
                        </span>
                    </div>

                    <nav
                        aria-label={t('orgAdmin.sidebarSubtitle')}
                        className="flex-1 space-y-5 overflow-y-auto px-3 py-4"
                    >
                        {groups.map((group) => (
                            <div key={group.id} className="space-y-1">
                                <p className="px-2.5 pb-1 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    {group.label}
                                </p>
                                {group.id === 'organization' && (
                                    <AdminSidebarMenu
                                        id="org-overview"
                                        label={t('orgAdmin.overviewMenu')}
                                        icon={LayoutDashboard}
                                        items={overviewItems}
                                        onNavigate={navigate}
                                    />
                                )}
                                {group.id === 'apps-automation' && showAdmin && (
                                    <AdminSidebarMenu
                                        id="org-integrations"
                                        label={t('nav.integrations')}
                                        icon={Blocks}
                                        items={integrationItems}
                                        onNavigate={navigate}
                                    />
                                )}
                                {group.items.map((item) => {
                                    const Icon = item.icon;
                                    const active = isActive(item);
                                    return (
                                        <a
                                            key={item.href}
                                            href={item.href}
                                            onClick={(e) => navigate(e, item.href)}
                                            aria-current={active ? 'page' : undefined}
                                            className={cn(
                                                'group flex w-full items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] transition-colors',
                                                active
                                                    ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                                                    : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]',
                                            )}
                                        >
                                            <Icon
                                                className={cn(
                                                    'size-4 shrink-0',
                                                    active
                                                        ? 'text-[var(--accent-fg)]'
                                                        : 'text-[var(--text-muted)] group-hover:text-[var(--text-primary)]',
                                                )}
                                            />
                                            <span className="flex-1 truncate">{item.label}</span>
                                        </a>
                                    );
                                })}
                            </div>
                        ))}
                    </nav>

                    {user?.is_super_admin && (
                        <div className="border-t border-[var(--border-subtle)] p-3">
                            <a
                                href="/admin/system-settings"
                                onClick={(e) => navigate(e, '/admin/system-settings')}
                                className="group flex items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                            >
                                <Shield className="size-4 shrink-0 text-[var(--text-muted)] group-hover:text-[var(--accent-fg)]" />
                                <span className="flex-1 truncate">{t('nav.systemSettings')}</span>
                                <ChevronRight className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                            </a>
                        </div>
                    )}
                </aside>

                {/* Main content */}
                <main className="min-w-0 flex-1 bg-[var(--bg-canvas)]">
                    <div className={cn('mx-auto w-full px-5 py-6 sm:px-8 sm:py-8', maxWidth)}>{children}</div>
                </main>
            </div>
        </AppShell>
    );
}
