import { router } from '@inertiajs/react';
import { Building2, ChevronRight, FlaskConical, Globe, HardDrive, KeyRound, Package, Shield } from 'lucide-react';
import type { ComponentType, MouseEvent, ReactNode } from 'react';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { cn } from '@/lib/utils';

export type SystemSettingsSection = 'general' | 'authentication' | 'social' | 'storage' | 'development' | 'system-apps';

export type SystemSettingsInlineSection = Exclude<SystemSettingsSection, 'system-apps'>;

export const VALID_SYSTEM_SECTIONS = new Set<SystemSettingsInlineSection>([
    'general',
    'authentication',
    'social',
    'storage',
    'development',
]);

interface NavItem {
    id: SystemSettingsSection;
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
    socialBadge,
    storageDriverLabel,
    title,
    subtitle,
    headerActions,
    children,
}: {
    activeSection: SystemSettingsSection;
    onSelectSection?: (section: SystemSettingsInlineSection) => void;
    socialBadge?: string;
    storageDriverLabel?: string;
    title: string;
    subtitle?: string;
    headerActions?: ReactNode;
    children: ReactNode;
}) {
    const translation = useTranslation();
    const vi = translation.locale === 'vi';
    const tr = (key: Parameters<typeof translation.t>[0], enFallback: string, viFallback: string) =>
        typeof translation.t === 'function' ? translation.t(key) : vi ? viFallback : enFallback;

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
            ],
        },
        {
            id: 'authentication',
            label: tr('systemSettings.groups.authentication', 'Identity & Access', 'Định danh & Truy cập'),
            items: [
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

    const sidebarTitle = tr('nav.systemSettings', 'System settings', 'Cài đặt hệ thống');
    const sidebarSubtitle = tr('systemSettings.sidebarSubtitle', 'Instance administration', 'Quản trị toàn hệ thống');
    const mobileMenuLabel = tr('systemSettings.mobileMenuLabel', 'System settings menu', 'Menu cài đặt hệ thống');

    return (
        <AppShell fullBleed>
            <div className="flex min-w-0 flex-1 flex-col md:flex-row">
                {/* Mobile / tablet horizontal section switcher */}
                <div
                    className="sticky top-14 z-20 flex items-center gap-1.5 overflow-x-auto border-b border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 md:hidden"
                    role="navigation"
                    aria-label={mobileMenuLabel}
                >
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

                {/* Desktop secondary sidebar */}
                <aside
                    id="system-settings-sidebar"
                    data-testid="system-settings-sidebar"
                    className="sticky top-14 hidden h-[calc(100dvh-3.5rem)] w-64 shrink-0 flex-col border-r border-[var(--border-default)] bg-[var(--bg-canvas)] md:flex"
                >
                    <div className="flex items-center gap-2.5 border-b border-[var(--border-subtle)] px-4 py-4">
                        <div className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                            <Shield className="size-4" />
                        </div>
                        <div className="min-w-0">
                            <p className="truncate text-sm font-semibold leading-tight text-[var(--text-primary)]">
                                {sidebarTitle}
                            </p>
                            <p className="truncate text-[11px] text-[var(--text-muted)]">{sidebarSubtitle}</p>
                        </div>
                    </div>

                    <nav aria-label={sidebarTitle} className="flex-1 space-y-5 overflow-y-auto px-3 py-4">
                        {groups.map((group) => (
                            <div key={group.id} className="space-y-1">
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
                </aside>

                {/* Main content pane */}
                <main className="min-w-0 flex-1 bg-[var(--bg-canvas)]">
                    <div className="mx-auto w-full max-w-4xl px-5 py-6 sm:px-8 sm:py-8">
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
