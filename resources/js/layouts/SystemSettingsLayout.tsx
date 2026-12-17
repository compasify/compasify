import { router, usePage } from '@inertiajs/react';
import {
    ArrowLeft,
    Building2,
    ChevronRight,
    FlaskConical,
    FolderKanban,
    Globe,
    HardDrive,
    KeyRound,
    LayoutDashboard,
    Mail,
    Megaphone,
    Package,
    Palette,
    Shield,
    SlidersHorizontal,
    Users,
    UsersRound,
} from 'lucide-react';
import type { ComponentType, MouseEvent, ReactNode } from 'react';
import { AdminSidebarMenu, type AdminSubMenuItem } from '@/components/shell/AdminSidebarMenu';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { cn } from '@/lib/utils';
import type { SharedPageProps } from '@/types/auth';

export type SystemSettingsSection =
    | 'overview'
    | 'general'
    | 'branding'
    | 'defaults'
    | 'announcements'
    | 'access'
    | 'authentication'
    | 'social'
    | 'mail'
    | 'storage'
    | 'development'
    | 'system-apps';

export type SystemSettingsInlineSection = Exclude<SystemSettingsSection, 'system-apps' | 'overview'>;

export type SystemOverviewTab = 'dashboard' | 'organizations' | 'projects' | 'users' | 'groups';

export const VALID_SYSTEM_SECTIONS = new Set<SystemSettingsInlineSection>([
    'general',
    'branding',
    'defaults',
    'announcements',
    'access',
    'authentication',
    'social',
    'mail',
    'storage',
    'development',
]);

interface NavItem {
    id: Exclude<SystemSettingsSection, 'overview'>;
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

export function SystemSettingsLayout({
    activeSection,
    onSelectSection,
    activeOverviewTab,
    onSelectOverviewTab,
    socialBadge,
    storageDriverLabel,
    mailDriverLabel,
    maintenanceActive,
    title,
    subtitle,
    headerActions,
    maxWidth = 'max-w-4xl',
    children,
}: {
    activeSection: SystemSettingsSection;
    onSelectSection?: (section: SystemSettingsInlineSection) => void;
    activeOverviewTab?: SystemOverviewTab;
    onSelectOverviewTab?: (tab: SystemOverviewTab) => void;
    socialBadge?: string;
    storageDriverLabel?: string;
    mailDriverLabel?: string;
    maintenanceActive?: boolean;
    title: string;
    subtitle?: string;
    headerActions?: ReactNode;
    maxWidth?: string;
    children: ReactNode;
}) {
    const translation = useTranslation();
    const page = usePage<SharedPageProps>();
    const activeOrg = page?.props?.auth?.activeOrganization ?? null;
    const vi = translation.locale === 'vi';
    const tr = (key: Parameters<typeof translation.t>[0], enFallback: string, viFallback: string) =>
        typeof translation.t === 'function' ? translation.t(key) : vi ? viFallback : enFallback;

    const overviewItems: AdminSubMenuItem[] = [
        {
            id: 'sys-overview-dashboard',
            label: tr('orgAdmin.overview.dashboard', 'Dashboard', 'Bảng điều khiển'),
            href: '/admin/system/overview?tab=dashboard',
            icon: LayoutDashboard,
            active: activeSection === 'overview' && activeOverviewTab === 'dashboard',
            onSelect: onSelectOverviewTab ? () => onSelectOverviewTab('dashboard') : undefined,
        },
        {
            id: 'sys-overview-organizations',
            label: tr('orgAdmin.overview.organizations', 'Organizations', 'Tổ chức'),
            href: '/admin/system/overview?tab=organizations',
            icon: Building2,
            active: activeSection === 'overview' && activeOverviewTab === 'organizations',
            onSelect: onSelectOverviewTab ? () => onSelectOverviewTab('organizations') : undefined,
        },
        {
            id: 'sys-overview-projects',
            label: tr('orgAdmin.overview.projects', 'Projects', 'Dự án'),
            href: '/admin/system/overview?tab=projects',
            icon: FolderKanban,
            active: activeSection === 'overview' && activeOverviewTab === 'projects',
            onSelect: onSelectOverviewTab ? () => onSelectOverviewTab('projects') : undefined,
        },
        {
            id: 'sys-overview-users',
            label: tr('orgAdmin.overview.users', 'Users', 'Người dùng'),
            href: '/admin/system/overview?tab=users',
            icon: Users,
            active: activeSection === 'overview' && activeOverviewTab === 'users',
            onSelect: onSelectOverviewTab ? () => onSelectOverviewTab('users') : undefined,
        },
        {
            id: 'sys-overview-groups',
            label: tr('orgAdmin.overview.groups', 'Groups', 'Nhóm'),
            href: '/admin/system/overview?tab=groups',
            icon: UsersRound,
            active: activeSection === 'overview' && activeOverviewTab === 'groups',
            onSelect: onSelectOverviewTab ? () => onSelectOverviewTab('groups') : undefined,
        },
    ];

    const groups: NavGroup[] = [
        {
            id: 'general',
            label: tr('systemSettings.groups.general', 'General', 'Chung'),
            items: [
                {
                    id: 'general',
                    label: tr('systemSettings.nav.general', 'Organizations & Access', 'Tổ chức & Truy cập'),
                    href: '/admin/system-settings?section=general',
                    icon: Building2,
                },
                {
                    id: 'branding',
                    label: tr('systemSettings.nav.branding', 'Branding & Appearance', 'Thương hiệu & Giao diện'),
                    href: '/admin/system-settings?section=branding',
                    icon: Palette,
                },
                {
                    id: 'defaults',
                    label: tr('systemSettings.nav.defaults', 'Defaults & Localization', 'Mặc định & Ngôn ngữ'),
                    href: '/admin/system-settings?section=defaults',
                    icon: SlidersHorizontal,
                },
                {
                    id: 'announcements',
                    label: tr('systemSettings.nav.announcements', 'Announcements & Links', 'Thông báo & Liên kết'),
                    href: '/admin/system-settings?section=announcements',
                    icon: Megaphone,
                },
            ],
        },
        {
            id: 'authentication',
            label: tr('systemSettings.groups.authentication', 'Identity & Access', 'Định danh & Truy cập'),
            items: [
                {
                    id: 'access',
                    label: tr('systemSettings.nav.access', 'Registration & Maintenance', 'Đăng ký & Bảo trì'),
                    href: '/admin/system-settings?section=access',
                    icon: Shield,
                    badge: maintenanceActive ? '503' : undefined,
                },
                {
                    id: 'authentication',
                    label: tr('systemSettings.nav.authentication', 'Authentication & SSO', 'Xác thực & SSO'),
                    href: '/admin/system-settings?section=authentication',
                    icon: KeyRound,
                },
                {
                    id: 'social',
                    label: tr('systemSettings.nav.social', 'Social Login Providers', 'Đăng nhập mạng xã hội'),
                    href: '/admin/system-settings?section=social',
                    icon: Globe,
                    badge: socialBadge,
                },
            ],
        },
        {
            id: 'infrastructure',
            label: tr('systemSettings.groups.infrastructure', 'Infrastructure', 'Hạ tầng'),
            items: [
                {
                    id: 'mail',
                    label: tr('systemSettings.nav.mail', 'Outbound Mail & SMTP', 'Email gửi đi & SMTP'),
                    href: '/admin/system-settings?section=mail',
                    icon: Mail,
                    badge: mailDriverLabel,
                },
                {
                    id: 'storage',
                    label: tr('systemSettings.nav.storage', 'Storage & Quotas', 'Lưu trữ & Hạn mức'),
                    href: '/admin/system-settings?section=storage',
                    icon: HardDrive,
                    badge: storageDriverLabel,
                },
            ],
        },
        {
            id: 'platform',
            label: tr('systemSettings.groups.platform', 'Apps & Platform', 'Ứng dụng & Nền tảng'),
            items: [
                {
                    id: 'development',
                    label: tr('systemSettings.nav.development', 'App Development', 'Phát triển ứng dụng'),
                    href: '/admin/system-settings?section=development',
                    icon: FlaskConical,
                },
                {
                    id: 'system-apps',
                    label: tr('systemSettings.nav.systemApps', 'App Releases & Policies', 'Phiên bản & Chính sách app'),
                    href: '/admin/system-apps',
                    icon: Package,
                    external: true,
                },
            ],
        },
    ];

    const allItems = groups.flatMap((group) => group.items);

    function handleNavigate(event: MouseEvent<HTMLAnchorElement>, item: NavItem) {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) {
            return;
        }
        if (item.id !== 'system-apps' && onSelectSection) {
            event.preventDefault();
            onSelectSection(item.id);
            return;
        }
        if (typeof router.visit === 'function') {
            event.preventDefault();
            router.visit(item.href);
        }
    }

    function navigateHref(event: MouseEvent<HTMLAnchorElement>, href: string, onSelect?: () => void) {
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

    const sidebarTitle = tr('nav.systemSettings', 'System settings', 'Cài đặt hệ thống');
    const overviewMenuLabel = tr('orgAdmin.overviewMenu', 'Overview', 'Tổng quan');
    const mobileMenuLabel = tr('systemSettings.mobileMenuLabel', 'System settings menu', 'Menu cài đặt hệ thống');
    const backLabel = tr('systemSettings.backToWorkspace', 'Back to workspace', 'Quay lại không gian làm việc');
    const orgAdminLabel = tr('systemSettings.orgAdminLink', 'Organization admin', 'Quản trị tổ chức');

    return (
        <AppShell fullBleed hideSidebar>
            <div className="flex min-w-0 flex-1 flex-col md:flex-row">
                {/* Mobile / tablet horizontal section switcher */}
                <div
                    className="sticky top-14 z-20 flex items-center gap-1.5 overflow-x-auto border-b border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 md:hidden"
                    role="navigation"
                    aria-label={mobileMenuLabel}
                >
                    <a
                        href="/your-work"
                        onClick={(e) => navigateHref(e, '/your-work')}
                        aria-label={backLabel}
                        className="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-2 py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    >
                        <ArrowLeft className="size-3.5" />
                    </a>
                    {overviewItems.map((item) => {
                        const Icon = item.icon ?? LayoutDashboard;
                        return (
                            <a
                                key={item.id}
                                href={item.href}
                                onClick={(e) => navigateHref(e, item.href, item.onSelect)}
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
                    {allItems.map((item) => {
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

                {/* Dedicated System Settings sidebar */}
                <aside
                    id="system-settings-sidebar"
                    data-testid="system-settings-sidebar"
                    className="sticky top-14 hidden h-[calc(100dvh-3.5rem)] w-64 shrink-0 flex-col border-r border-[var(--border-default)] bg-[var(--bg-surface)] md:flex"
                >
                    <div className="flex items-center gap-2 border-b border-[var(--border-subtle)] px-3 py-3">
                        <a
                            href="/your-work"
                            onClick={(e) => navigateHref(e, '/your-work')}
                            data-testid="system-settings-back-link"
                            aria-label={backLabel}
                            title={backLabel}
                            className="inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                        >
                            <ArrowLeft className="size-4" />
                        </a>
                        <span className="truncate text-sm font-semibold tracking-tight text-[var(--text-primary)]">
                            {sidebarTitle}
                        </span>
                    </div>

                    <nav aria-label={sidebarTitle} className="flex-1 space-y-5 overflow-y-auto px-3 py-4">
                        {groups.map((group) => (
                            <div key={group.id} className="space-y-1">
                                <p className="px-2.5 pb-1 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    {group.label}
                                </p>
                                {group.id === 'general' && (
                                    <AdminSidebarMenu
                                        id="system-overview"
                                        label={overviewMenuLabel}
                                        icon={LayoutDashboard}
                                        items={overviewItems}
                                        onNavigate={navigateHref}
                                    />
                                )}
                                {group.items.map((item) => {
                                    const Icon = item.icon;
                                    const active = item.id === activeSection;
                                    return (
                                        <a
                                            key={item.id}
                                            href={item.href}
                                            onClick={(e) => handleNavigate(e, item)}
                                            data-testid={`system-settings-nav-${item.id}`}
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
                                <span className="flex-1 truncate">{orgAdminLabel}</span>
                                <ChevronRight className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                            </a>
                        </div>
                    )}
                </aside>

                {/* Main content pane */}
                <main className="min-w-0 flex-1 bg-[var(--bg-canvas)]">
                    <div className={cn('mx-auto w-full px-5 py-6 sm:px-8 sm:py-8', maxWidth)}>
                        <header className="mb-6 flex flex-wrap items-start justify-between gap-4 border-b border-[var(--border-subtle)] pb-5">
                            <div className="min-w-0 space-y-1">
                                <h1 className="text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                                    {title}
                                </h1>
                                {subtitle && <p className="text-sm text-[var(--text-muted)]">{subtitle}</p>}
                            </div>
                            {headerActions && <div className="flex shrink-0 items-center gap-2">{headerActions}</div>}
                        </header>
                        {children}
                    </div>
                </main>
            </div>
        </AppShell>
    );
}
