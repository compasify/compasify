import { Link, usePage } from '@inertiajs/react';
import { ChevronDown, FolderPlus, Keyboard, Menu, MoreHorizontal, Plus, Search, Star } from 'lucide-react';
import { useState } from 'react';
import { CompasifyLogo, ProjectAvatar } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import { AccountSwitcher } from './AccountSwitcher';
import { DensityToggle } from './DensityToggle';
import { LocaleToggle } from './LocaleToggle';
import { NotificationBell } from './NotificationBell';
import { OrgSwitcher } from './OrgSwitcher';
import { ThemeToggle } from './ThemeToggle';

export function TopNav({
    onOpenSearch,
    onOpenCreate,
    onOpenShortcuts,
}: {
    onOpenSearch: () => void;
    onOpenCreate: () => void;
    onOpenShortcuts?: () => void;
}) {
    const { t } = useTranslation();
    const { url, props } = usePage<SharedPageProps>();
    const navProjects = props.navProjects ?? [];
    const starredSet = new Set(props.starredProjectIds ?? []);
    const isProjectStarred = (p: (typeof navProjects)[number]) => Boolean(p.is_starred || starredSet.has(p.id));
    const sortedNavProjects = [...navProjects].sort(
        (a, b) => Number(isProjectStarred(b)) - Number(isProjectStarred(a)),
    );
    const [mobileOpen, setMobileOpen] = useState(false);

    const isActive = (prefix: string) => url === prefix || url.startsWith(`${prefix}/`);

    const navLinkClass = (active: boolean) =>
        `whitespace-nowrap shrink-0 rounded-md px-2 py-1.5 text-[13px] font-medium transition-colors ${
            active
                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
        }`;

    const mobileLinkClass = (active: boolean) =>
        `flex items-center justify-between rounded-md px-3 py-2 text-sm font-medium transition-colors ${
            active
                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
        }`;

    return (
        <header className="sticky top-0 z-30 flex h-14 w-full items-center justify-between gap-2 border-b border-[var(--border-default)] bg-[var(--bg-elevated)]/95 px-2.5 backdrop-blur-xs sm:px-4">
            <div className="flex min-w-0 items-center gap-1 sm:gap-2">
                {/* Mobile Navigation Drawer (< lg) */}
                <Sheet open={mobileOpen} onOpenChange={setMobileOpen}>
                    <SheetTrigger asChild>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            aria-label={t('nav.menu')}
                            data-testid="mobile-nav-trigger"
                            className="h-8 w-8 shrink-0 lg:hidden"
                        >
                            <Menu className="h-4 w-4" />
                        </Button>
                    </SheetTrigger>
                    <SheetContent side="left" className="w-72 p-4">
                        <SheetHeader className="border-b border-[var(--border-subtle)] pb-3">
                            <SheetTitle className="flex items-center gap-2">
                                <CompasifyLogo size="sm" showWordmark appName={props.appName || 'Compasify'} />
                            </SheetTitle>
                            <SheetDescription className="sr-only">{t('nav.menu')}</SheetDescription>
                        </SheetHeader>

                        <nav className="flex flex-1 flex-col gap-1 overflow-y-auto py-2">
                            <Link
                                href="/your-work"
                                onClick={() => setMobileOpen(false)}
                                className={mobileLinkClass(isActive('/your-work') || url === '/')}
                            >
                                {t('nav.yourWork')}
                            </Link>
                            <Link
                                href="/my-tasks"
                                onClick={() => setMobileOpen(false)}
                                data-testid="mobile-nav-my-tasks"
                                className={mobileLinkClass(isActive('/my-tasks'))}
                            >
                                {t('nav.myTasks')}
                            </Link>
                            <Link
                                href="/projects"
                                onClick={() => setMobileOpen(false)}
                                className={mobileLinkClass(isActive('/projects'))}
                            >
                                {t('nav.projects')}
                            </Link>
                            <Link
                                href="/teams"
                                onClick={() => setMobileOpen(false)}
                                className={mobileLinkClass(isActive('/teams'))}
                            >
                                {t('nav.teams')}
                            </Link>
                            <Link
                                href="/issues"
                                onClick={() => setMobileOpen(false)}
                                className={mobileLinkClass(isActive('/issues'))}
                            >
                                {t('nav.allIssues')}
                            </Link>
                            <Link
                                href="/docs"
                                onClick={() => setMobileOpen(false)}
                                data-testid="mobile-nav-docs"
                                className={mobileLinkClass(isActive('/docs'))}
                            >
                                {t('docs.nav')}
                            </Link>
                            <Link
                                href="/filters"
                                onClick={() => setMobileOpen(false)}
                                className={mobileLinkClass(isActive('/filters'))}
                            >
                                {t('nav.filters')}
                            </Link>
                            <Link
                                href="/dashboards"
                                onClick={() => setMobileOpen(false)}
                                className={mobileLinkClass(isActive('/dashboards'))}
                            >
                                {t('nav.dashboards')}
                            </Link>
                            <Link
                                href="/goals"
                                onClick={() => setMobileOpen(false)}
                                data-testid="mobile-nav-goals"
                                className={mobileLinkClass(isActive('/goals'))}
                            >
                                {t('nav.goals')}
                            </Link>

                            {navProjects.length > 0 && (
                                <div className="mt-3 border-t border-[var(--border-subtle)] pt-3">
                                    <p className="px-3 pb-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('nav.projects')}
                                    </p>
                                    <div className="space-y-0.5">
                                        {sortedNavProjects.slice(0, 5).map((p) => (
                                            <Link
                                                key={p.id}
                                                href={`/projects/${p.id}/issues`}
                                                onClick={() => setMobileOpen(false)}
                                                className="flex items-center gap-2 rounded-md px-3 py-1.5 text-sm text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                            >
                                                <ProjectAvatar
                                                    projectKey={p.key}
                                                    name={p.name}
                                                    color={p.avatar_color}
                                                    size="xs"
                                                />
                                                <span className="flex-1 truncate">{p.name}</span>
                                                {isProjectStarred(p) && (
                                                    <Star className="h-3.5 w-3.5 shrink-0 fill-amber-400 text-amber-400" />
                                                )}
                                            </Link>
                                        ))}
                                    </div>
                                </div>
                            )}

                            <div className="mt-auto flex items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-3">
                                <div className="flex items-center gap-1">
                                    <DensityToggle />
                                    <LocaleToggle />
                                    <ThemeToggle />
                                </div>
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
                        </nav>
                    </SheetContent>
                </Sheet>

                <Link
                    href="/your-work"
                    className="flex shrink-0 items-center gap-2 pr-1 font-bold text-[var(--text-primary)]"
                >
                    <CompasifyLogo size="sm" appName={props.appName || 'Compasify'} />
                    <span className="hidden text-sm font-bold tracking-tight xl:inline whitespace-nowrap">
                        {props.appName || 'Compasify'}
                    </span>
                </Link>

                {/* Desktop Navigation (>= lg) */}
                <nav className="hidden min-w-0 items-center gap-0.5 lg:flex">
                    <Link href="/your-work" className={navLinkClass(isActive('/your-work') || url === '/')}>
                        {t('nav.yourWork')}
                    </Link>

                    <Link href="/my-tasks" data-testid="nav-my-tasks" className={navLinkClass(isActive('/my-tasks'))}>
                        {t('nav.myTasks')}
                    </Link>

                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <button
                                type="button"
                                className={`flex items-center gap-1 cursor-pointer ${navLinkClass(isActive('/projects'))}`}
                            >
                                <span>{t('nav.projects')}</span>
                                <ChevronDown className="h-3.5 w-3.5 shrink-0 opacity-70" />
                            </button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="start" className="w-64">
                            <DropdownMenuLabel>{t('nav.projects')}</DropdownMenuLabel>
                            {navProjects.length === 0 ? (
                                <div className="px-2.5 py-2 text-xs text-[var(--text-muted)]">
                                    {t('yourWork.noProjects')}
                                </div>
                            ) : (
                                sortedNavProjects.slice(0, 6).map((p) => (
                                    <DropdownMenuItem key={p.id} asChild>
                                        <Link href={`/projects/${p.id}/issues`}>
                                            <ProjectAvatar
                                                projectKey={p.key}
                                                name={p.name}
                                                color={p.avatar_color}
                                                size="xs"
                                            />
                                            <span className="flex-1 truncate">{p.name}</span>
                                            {isProjectStarred(p) && (
                                                <Star
                                                    className="h-3.5 w-3.5 shrink-0 fill-amber-400 text-amber-400"
                                                    data-testid={`topnav-project-star-${p.id}`}
                                                />
                                            )}
                                            <span className="text-[11px] font-mono text-[var(--text-muted)]">
                                                {p.key}
                                            </span>
                                        </Link>
                                    </DropdownMenuItem>
                                ))
                            )}
                            <DropdownMenuSeparator />
                            <DropdownMenuItem asChild>
                                <Link href="/projects">{t('nav.viewAllProjects')}</Link>
                            </DropdownMenuItem>
                            {props.canCreateProject && (
                                <DropdownMenuItem asChild>
                                    <Link href="/projects/create">
                                        <FolderPlus className="h-3.5 w-3.5" />
                                        <span>{t('nav.createProject')}</span>
                                    </Link>
                                </DropdownMenuItem>
                            )}
                        </DropdownMenuContent>
                    </DropdownMenu>

                    <Link href="/teams" className={navLinkClass(isActive('/teams'))}>
                        {t('nav.teams')}
                    </Link>

                    <Link href="/issues" className={navLinkClass(isActive('/issues'))}>
                        {t('nav.allIssues')}
                    </Link>

                    <Link
                        href="/docs"
                        data-testid="nav-docs"
                        className={`hidden xl:inline ${navLinkClass(isActive('/docs'))}`}
                    >
                        {t('docs.nav')}
                    </Link>

                    <Link href="/filters" className={`hidden xl:inline ${navLinkClass(isActive('/filters'))}`}>
                        {t('nav.filters')}
                    </Link>

                    <Link href="/dashboards" className={`hidden xl:inline ${navLinkClass(isActive('/dashboards'))}`}>
                        {t('nav.dashboards')}
                    </Link>

                    <Link
                        href="/goals"
                        data-testid="nav-goals"
                        className={`hidden xl:inline ${navLinkClass(isActive('/goals'))}`}
                    >
                        {t('nav.goals')}
                    </Link>

                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <button
                                type="button"
                                aria-label={t('nav.menu')}
                                className="inline-flex items-center rounded-md px-2 py-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] xl:hidden cursor-pointer"
                            >
                                <MoreHorizontal className="h-4 w-4" />
                            </button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="start">
                            <DropdownMenuItem asChild>
                                <Link href="/docs">{t('docs.nav')}</Link>
                            </DropdownMenuItem>
                            <DropdownMenuItem asChild>
                                <Link href="/filters">{t('nav.filters')}</Link>
                            </DropdownMenuItem>
                            <DropdownMenuItem asChild>
                                <Link href="/dashboards">{t('nav.dashboards')}</Link>
                            </DropdownMenuItem>
                            <DropdownMenuItem asChild>
                                <Link href="/goals">{t('nav.goals')}</Link>
                            </DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenu>
                </nav>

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
                <button
                    type="button"
                    onClick={onOpenSearch}
                    aria-label={t('nav.searchPlaceholder')}
                    data-testid="quick-search-trigger"
                    className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] text-xs text-[var(--text-muted)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)] sm:w-32 sm:justify-between sm:px-2.5 2xl:w-48 cursor-pointer"
                >
                    <span className="flex items-center gap-1.5 truncate">
                        <Search className="h-3.5 w-3.5 shrink-0" />
                        <span className="hidden truncate sm:inline">{t('nav.searchPlaceholder')}</span>
                    </span>
                    <kbd className="hidden rounded border border-[var(--border-default)] bg-[var(--bg-elevated)] px-1 py-0.5 text-[10px] font-mono xl:inline">
                        ⌘K
                    </kbd>
                </button>

                <OrgSwitcher />
                <NotificationBell />
                <div className="hidden items-center gap-0.5 sm:flex">
                    <DensityToggle />
                    <LocaleToggle />
                    <ThemeToggle />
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
