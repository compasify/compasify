import { router } from '@inertiajs/react';
import { FolderKanban, Layers, Search, User as UserIcon, Users } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';

interface QuickSearchProject {
    id: number;
    key: string;
    name: string;
    avatar_color: string;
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
    status_name: string;
    url: string;
}

interface QuickSearchResponse {
    projects: QuickSearchProject[];
    teams: QuickSearchTeam[];
    people: QuickSearchPerson[];
    issues: QuickSearchIssue[];
}

export function QuickSearchModal({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
    const { t } = useTranslation();
    const [query, setQuery] = useState('');
    const [loading, setLoading] = useState(false);
    const [results, setResults] = useState<QuickSearchResponse>({ projects: [], teams: [], people: [], issues: [] });

    useEffect(() => {
        if (!open) return;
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

    const hasAny =
        results.issues.length > 0 ||
        results.projects.length > 0 ||
        results.teams.length > 0 ||
        results.people.length > 0;

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-xl p-0 overflow-hidden" data-testid="quick-search-modal">
                <DialogHeader className="sr-only">
                    <DialogTitle>{t('quickSearch.title')}</DialogTitle>
                </DialogHeader>
                <div className="flex items-center gap-2 border-b border-[var(--border-default)] px-4 py-3">
                    <Search className="h-4 w-4 text-[var(--text-muted)]" />
                    <Input
                        autoFocus
                        value={query}
                        onChange={(e) => setQuery(e.target.value)}
                        placeholder={t('quickSearch.placeholder')}
                        data-testid="quick-search-input"
                        className="border-0 bg-transparent px-0 shadow-none focus-visible:ring-0"
                    />
                </div>
                <div className="max-h-96 overflow-y-auto p-3 space-y-4">
                    {loading && <p className="px-2 py-3 text-xs text-[var(--text-muted)]">{t('common.loading')}</p>}
                    {!loading && !hasAny && (
                        <p className="px-2 py-6 text-center text-sm text-[var(--text-muted)]">
                            {t('common.noResults')}
                        </p>
                    )}

                    {results.issues.length > 0 && (
                        <div>
                            <p className="px-2 pb-1 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('quickSearch.issues')}
                            </p>
                            <div className="space-y-0.5">
                                {results.issues.map((issue) => (
                                    <button
                                        key={issue.id}
                                        type="button"
                                        onClick={() => go(issue.url)}
                                        className="flex w-full items-center gap-2.5 rounded-md px-2.5 py-2 text-left text-sm hover:bg-[var(--bg-hover)] cursor-pointer"
                                    >
                                        <Layers className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                                        <span className="font-mono text-xs font-semibold text-[var(--accent-fg)]">
                                            {issue.key}
                                        </span>
                                        <span className="flex-1 truncate font-medium text-[var(--text-primary)]">
                                            {issue.summary}
                                        </span>
                                        <span className="text-[11px] text-[var(--text-muted)]">
                                            {issue.status_name}
                                        </span>
                                    </button>
                                ))}
                            </div>
                        </div>
                    )}

                    {results.projects.length > 0 && (
                        <div>
                            <p className="px-2 pb-1 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('quickSearch.projects')}
                            </p>
                            <div className="space-y-0.5">
                                {results.projects.map((p) => (
                                    <button
                                        key={p.id}
                                        type="button"
                                        onClick={() => go(p.url)}
                                        className="flex w-full items-center gap-2.5 rounded-md px-2.5 py-2 text-left text-sm hover:bg-[var(--bg-hover)] cursor-pointer"
                                    >
                                        <span
                                            className="flex h-6 w-6 items-center justify-center rounded text-[11px] font-bold text-white"
                                            style={{ backgroundColor: p.avatar_color }}
                                        >
                                            {p.key.slice(0, 2)}
                                        </span>
                                        <span className="font-medium text-[var(--text-primary)]">{p.name}</span>
                                        <span className="text-xs font-mono text-[var(--text-muted)]">{p.key}</span>
                                        <FolderKanban className="ml-auto h-3.5 w-3.5 text-[var(--text-muted)]" />
                                    </button>
                                ))}
                            </div>
                        </div>
                    )}

                    {results.teams.length > 0 && (
                        <div>
                            <p className="px-2 pb-1 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('quickSearch.teams')}
                            </p>
                            <div className="space-y-0.5">
                                {results.teams.map((team) => (
                                    <button
                                        key={team.id}
                                        type="button"
                                        onClick={() => go(team.url)}
                                        className="flex w-full items-center gap-2.5 rounded-md px-2.5 py-2 text-left text-sm hover:bg-[var(--bg-hover)] cursor-pointer"
                                    >
                                        <Users className="h-4 w-4 text-[var(--accent-fg)]" />
                                        <span className="font-medium text-[var(--text-primary)]">{team.name}</span>
                                        <span className="text-xs font-mono text-[var(--text-muted)]">
                                            @{team.handle}
                                        </span>
                                    </button>
                                ))}
                            </div>
                        </div>
                    )}

                    {results.people.length > 0 && (
                        <div>
                            <p className="px-2 pb-1 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('quickSearch.people')}
                            </p>
                            <div className="space-y-0.5">
                                {results.people.map((person) => (
                                    <div
                                        key={person.id}
                                        className="flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-sm"
                                    >
                                        <UserIcon className="h-4 w-4 text-[var(--text-muted)]" />
                                        <div className="min-w-0 flex-1">
                                            <p className="truncate font-medium">{person.name}</p>
                                            <p className="truncate text-xs text-[var(--text-muted)]">{person.email}</p>
                                        </div>
                                        {person.job_title && (
                                            <span className="text-xs text-[var(--text-muted)]">{person.job_title}</span>
                                        )}
                                    </div>
                                ))}
                            </div>
                        </div>
                    )}
                </div>
                <div className="border-t border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-2 text-[11px] text-[var(--text-muted)]">
                    {t('quickSearch.hint')}
                </div>
            </DialogContent>
        </Dialog>
    );
}
