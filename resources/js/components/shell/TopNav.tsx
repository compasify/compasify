import { Link, usePage } from '@inertiajs/react';
import { BookOpen, Keyboard, LifeBuoy, Menu, PanelLeftClose, PanelLeftOpen, Plus, Search } from 'lucide-react';
import { useState } from 'react';
import { CompasifyLogo } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet';
import { useTranslation } from '@/i18n';
import { resolveSupportHref } from '@/lib/branding';
import type { SharedPageProps } from '@/types/auth';
import type { Project } from '@/types/org';
import { AccountSwitcher } from './AccountSwitcher';
import { AppNavigation } from './AppNavigation';
import { DensityToggle } from './DensityToggle';
import { LocaleToggle } from './LocaleToggle';
import { NotificationBell } from './NotificationBell';
import { OrgSwitcher } from './OrgSwitcher';
import { ThemeToggle } from './ThemeToggle';
import { shortcutLabel } from '@/lib/utils';

export function TopNav({
    project,
    sidebarCollapsed,
    onToggleSidebar,
    onOpenSearch,
    onOpenCreate,
    onOpenShortcuts,
}: {
    project?: Project | null;
    sidebarCollapsed?: boolean;
    onToggleSidebar?: () => void;
    onOpenSearch: () => void;
    onOpenCreate: () => void;
    onOpenShortcuts?: () => void;
}) {
    const { t, locale } = useTranslation();
    const { props } = usePage<SharedPageProps>();
    const [mobileOpen, setMobileOpen] = useState(false);
    const guidesBase = (props.guidesUrl || 'https://docs.compasify.com').replace(/\/+$/, '');
    const guidesHref = locale === 'vi' ? `${guidesBase}/vi/` : `${guidesBase}/`;
    const supportHref = resolveSupportHref(props.systemBranding);
    const sidebarLabel = sidebarCollapsed ? t('projects.sidebar.expand') : t('projects.sidebar.collapse');
    const SidebarIcon = sidebarCollapsed ? PanelLeftOpen : PanelLeftClose;

    return (
        <header className="sticky top-0 z-30 flex h-14 shrink-0 w-full items-center justify-between gap-2 border-b border-[var(--border-default)] bg-[var(--bg-elevated)]/95 px-2.5 backdrop-blur-xs sm:px-4">
            <div className="flex min-w-0 items-center gap-1 sm:gap-2">
                {/* Mobile Navigation Drawer (< md) */}
                <Sheet open={mobileOpen} onOpenChange={setMobileOpen}>
                    <SheetTrigger asChild>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            aria-label={t('nav.menu')}
                            data-testid="mobile-nav-trigger"
                            className="h-8 w-8 shrink-0 md:hidden"
                        >
                            <Menu className="h-4 w-4" />
                        </Button>
                    </SheetTrigger>
                    <SheetContent side="left" className="flex w-72 flex-col p-4">
                        <SheetHeader className="border-b border-[var(--border-subtle)] pb-3">
                            <SheetTitle className="flex items-center gap-2">
                                <CompasifyLogo size="sm" showWordmark appName={props.appName || 'Compasify'} />
                            </SheetTitle>
                            <SheetDescription className="sr-only">{t('nav.menu')}</SheetDescription>
                        </SheetHeader>

                        <div className="flex flex-1 min-h-0 flex-col overflow-y-auto">
                            <AppNavigation project={project} onNavigate={() => setMobileOpen(false)} />
                            <div className="mt-auto flex items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-3">
                                <div className="flex items-center gap-1">
                                    <DensityToggle />
                                    <LocaleToggle />
                                    <ThemeToggle />
                                </div>
                                <div className="flex items-center gap-1">
                                    <Button
                                        asChild
                                        variant="ghost"
                                        size="icon"
                                        className="h-8 w-8"
                                        title={t('nav.guides')}
                                    >
                                        <a
                                            href={guidesHref}
                                            target="_blank"
                                            rel="noopener noreferrer"
                                            aria-label={t('nav.guides')}
                                        >
                                            <BookOpen className="h-4 w-4" />
                                        </a>
                                    </Button>
                                    {onOpenShortcuts && (
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon"
                                            onClick={() => {
                                                setMobileOpen(false);
                                                onOpenShortcuts();
                                            }}
                                            aria-label={t('shortcuts.title')}
                                            className="h-8 w-8"
                                        >
                                            <Keyboard className="h-4 w-4" />
                                        </Button>
                                    )}
                                </div>
                            </div>
                        </div>
                    </SheetContent>
                </Sheet>

                {onToggleSidebar && (
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="hidden size-8 shrink-0 md:inline-flex"
                        onClick={onToggleSidebar}
                        aria-controls="project-sidebar"
                        aria-expanded={!sidebarCollapsed}
                        aria-label={sidebarLabel}
                        title={sidebarLabel}
                        data-testid="sidebar-collapse-btn"
                    >
                        <SidebarIcon className="size-4" />
                    </Button>
                )}
                <Link
                    href="/your-work"
                    className="flex shrink-0 items-center gap-2 pr-1 font-bold text-[var(--text-primary)]"
                >
                    <CompasifyLogo size="sm" appName={props.appName || 'Compasify'} />
                    <span className="hidden text-sm font-bold tracking-tight xl:inline whitespace-nowrap">
                        {props.appName || 'Compasify'}
                    </span>
                </Link>
            </div>
            <div className="flex min-w-0 flex-1 items-center justify-center gap-2 sm:px-3">
                {' '}
                <button
                    type="button"
                    onClick={onOpenSearch}
                    aria-label={t('nav.searchPlaceholder')}
                    data-testid="quick-search-trigger"
                    className="flex h-8 min-w-8 max-w-3xl flex-1 items-center justify-center rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] text-xs text-[var(--text-muted)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)] sm:justify-between sm:px-2.5 cursor-pointer"
                >
                    <span className="flex items-center gap-1.5 truncate">
                        <Search className="h-3.5 w-3.5 shrink-0" />
                        <span className="hidden truncate sm:inline">{t('nav.searchPlaceholder')}</span>
                    </span>
                    <kbd className="hidden rounded border border-[var(--border-default)] bg-[var(--bg-elevated)] px-1 py-0.5 text-[10px] font-mono xl:inline">
                        {shortcutLabel('K')}
                    </kbd>
                </button>
                <Button
                    type="button"
                    size="sm"
                    onClick={onOpenCreate}
                    aria-label={t('nav.create')}
                    data-testid="global-create-btn"
                    className="h-8 shrink-0 gap-1 px-2 text-xs font-semibold sm:ml-0.5 sm:px-2.5 whitespace-nowrap"
                >
                    <Plus className="h-3.5 w-3.5 shrink-0" />
                    <span className="hidden sm:inline">{t('nav.create')}</span>
                </Button>
            </div>

            <div className="flex shrink-0 items-center gap-1 sm:gap-1.5">
                <OrgSwitcher />
                <NotificationBell />
                <div className="hidden items-center gap-0.5 sm:flex">
                    <DensityToggle />
                    <LocaleToggle />
                    <ThemeToggle />
                    <Button
                        asChild
                        variant="ghost"
                        size="icon"
                        className="h-8 w-8"
                        title={t('nav.guides')}
                        data-testid="guides-trigger"
                    >
                        <a href={guidesHref} target="_blank" rel="noopener noreferrer" aria-label={t('nav.guides')}>
                            <BookOpen className="h-4 w-4" />
                        </a>
                    </Button>
                    {supportHref && (
                        <Button
                            asChild
                            variant="ghost"
                            size="icon"
                            className="h-8 w-8"
                            title={t('nav.support')}
                            data-testid="support-trigger"
                        >
                            <a
                                href={supportHref}
                                target={supportHref.startsWith('http') ? '_blank' : undefined}
                                rel={supportHref.startsWith('http') ? 'noopener noreferrer' : undefined}
                                aria-label={t('nav.support')}
                            >
                                <LifeBuoy className="h-4 w-4" />
                            </a>
                        </Button>
                    )}
                    {onOpenShortcuts && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            onClick={onOpenShortcuts}
                            aria-label={t('shortcuts.title')}
                            title={`${t('shortcuts.title')} (?)`}
                            data-testid="shortcuts-trigger"
                            className="h-8 w-8"
                        >
                            <Keyboard className="h-4 w-4" />
                        </Button>
                    )}
                </div>
                <AccountSwitcher />
            </div>
        </header>
    );
}
