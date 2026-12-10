import { Link, usePage } from '@inertiajs/react';
import { ChevronDown, FolderPlus, Plus, Search } from 'lucide-react';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import { AccountSwitcher } from './AccountSwitcher';
import { LocaleToggle } from './LocaleToggle';
import { NotificationBell } from './NotificationBell';
import { OrgSwitcher } from './OrgSwitcher';
import { ThemeToggle } from './ThemeToggle';

export function TopNav({ onOpenSearch, onOpenCreate }: { onOpenSearch: () => void; onOpenCreate: () => void }) {
    const { t } = useTranslation();
    const { url, props } = usePage<SharedPageProps>();
    const navProjects = props.navProjects ?? [];

    const isActive = (prefix: string) => url === prefix || url.startsWith(`${prefix}/`);

    return (
        <header className="sticky top-0 z-30 flex h-14 items-center justify-between border-b border-[var(--border-default)] bg-[var(--bg-elevated)] px-4">
            <div className="flex items-center gap-1.5 sm:gap-3">
                <Link href="/your-work" className="flex items-center gap-2 pr-2 font-bold text-[var(--text-primary)]">
                    <span className="flex h-7 w-7 items-center justify-center rounded-md bg-[var(--accent-primary)] text-xs font-extrabold text-white">
                        JC
                    </span>
                    <span className="hidden text-sm font-bold tracking-tight md:inline">
                        {props.appName || 'Compasify'}
                    </span>
                </Link>

                <nav className="flex items-center gap-1">
                    <Link
                        href="/your-work"
                        className={`rounded-md px-2.5 py-1.5 text-sm font-medium transition-colors ${
                            isActive('/your-work') || url === '/'
                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        {t('nav.yourWork')}
                    </Link>

                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <button
                                type="button"
                                className={`flex items-center gap-1 rounded-md px-2.5 py-1.5 text-sm font-medium transition-colors cursor-pointer ${
                                    isActive('/projects')
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                }`}
                            >
                                <span>{t('nav.projects')}</span>
                                <ChevronDown className="h-3.5 w-3.5 opacity-70" />
                            </button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="start" className="w-64">
                            <DropdownMenuLabel>{t('nav.projects')}</DropdownMenuLabel>
                            {navProjects.length === 0 ? (
                                <div className="px-2.5 py-2 text-xs text-[var(--text-muted)]">
                                    {t('yourWork.noProjects')}
                                </div>
                            ) : (
                                navProjects.slice(0, 6).map((p) => (
                                    <DropdownMenuItem key={p.id} asChild>
                                        <Link href={`/projects/${p.id}/issues`}>
                                            <span
                                                className="flex h-5 w-5 shrink-0 items-center justify-center rounded text-[10px] font-bold text-white"
                                                style={{ backgroundColor: p.avatar_color }}
                                            >
                                                {p.key.slice(0, 2)}
                                            </span>
                                            <span className="flex-1 truncate">{p.name}</span>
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
                            <DropdownMenuItem asChild>
                                <Link href="/projects/create">
                                    <FolderPlus className="h-3.5 w-3.5" />
                                    <span>{t('nav.createProject')}</span>
                                </Link>
                            </DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenu>

                    <Link
                        href="/teams"
                        className={`rounded-md px-2.5 py-1.5 text-sm font-medium transition-colors ${
                            isActive('/teams')
                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        {t('nav.teams')}
                    </Link>

                    <Link
                        href="/issues"
                        className={`hidden rounded-md px-2.5 py-1.5 text-sm font-medium transition-colors md:inline ${
                            isActive('/issues')
                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        {t('nav.allIssues')}
                    </Link>

                    <Link
                        href="/filters"
                        className={`hidden rounded-md px-2.5 py-1.5 text-sm font-medium transition-colors lg:inline ${
                            isActive('/filters')
                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        {t('nav.filters')}
                    </Link>

                    <Link
                        href="/dashboards"
                        className={`hidden rounded-md px-2.5 py-1.5 text-sm font-medium transition-colors lg:inline ${
                            isActive('/dashboards')
                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        {t('nav.dashboards')}
                    </Link>
                </nav>

                <Button
                    type="button"
                    size="sm"
                    onClick={onOpenCreate}
                    data-testid="global-create-btn"
                    className="ml-1 h-8 gap-1 px-3 text-xs font-semibold"
                >
                    <Plus className="h-3.5 w-3.5" />
                    <span>{t('nav.create')}</span>
                </Button>
            </div>

            <div className="flex items-center gap-1.5 sm:gap-2">
                <button
                    type="button"
                    onClick={onOpenSearch}
                    data-testid="quick-search-trigger"
                    className="flex h-8 w-40 items-center justify-between rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 text-xs text-[var(--text-muted)] hover:bg-[var(--bg-hover)] sm:w-56 cursor-pointer"
                >
                    <span className="flex items-center gap-1.5 truncate">
                        <Search className="h-3.5 w-3.5 shrink-0" />
                        <span className="truncate">{t('nav.searchPlaceholder')}</span>
                    </span>
                    <kbd className="rounded border border-[var(--border-default)] bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10px] font-mono">
                        /
                    </kbd>
                </button>

                <OrgSwitcher />
                <NotificationBell />
                <LocaleToggle />
                <ThemeToggle />
                <AccountSwitcher />
            </div>
        </header>
    );
}
