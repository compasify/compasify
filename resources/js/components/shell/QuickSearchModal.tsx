import { router, usePage } from '@inertiajs/react';
import {
    BookOpen,
    Code2,
    Columns2,
    Copy,
    Download,
    Eye,
    FileCheck2,
    FilePlus2,
    Filter,
    Focus,
    FolderKanban,
    FolderPlus,
    Globe,
    History,
    Home,
    Keyboard,
    Layers,
    LayoutDashboard,
    Lock,
    Maximize2,
    Monitor,
    Moon,
    Plus,
    Rows4,
    Share2,
    Sparkles,
    Sun,
    Upload,
    User as UserIcon,
    Users,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { AskAnswer, type DocsAiAskResponse, type DocsAiCitation } from '@/components/docs/AskAnswer';
import { IssueTypeIcon, ProjectAvatar } from '@/components/icons/JiraIcons';
import {
    Command,
    CommandEmpty,
    CommandGroup,
    CommandInput,
    CommandItem,
    CommandList,
    CommandSeparator,
    CommandShortcut,
} from '@/components/ui/command';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useDensity } from '@/hooks/useDensity';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import { stripDiacritics, shortcutLabel } from '@/lib/utils';
import type { SharedPageProps } from '@/types/auth';
import type { Locale } from '@/types/auth';
import { DOCS_COMMAND_ACTIONS_EVENT, type DocsCommandAction, type DocsCommandIconKey } from '@/types/docs';
import { DocPageIcon, DocsLineIcon } from '@/components/icons/DocsIcons';

interface QuickSearchProject {
    id: number;
    key: string;
    name: string;
    avatar_color: string;
    avatar_url?: string | null;
    template: string;
    url: string;
}

interface QuickSearchTeam {
    id: number;
    name: string;
    handle: string;
    avatar_color: string;
    url: string;
}

interface QuickSearchPerson {
    id: number;
    name: string;
    email: string;
    job_title: string | null;
}

interface QuickSearchIssue {
    id: number;
    key: string;
    summary: string;
    redmine_number?: string | null;
    status_name: string;
    issue_type_slug?: string;
    issue_type_color?: string;
    url: string;
}

interface QuickSearchPage {
    id: number;
    title: string;
    scope: 'workspace' | 'project';
    project_id: number | null;
    project_key: string | null;
    icon_emoji: string | null;
    access: 'public' | 'private';
    snippet: string | null;
    url: string;
}

const DOCS_ICON_MAP: Record<DocsCommandIconKey, typeof DocsLineIcon> = {
    'file-plus': FilePlus2,
    eye: Eye,
    code: Code2,
    columns: Columns2,
    focus: Focus,
    maximize: Maximize2,
    copy: Copy,
    upload: Upload,
    download: Download,
    share: Share2,
    history: History,
};

interface QuickSearchResponse {
    projects: QuickSearchProject[];
    teams: QuickSearchTeam[];
    people: QuickSearchPerson[];
    issues: QuickSearchIssue[];
    pages?: QuickSearchPage[];
}

export function QuickSearchModal({
    open,
    onOpenChange,
    onOpenCreate,
    onOpenShortcuts,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    onOpenCreate?: () => void;
    onOpenShortcuts?: () => void;
}) {
    const { t, locale } = useTranslation();
    const { canCreateProject, guidesUrl } = usePage<SharedPageProps>().props;
    const { setTheme } = useTheme();
    const { toggleDensity } = useDensity();

    const [query, setQuery] = useState('');
    const [loading, setLoading] = useState(false);
    // The answer belongs to one question; editing the query drops it.
    const [ask, setAsk] = useState<{
        question: string;
        result?: DocsAiAskResponse;
        error?: string;
        disabled?: boolean;
    } | null>(null);
    const [docsActions, setDocsActions] = useState<DocsCommandAction[]>(() => {
        if (typeof window === 'undefined') return [];
        const existing = (window as unknown as Record<string, unknown>).__compasifyDocsCommandActions;
        return Array.isArray(existing) ? (existing as DocsCommandAction[]) : [];
    });
    const [results, setResults] = useState<QuickSearchResponse>({
        projects: [],
        teams: [],
        people: [],
        issues: [],
    });

    useEffect(() => {
        const readRegistry = () => {
            if (typeof window === 'undefined') return;
            const existing = (window as unknown as Record<string, unknown>).__compasifyDocsCommandActions;
            if (Array.isArray(existing)) {
                setDocsActions(existing as DocsCommandAction[]);
            }
        };
        readRegistry();
        const handler = (event: Event) => {
            const custom = event as CustomEvent<DocsCommandAction[] | { actions?: DocsCommandAction[] }>;
            if (Array.isArray(custom.detail)) {
                setDocsActions(custom.detail);
            } else if (custom.detail && Array.isArray(custom.detail.actions)) {
                setDocsActions(custom.detail.actions);
            }
        };
        window.addEventListener(DOCS_COMMAND_ACTIONS_EVENT, handler);
        return () => window.removeEventListener(DOCS_COMMAND_ACTIONS_EVENT, handler);
    }, [open]);

    useEffect(() => {
        if (!open) {
            setQuery('');
            return;
        }
        const controller = new AbortController();
        const timer = setTimeout(async () => {
            setLoading(true);
            try {
                const res = await fetch(`/search/quick?q=${encodeURIComponent(query)}`, {
                    headers: { Accept: 'application/json' },
                    signal: controller.signal,
                });
                if (res.ok) {
                    const data = (await res.json()) as QuickSearchResponse;
                    setResults(data);
                }
            } catch {
                // aborted or offline
            } finally {
                setLoading(false);
            }
        }, 120);

        return () => {
            clearTimeout(timer);
            controller.abort();
        };
    }, [open, query]);

    const go = (url: string) => {
        onOpenChange(false);
        router.visit(url);
    };

    const switchLocale = (next: Locale) => {
        onOpenChange(false);
        if (typeof document !== 'undefined') {
            document.cookie = `locale=${encodeURIComponent(next)};path=/;max-age=${60 * 60 * 24 * 365};SameSite=Lax`;
        }
        router.patch('/profile/locale', { locale: next }, { preserveScroll: true, preserveState: true });
    };

    const qLower = stripDiacritics(query.trim()).toLowerCase();
    const question = query.trim();
    const answer = ask && ask.question === question ? ask : null;

    const askAi = async () => {
        if (answer && !answer.error) return;
        setAsk({ question });
        const res = await docsRequest<DocsAiAskResponse>('POST', '/docs/ai/ask', { query: question });
        setAsk((current) => {
            if (current?.question !== question) return current;
            if (res.status === 503) return { question, disabled: true };
            if (!res.ok || !res.data) return { question, error: res.message ?? t('docs.ai.requestFailed') };
            return { question, result: res.data };
        });
    };

    const openSource = (citation: DocsAiCitation) => {
        const anchor = citation.heading_anchor?.trim();
        go(anchor ? `${citation.url}#${encodeURIComponent(anchor)}` : citation.url);
    };

    const commandActions = useMemo(() => {
        const items = [
            ...(onOpenCreate
                ? [
                      {
                          id: 'create-issue',
                          group: 'actions' as const,
                          label: t('commandPalette.createIssue'),
                          shortcut: 'C',
                          icon: Plus,
                          onSelect: () => {
                              onOpenChange(false);
                              onOpenCreate();
                          },
                      },
                  ]
                : []),
            ...(canCreateProject
                ? [
                      {
                          id: 'create-project',
                          group: 'actions' as const,
                          label: t('commandPalette.createProject'),
                          icon: FolderPlus,
                          onSelect: () => go('/projects/create'),
                      },
                  ]
                : []),
            {
                id: 'go-your-work',
                group: 'navigation' as const,
                label: t('commandPalette.goYourWork'),
                shortcut: 'G W',
                icon: Layers,
                onSelect: () => go('/your-work'),
            },
            {
                id: 'go-approvals',
                group: 'navigation' as const,
                label: t('commandPalette.goApprovals'),
                icon: FileCheck2,
                onSelect: () => go('/approvals/inbox'),
            },
            {
                id: 'go-projects',
                group: 'navigation' as const,
                label: t('commandPalette.goProjects'),
                shortcut: 'G P',
                icon: FolderKanban,
                onSelect: () => go('/projects'),
            },
            {
                id: 'go-all-issues',
                group: 'navigation' as const,
                label: t('commandPalette.goAllIssues'),
                shortcut: 'G I',
                icon: Layers,
                onSelect: () => go('/issues'),
            },
            {
                id: 'go-filters',
                group: 'navigation' as const,
                label: t('commandPalette.goFilters'),
                icon: Filter,
                onSelect: () => go('/filters'),
            },
            {
                id: 'go-dashboards',
                group: 'navigation' as const,
                label: t('commandPalette.goDashboards'),
                shortcut: 'G D',
                icon: LayoutDashboard,
                onSelect: () => go('/dashboards'),
            },
            {
                id: 'go-teams',
                group: 'navigation' as const,
                label: t('commandPalette.goTeams'),
                icon: Users,
                onSelect: () => go('/teams'),
            },
            {
                id: 'go-guides',
                group: 'navigation' as const,
                label: t('commandPalette.goGuides'),
                icon: BookOpen,
                onSelect: () => {
                    onOpenChange(false);
                    const guidesBase = (guidesUrl || 'https://docs.compasify.com').replace(/\/+$/, '');
                    const targetUrl = locale === 'vi' ? `${guidesBase}/vi/` : `${guidesBase}/`;
                    window.open(targetUrl, '_blank', 'noopener,noreferrer');
                },
            },
            {
                id: 'go-home',
                group: 'navigation' as const,
                label: t('commandPalette.goHome'),
                icon: Home,
                onSelect: () => go('/home'),
            },
            {
                id: 'toggle-density',
                group: 'preferences' as const,
                label: t('commandPalette.toggleDensity'),
                icon: Rows4,
                onSelect: () => {
                    onOpenChange(false);
                    toggleDensity();
                },
            },
            {
                id: 'theme-light',
                group: 'preferences' as const,
                label: t('commandPalette.themeLight'),
                icon: Sun,
                onSelect: () => {
                    onOpenChange(false);
                    setTheme('light');
                },
            },
            {
                id: 'theme-dark',
                group: 'preferences' as const,
                label: t('commandPalette.themeDark'),
                icon: Moon,
                onSelect: () => {
                    onOpenChange(false);
                    setTheme('dark');
                },
            },
            {
                id: 'theme-system',
                group: 'preferences' as const,
                label: t('commandPalette.themeSystem'),
                icon: Monitor,
                onSelect: () => {
                    onOpenChange(false);
                    setTheme('system');
                },
            },
            {
                id: 'switch-locale',
                group: 'preferences' as const,
                label: locale === 'en' ? t('commandPalette.switchVietnamese') : t('commandPalette.switchEnglish'),
                icon: Globe,
                onSelect: () => switchLocale(locale === 'en' ? 'vi' : 'en'),
            },
            ...(onOpenShortcuts
                ? [
                      {
                          id: 'keyboard-shortcuts',
                          group: 'preferences' as const,
                          label: t('commandPalette.keyboardShortcuts'),
                          shortcut: '?',
                          icon: Keyboard,
                          onSelect: () => {
                              onOpenChange(false);
                              onOpenShortcuts();
                          },
                      },
                  ]
                : []),
        ];

        if (!qLower) return items;
        return items.filter(
            (item) => stripDiacritics(item.label).toLowerCase().includes(qLower) || item.id.includes(qLower),
        );
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [qLower, locale, onOpenCreate, onOpenShortcuts, t, canCreateProject]);

    const actionItems = commandActions.filter((a) => a.group === 'actions');
    const navItems = commandActions.filter((a) => a.group === 'navigation');
    const prefItems = commandActions.filter((a) => a.group === 'preferences');

    const visibleDocsActions = useMemo(() => {
        const enabled = docsActions.filter((a) => !a.disabled);
        if (!qLower) return enabled;
        return enabled.filter(
            (a) => stripDiacritics(a.label).toLowerCase().includes(qLower) || a.id.toLowerCase().includes(qLower),
        );
    }, [docsActions, qLower]);

    const pages = results.pages ?? [];

    const hasServerResults =
        results.issues.length > 0 ||
        pages.length > 0 ||
        results.projects.length > 0 ||
        results.teams.length > 0 ||
        results.people.length > 0;

    const hasAny =
        question.length >= 3 || hasServerResults || commandActions.length > 0 || visibleDocsActions.length > 0;

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-xl overflow-hidden p-0" data-testid="quick-search-modal">
                <DialogHeader className="sr-only">
                    <DialogTitle>{t('commandPalette.title')}</DialogTitle>
                    <DialogDescription>{t('commandPalette.placeholder')}</DialogDescription>
                </DialogHeader>
                <Command shouldFilter={false}>
                    <CommandInput
                        autoFocus
                        value={query}
                        onValueChange={setQuery}
                        placeholder={t('commandPalette.placeholder')}
                        data-testid="quick-search-input"
                    />
                    <CommandList>
                        {loading && <p className="px-3 py-2 text-xs text-[var(--text-muted)]">{t('common.loading')}</p>}
                        {!loading && !hasAny && <CommandEmpty>{t('common.noResults')}</CommandEmpty>}

                        {results.issues.length > 0 && (
                            <CommandGroup heading={t('commandPalette.issues')}>
                                {results.issues.map((issue) => (
                                    <CommandItem
                                        key={`issue-${issue.id}`}
                                        value={`issue-${issue.key}-${issue.summary}`}
                                        onSelect={() => go(issue.url)}
                                    >
                                        <IssueTypeIcon
                                            slug={issue.issue_type_slug}
                                            color={issue.issue_type_color}
                                            size={15}
                                        />
                                        <span className="font-mono text-xs font-semibold text-[var(--accent-fg)]">
                                            {issue.key}
                                        </span>
                                        {issue.redmine_number && (
                                            <span
                                                className="font-mono text-xs text-[var(--text-muted)]"
                                                title={t('commandPalette.redmineNumber')}
                                            >
                                                #{issue.redmine_number}
                                            </span>
                                        )}
                                        <span className="flex-1 truncate font-medium text-[var(--text-primary)]">
                                            {issue.summary}
                                        </span>
                                        <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--text-muted)]">
                                            {issue.status_name}
                                        </span>
                                    </CommandItem>
                                ))}
                            </CommandGroup>
                        )}

                        {pages.length > 0 && (
                            <CommandGroup heading={t('docs.search.group')} data-testid="quick-search-pages">
                                {pages.map((pg) => (
                                    <CommandItem
                                        key={`page-${pg.id}`}
                                        value={`page-${pg.id}-${pg.title}`}
                                        onSelect={() => go(pg.url)}
                                    >
                                        {pg.icon_emoji ? (
                                            <span className="w-4 text-center text-sm leading-none">
                                                {pg.icon_emoji}
                                            </span>
                                        ) : (
                                            <DocPageIcon className="h-4 w-4" />
                                        )}
                                        <div className="min-w-0 flex-1">
                                            <p className="truncate font-medium text-[var(--text-primary)]">
                                                {pg.title || t('docs.untitled')}
                                            </p>
                                            {pg.snippet && (
                                                <p className="truncate text-xs text-[var(--text-muted)]">
                                                    {pg.snippet}
                                                </p>
                                            )}
                                        </div>
                                        {pg.access === 'private' && (
                                            <Lock className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                                        )}
                                        <CommandShortcut>
                                            {pg.scope === 'project' && pg.project_key
                                                ? pg.project_key
                                                : t('docs.scopeWorkspace')}
                                        </CommandShortcut>
                                    </CommandItem>
                                ))}
                            </CommandGroup>
                        )}

                        {question.length >= 3 && (
                            <CommandGroup heading={t('commandPalette.ai')}>
                                <CommandItem
                                    value="ask-ai"
                                    onSelect={() => void askAi()}
                                    data-testid="quick-search-ask-ai"
                                >
                                    <Sparkles className="h-4 w-4 text-[var(--accent-fg)]" />
                                    <span className="truncate">{t('commandPalette.askAi', { query: question })}</span>
                                </CommandItem>
                                {answer && (
                                    <div className="px-2 py-2" aria-live="polite">
                                        {answer.result ? (
                                            <AskAnswer result={answer.result} onOpen={openSource} />
                                        ) : answer.disabled ? (
                                            <p className="text-xs text-[var(--text-muted)]">
                                                {t('docs.ai.disabledDesc')}{' '}
                                                <button
                                                    type="button"
                                                    className="cursor-pointer font-medium text-[var(--accent-fg)] hover:underline"
                                                    onClick={() => go('/organizations/settings?tab=ai')}
                                                >
                                                    {t('ui.editorAiOpenSettings')}
                                                </button>
                                            </p>
                                        ) : answer.error ? (
                                            <p className="text-xs text-[var(--danger-fg)]" role="alert">
                                                {answer.error}
                                            </p>
                                        ) : (
                                            <p className="text-xs text-[var(--text-muted)]">{t('common.loading')}</p>
                                        )}
                                    </div>
                                )}
                            </CommandGroup>
                        )}

                        {results.projects.length > 0 && (
                            <CommandGroup heading={t('commandPalette.projects')}>
                                {results.projects.map((p) => (
                                    <CommandItem
                                        key={`project-${p.id}`}
                                        value={`project-${p.key}-${p.name}`}
                                        onSelect={() => go(p.url)}
                                    >
                                        <ProjectAvatar
                                            projectId={p.id}
                                            projectKey={p.key}
                                            name={p.name}
                                            color={p.avatar_color}
                                            avatarUrl={p.avatar_url}
                                            size="xs"
                                        />
                                        <span className="font-medium text-[var(--text-primary)]">{p.name}</span>
                                        <span className="font-mono text-xs text-[var(--text-muted)]">{p.key}</span>
                                        <CommandShortcut>
                                            {p.template === 'kanban' ? t('projects.kanban') : t('projects.scrum')}
                                        </CommandShortcut>
                                    </CommandItem>
                                ))}
                            </CommandGroup>
                        )}

                        {results.teams.length > 0 && (
                            <CommandGroup heading={t('commandPalette.teams')}>
                                {results.teams.map((team) => (
                                    <CommandItem
                                        key={`team-${team.id}`}
                                        value={`team-${team.handle}-${team.name}`}
                                        onSelect={() => go(team.url)}
                                    >
                                        <Users className="h-4 w-4 text-[var(--accent-fg)]" />
                                        <span className="font-medium text-[var(--text-primary)]">{team.name}</span>
                                        <span className="font-mono text-xs text-[var(--text-muted)]">
                                            @{team.handle}
                                        </span>
                                    </CommandItem>
                                ))}
                            </CommandGroup>
                        )}

                        {results.people.length > 0 && (
                            <CommandGroup heading={t('commandPalette.people')}>
                                {results.people.map((person) => (
                                    <CommandItem
                                        key={`person-${person.id}`}
                                        value={`person-${person.name}-${person.email}`}
                                        disabled
                                    >
                                        <UserIcon className="h-4 w-4 text-[var(--text-muted)]" />
                                        <div className="min-w-0 flex-1">
                                            <p className="truncate font-medium">{person.name}</p>
                                            <p className="truncate text-xs text-[var(--text-muted)]">{person.email}</p>
                                        </div>
                                        {person.job_title && (
                                            <span className="text-xs text-[var(--text-muted)]">{person.job_title}</span>
                                        )}
                                    </CommandItem>
                                ))}
                            </CommandGroup>
                        )}

                        {hasServerResults && (commandActions.length > 0 || visibleDocsActions.length > 0) && (
                            <CommandSeparator />
                        )}

                        {visibleDocsActions.length > 0 && (
                            <CommandGroup
                                heading={t('commandPalette.docsActions')}
                                data-testid="quick-search-docs-actions"
                            >
                                {visibleDocsActions.map((item) => {
                                    const Icon = item.icon ? DOCS_ICON_MAP[item.icon] : DocsLineIcon;
                                    return (
                                        <CommandItem
                                            key={item.id}
                                            value={item.id}
                                            data-testid={`quick-search-action-${item.id}`}
                                            onSelect={() => {
                                                onOpenChange(false);
                                                item.onSelect();
                                            }}
                                        >
                                            <Icon className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{item.label}</span>
                                            {item.shortcut && <CommandShortcut>{item.shortcut}</CommandShortcut>}
                                        </CommandItem>
                                    );
                                })}
                            </CommandGroup>
                        )}

                        {actionItems.length > 0 && (
                            <CommandGroup heading={t('commandPalette.actions')}>
                                {actionItems.map((item) => {
                                    const Icon = item.icon;
                                    return (
                                        <CommandItem key={item.id} value={item.id} onSelect={item.onSelect}>
                                            <Icon className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{item.label}</span>
                                            {item.shortcut && <CommandShortcut>{item.shortcut}</CommandShortcut>}
                                        </CommandItem>
                                    );
                                })}
                            </CommandGroup>
                        )}

                        {navItems.length > 0 && (
                            <CommandGroup heading={t('commandPalette.navigation')}>
                                {navItems.map((item) => {
                                    const Icon = item.icon;
                                    return (
                                        <CommandItem key={item.id} value={item.id} onSelect={item.onSelect}>
                                            <Icon className="h-4 w-4 text-[var(--text-muted)]" />
                                            <span>{item.label}</span>
                                            {item.shortcut && <CommandShortcut>{item.shortcut}</CommandShortcut>}
                                        </CommandItem>
                                    );
                                })}
                            </CommandGroup>
                        )}

                        {prefItems.length > 0 && (
                            <CommandGroup heading={t('commandPalette.preferences')}>
                                {prefItems.map((item) => {
                                    const Icon = item.icon;
                                    return (
                                        <CommandItem key={item.id} value={item.id} onSelect={item.onSelect}>
                                            <Icon className="h-4 w-4 text-[var(--text-muted)]" />
                                            <span>{item.label}</span>
                                            {item.shortcut && <CommandShortcut>{item.shortcut}</CommandShortcut>}
                                        </CommandItem>
                                    );
                                })}
                            </CommandGroup>
                        )}
                    </CommandList>
                    <div className="flex items-center justify-between border-t border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-2 text-[11px] text-[var(--text-muted)]">
                        <span>{t('commandPalette.hint')}</span>
                        <span className="font-mono">{shortcutLabel('K')}</span>
                    </div>
                </Command>
            </DialogContent>
        </Dialog>
    );
}
