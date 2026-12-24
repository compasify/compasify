import { router, usePage } from '@inertiajs/react';
import {
    AlertTriangle,
    ArrowLeft,
    Bell,
    Blocks,
    Bot,
    Building2,
    ChevronDown,
    ChevronRight,
    FileCheck2,
    FileText,
    Filter,
    GitFork,
    LayoutGrid,
    ListChecks,
    MailWarning,
    Palette,
    Plus,
    Puzzle,
    Settings,
    Shield,
    SlidersHorizontal,
    Tag,
    ToggleRight,
    Users,
    Zap,
} from 'lucide-react';
import { type ComponentType, type MouseEvent, type ReactNode, useState } from 'react';
import { IssueTypeIcon, ProjectAvatar } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { SettingsPageHeader } from '@/components/settings/SettingsPrimitives';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { isModuleEnabled } from '@/lib/modules';
import { cn } from '@/lib/utils';
import type { SharedPageProps } from '@/types/auth';
import type { IssueTypeDto } from '@/types/issue';
import type { Project } from '@/types/org';

export type ProjectSettingsSection =
    | 'general'
    | 'access'
    | 'features'
    | 'notifications'
    | 'email-audit'
    | 'issues'
    | 'fields'
    | 'custom-filters'
    | 'automation'
    | 'schemes'
    | 'approvals'
    | 'integrations'
    | 'apps'
    | 'appearance'
    | 'templates'
    | 'agents'
    | 'danger';

export const VALID_PROJECT_SETTINGS_SECTIONS = new Set<ProjectSettingsSection>([
    'general',
    'access',
    'features',
    'notifications',
    'email-audit',
    'issues',
    'fields',
    'custom-filters',
    'automation',
    'schemes',
    'approvals',
    'integrations',
    'apps',
    'appearance',
    'templates',
    'agents',
    'danger',
]);

interface NavItem {
    id: ProjectSettingsSection | 'board-settings' | 'workflows';
    label: string;
    href: string;
    icon: ComponentType<{ className?: string }>;
    badge?: string;
    external?: boolean;
}

interface NavGroup {
    id: string;
    label: string;
    items: NavItem[];
}

export function ProjectSettingsLayout({
    project,
    activeSection,
    onSelectSection,
    issueTypes = [],
    selectedWorkTypeId,
    onSelectWorkType,
    onOpenAddWorkType,
    pendingAccessRequestsCount = 0,
    emailAuditIssuesCount = 0,
    policiesCount = 0,
    canAdminister = false,
    title,
    subtitle,
    headerActions,
    children,
}: {
    project: Project;
    activeSection: ProjectSettingsSection | 'board-settings';
    onSelectSection: (section: ProjectSettingsSection) => void;
    issueTypes?: IssueTypeDto[];
    selectedWorkTypeId?: number | null;
    onSelectWorkType?: (id: number) => void;
    onOpenAddWorkType?: () => void;
    pendingAccessRequestsCount?: number;
    emailAuditIssuesCount?: number;
    policiesCount?: number;
    canAdminister?: boolean;
    title: ReactNode;
    subtitle?: string;
    headerActions?: ReactNode;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    const page = usePage<SharedPageProps>();
    const activeOrg = page?.props?.auth?.activeOrganization ?? null;

    const [notificationsOpen, setNotificationsOpen] = useState(
        activeSection === 'notifications' || activeSection === 'email-audit',
    );
    const [workTypesOpen, setWorkTypesOpen] = useState(activeSection === 'issues');

    const base = `/projects/${project.id}`;
    const backHref = `${base}/board`;

    const scopedIds = project.issue_type_ids?.length ? project.issue_type_ids : null;
    const activeWorkTypes = issueTypes.filter((it) => !scopedIds || scopedIds.includes(it.id));

    const groups: NavGroup[] = [
        {
            id: 'general',
            label: t('projects.settingsGroups.general'),
            items: [
                {
                    id: 'general',
                    label: t('projects.settingsNav.general'),
                    href: `${base}/settings?section=general`,
                    icon: Settings,
                },
                {
                    id: 'access',
                    label: t('projects.settingsNav.access'),
                    href: `${base}/settings?section=access`,
                    icon: Users,
                    badge: pendingAccessRequestsCount > 0 ? String(pendingAccessRequestsCount) : undefined,
                },
                {
                    id: 'features',
                    label: t('projects.settingsNav.features'),
                    href: `${base}/settings?section=features`,
                    icon: ToggleRight,
                },
            ],
        },
        {
            id: 'work',
            label: t('projects.settingsGroups.work'),
            items: [
                {
                    id: 'fields',
                    label: t('projects.settingsNav.fields'),
                    href: `${base}/settings?section=fields`,
                    icon: ListChecks,
                },
                {
                    id: 'custom-filters',
                    label: t('projects.settingsNav.customFilters'),
                    href: `${base}/settings?section=custom-filters`,
                    icon: Filter,
                },
                {
                    id: 'automation',
                    label: t('projects.settingsNav.automation'),
                    href: `${base}/settings?section=automation`,
                    icon: Zap,
                },
                {
                    id: 'workflows',
                    label: t('agile.board.workflowSettings'),
                    href: `/organizations/workflows?project_id=${project.id}`,
                    icon: GitFork,
                    external: true,
                },
                {
                    id: 'board-settings',
                    label: t('agile.board.boardSettings'),
                    href: `${base}/board/settings`,
                    icon: SlidersHorizontal,
                    external: true,
                },
            ],
        },
        {
            id: 'governance',
            label: t('projects.settingsGroups.governance'),
            items: [
                {
                    id: 'schemes',
                    label: t('projects.settingsNav.schemes'),
                    href: `${base}/settings?section=schemes`,
                    icon: Shield,
                    badge: policiesCount > 0 ? String(policiesCount) : undefined,
                },
                // Only phase gates follow this flow, and they live on the governance page.
                ...(isModuleEnabled(page.props.enabledModules, 'governance')
                    ? [
                          {
                              id: 'approvals' as const,
                              label: t('projects.settingsNav.approvals'),
                              href: `${base}/settings?section=approvals`,
                              icon: FileCheck2,
                          },
                      ]
                    : []),
                {
                    id: 'integrations',
                    label: t('projects.settingsNav.integrations'),
                    href: `${base}/settings?section=integrations`,
                    icon: Blocks,
                },
                {
                    id: 'apps',
                    label: t('projects.settingsNav.apps'),
                    href: `${base}/settings?section=apps`,
                    icon: Puzzle,
                },
            ],
        },
        {
            id: 'project',
            label: t('projects.settingsGroups.project'),
            items: [
                {
                    id: 'appearance',
                    label: t('projects.settingsNav.appearance'),
                    href: `${base}/settings?section=appearance`,
                    icon: Palette,
                },
                {
                    id: 'templates',
                    label: t('projects.settingsNav.templates'),
                    href: `${base}/settings?section=templates`,
                    icon: FileText,
                },
                {
                    id: 'agents',
                    label: t('projects.settingsNav.agents'),
                    href: `${base}/settings?section=agents`,
                    icon: Bot,
                },
                {
                    id: 'danger',
                    label: t('projects.settingsNav.danger'),
                    href: `${base}/settings?section=danger`,
                    icon: AlertTriangle,
                },
            ],
        },
    ];

    const mobileItems: NavItem[] = [
        groups[0].items[0],
        groups[0].items[1],
        groups[0].items[2],
        {
            id: 'notifications',
            label: t('projects.settingsNav.notifications'),
            href: `${base}/settings?section=notifications`,
            icon: Bell,
        },
        {
            id: 'email-audit',
            label: t('projects.settingsNav.emailAudit'),
            href: `${base}/settings?section=email-audit`,
            icon: MailWarning,
        },
        {
            id: 'issues',
            label: t('projects.settingsNav.issues'),
            href: `${base}/settings?section=issues`,
            icon: Tag,
        },
        ...groups[1].items,
        ...groups[2].items,
        ...groups[3].items,
    ];

    function handleNavigate(event: MouseEvent<HTMLAnchorElement>, item: NavItem) {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) {
            return;
        }
        if (item.id !== 'board-settings' && item.id !== 'workflows') {
            event.preventDefault();
            onSelectSection(item.id);
            return;
        }
        if (typeof router.visit === 'function') {
            event.preventDefault();
            router.visit(item.href);
        }
    }

    function navigateHref(event: MouseEvent<HTMLAnchorElement>, href: string) {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) {
            return;
        }
        if (typeof router.visit === 'function') {
            event.preventDefault();
            router.visit(href);
        }
    }

    const hasWorkTypeMenu = activeWorkTypes.length > 0 || (canAdminister && Boolean(onOpenAddWorkType));

    const navItemClass = (active: boolean) =>
        cn(
            'group flex w-full cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-1.5 text-[13px] transition-colors',
            active
                ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]',
        );

    return (
        <AppShell fullBleed hideSidebar>
            <div className="flex min-w-0 flex-1 flex-col md:flex-row">
                {/* Mobile / tablet horizontal switcher */}
                <div
                    className="sticky top-14 z-20 flex items-center gap-1.5 overflow-x-auto border-b border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 md:hidden"
                    role="navigation"
                    aria-label={t('projects.sidebar.settings')}
                >
                    <a
                        href={backHref}
                        onClick={(e) => navigateHref(e, backHref)}
                        aria-label={t('projects.settingsLayout.backToProject')}
                        className="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-2 py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    >
                        <ArrowLeft className="size-3.5" />
                    </a>
                    {mobileItems.map((item) => {
                        const Icon = item.icon;
                        const active = item.id === activeSection;
                        return (
                            <a
                                key={item.id}
                                href={item.href}
                                onClick={(e) => handleNavigate(e, item)}
                                aria-current={active ? 'page' : undefined}
                                className={cn(
                                    'inline-flex shrink-0 items-center gap-1.5 rounded-md px-2.5 py-1.5 text-xs font-medium transition-colors',
                                    active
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

                {/* Dedicated Jira-style Space/Project Settings Sidebar */}
                <aside
                    id="project-settings-sidebar"
                    data-testid="project-settings-sidebar"
                    className="sticky top-14 hidden h-[calc(100dvh-3.5rem)] w-64 shrink-0 flex-col border-r border-[var(--border-default)] bg-[var(--bg-surface)] md:flex"
                >
                    <div className="border-b border-[var(--border-subtle)] px-3 py-3">
                        <a
                            href={backHref}
                            onClick={(e) => navigateHref(e, backHref)}
                            data-testid="project-settings-back-link"
                            className="mb-2.5 inline-flex items-center gap-1.5 rounded-md px-1.5 py-1 text-xs font-medium text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                        >
                            <ArrowLeft className="size-3.5" />
                            <span>{t('projects.settingsLayout.backToProject')}</span>
                        </a>
                        <div className="flex items-center gap-2.5 px-1">
                            <ProjectAvatar
                                projectId={project.id}
                                projectKey={project.key}
                                name={project.name}
                                color={project.avatar_color}
                                avatarUrl={project.avatar_url}
                                avatarPath={project.avatar_path}
                                size="sm"
                            />
                            <div className="min-w-0 flex-1">
                                <p className="truncate text-sm font-semibold tracking-tight text-[var(--text-primary)]">
                                    {project.name}
                                </p>
                                <p className="truncate text-[11px] text-[var(--text-muted)] capitalize">
                                    {t('projects.settingsLayout.spaceTypeLabel', {
                                        key: project.key,
                                        template: project.template,
                                    })}
                                </p>
                            </div>
                        </div>
                    </div>

                    <nav
                        aria-label={t('projects.sidebar.settings')}
                        className="flex-1 space-y-5 overflow-y-auto px-3 py-4"
                    >
                        {groups.map((group) => (
                            <div key={group.id} className="space-y-0.5">
                                <p className="px-2.5 pb-1 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    {group.label}
                                </p>

                                {group.items.map((item) => {
                                    const Icon = item.icon;
                                    const active = item.id === activeSection;
                                    return (
                                        <a
                                            key={item.id}
                                            href={item.href}
                                            onClick={(e) => handleNavigate(e, item)}
                                            data-testid={`project-settings-nav-${item.id}`}
                                            aria-current={active ? 'page' : undefined}
                                            className={navItemClass(active)}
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
                                            {item.badge && (
                                                <span
                                                    className={cn(
                                                        'shrink-0 rounded px-1.5 py-0.5 text-[10px] font-semibold',
                                                        active
                                                            ? 'bg-[var(--accent-primary)]/15 text-[var(--accent-fg)]'
                                                            : 'bg-[var(--bg-subtle)] text-[var(--text-muted)]',
                                                    )}
                                                >
                                                    {item.badge}
                                                </span>
                                            )}
                                            {item.external && (
                                                <ChevronRight className="size-3.5 shrink-0 text-[var(--text-muted)] opacity-70 group-hover:opacity-100" />
                                            )}
                                        </a>
                                    );
                                })}

                                {/* Collapsible Notifications group (Jira: Settings + Space email audit) */}
                                {group.id === 'general' && (
                                    <div className="pt-0.5">
                                        <button
                                            type="button"
                                            onClick={() => setNotificationsOpen((prev) => !prev)}
                                            data-testid="project-settings-nav-notifications-group"
                                            className={navItemClass(
                                                !notificationsOpen &&
                                                    (activeSection === 'notifications' ||
                                                        activeSection === 'email-audit'),
                                            )}
                                        >
                                            <Bell className="size-4 shrink-0 text-[var(--text-muted)] group-hover:text-[var(--text-primary)]" />
                                            <span className="flex-1 truncate text-left">
                                                {t('projects.settingsNav.notifications')}
                                            </span>
                                            {notificationsOpen ? (
                                                <ChevronDown className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                            ) : (
                                                <ChevronRight className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                            )}
                                        </button>
                                        {notificationsOpen && (
                                            <div className="mt-0.5 ml-3 space-y-0.5 border-l border-[var(--border-subtle)] pl-2.5">
                                                <a
                                                    href={`${base}/settings?section=notifications`}
                                                    onClick={(e) => {
                                                        e.preventDefault();
                                                        onSelectSection('notifications');
                                                    }}
                                                    data-testid="project-settings-nav-notifications"
                                                    aria-current={
                                                        activeSection === 'notifications' ? 'page' : undefined
                                                    }
                                                    className={navItemClass(activeSection === 'notifications')}
                                                >
                                                    <span className="flex-1 truncate">
                                                        {t('projects.settingsNav.notificationSettings')}
                                                    </span>
                                                </a>
                                                <a
                                                    href={`${base}/settings?section=email-audit`}
                                                    onClick={(e) => {
                                                        e.preventDefault();
                                                        onSelectSection('email-audit');
                                                    }}
                                                    data-testid="project-settings-nav-email-audit"
                                                    aria-current={activeSection === 'email-audit' ? 'page' : undefined}
                                                    className={navItemClass(activeSection === 'email-audit')}
                                                >
                                                    <span className="flex-1 truncate">
                                                        {t('projects.settingsNav.emailAudit')}
                                                    </span>
                                                    {emailAuditIssuesCount > 0 && (
                                                        <span className="shrink-0 rounded bg-[var(--danger-subtle)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--danger-fg)]">
                                                            {emailAuditIssuesCount}
                                                        </span>
                                                    )}
                                                </a>
                                            </div>
                                        )}
                                    </div>
                                )}

                                {/* Collapsible Work Types tree (Jira: Epic, Story, Task, Subtask + Add work type) */}
                                {group.id === 'work' && (
                                    <div className="order-first pt-0.5">
                                        <button
                                            type="button"
                                            onClick={() => {
                                                setWorkTypesOpen((prev) => !prev);
                                                if (activeSection !== 'issues') {
                                                    onSelectSection('issues');
                                                }
                                            }}
                                            data-testid="project-settings-nav-issues"
                                            className={navItemClass(activeSection === 'issues' && !selectedWorkTypeId)}
                                        >
                                            <LayoutGrid className="size-4 shrink-0 text-[var(--text-muted)] group-hover:text-[var(--text-primary)]" />
                                            <span className="flex-1 truncate text-left">
                                                {t('projects.settingsNav.issues')}
                                            </span>
                                            {hasWorkTypeMenu &&
                                                (workTypesOpen ? (
                                                    <ChevronDown className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                                ) : (
                                                    <ChevronRight className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                                ))}
                                        </button>
                                        {workTypesOpen && hasWorkTypeMenu && (
                                            <div className="mt-0.5 ml-3 space-y-0.5 border-l border-[var(--border-subtle)] pl-2.5">
                                                {activeWorkTypes.map((wt) => {
                                                    const wtActive =
                                                        activeSection === 'issues' && selectedWorkTypeId === wt.id;
                                                    return (
                                                        <button
                                                            key={wt.id}
                                                            type="button"
                                                            onClick={() => {
                                                                onSelectSection('issues');
                                                                onSelectWorkType?.(wt.id);
                                                            }}
                                                            data-testid={`project-settings-work-type-${wt.slug}`}
                                                            className={navItemClass(wtActive)}
                                                        >
                                                            <IssueTypeIcon
                                                                slug={wt.slug}
                                                                icon={wt.icon}
                                                                color={wt.color}
                                                                size={14}
                                                            />
                                                            <span className="flex-1 truncate text-left">{wt.name}</span>
                                                        </button>
                                                    );
                                                })}
                                                {canAdminister && onOpenAddWorkType && (
                                                    <button
                                                        type="button"
                                                        onClick={() => {
                                                            onSelectSection('issues');
                                                            onOpenAddWorkType();
                                                        }}
                                                        data-testid="project-settings-add-work-type-nav"
                                                        className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-xs font-medium text-[var(--accent-fg)] transition-colors hover:bg-[var(--bg-hover)]"
                                                    >
                                                        <Plus className="size-3.5 shrink-0" />
                                                        <span className="truncate">
                                                            {t('projects.workTypes.addWorkType')}
                                                        </span>
                                                    </button>
                                                )}
                                            </div>
                                        )}
                                    </div>
                                )}
                            </div>
                        ))}
                    </nav>

                    {activeOrg && (
                        <div className="border-t border-[var(--border-subtle)] p-3">
                            <a
                                href="/organizations/settings"
                                onClick={(e) => navigateHref(e, '/organizations/settings')}
                                className="group flex items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                            >
                                <Building2 className="size-4 shrink-0 text-[var(--text-muted)] group-hover:text-[var(--accent-fg)]" />
                                <span className="flex-1 truncate">{t('projects.settingsLayout.orgSettingsLink')}</span>
                                <ChevronRight className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                            </a>
                        </div>
                    )}
                </aside>

                {/* Main content pane */}
                <main className="min-w-0 flex-1 bg-[var(--bg-canvas)]">
                    <div className="mx-auto w-full max-w-5xl px-5 py-6 sm:px-8 sm:py-8">
                        <SettingsPageHeader
                            icon={
                                activeSection === 'approvals'
                                    ? FileCheck2
                                    : mobileItems.find((item) => item.id === activeSection)?.icon
                            }
                            title={title}
                            subtitle={subtitle}
                            badges={
                                <>
                                    <Badge variant="outline" className="font-mono">
                                        {project.key}
                                    </Badge>
                                    {project.archived_at && (
                                        <Badge variant="warning">{t('projects.archivedBadge')}</Badge>
                                    )}
                                </>
                            }
                            actions={headerActions}
                        />
                        {children}
                    </div>
                </main>
            </div>
        </AppShell>
    );
}
