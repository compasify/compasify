import { Head, Link, router } from '@inertiajs/react';
import {
    Activity,
    ExternalLink,
    FolderGit2,
    GitBranch,
    GitCommit,
    GitPullRequest,
    Plug,
    Search,
    X,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { developmentUrl, externalDevelopmentUrl } from '@/components/issues/development-links';
import { UnlinkedMergeRequests } from '@/components/merge-requests/UnlinkedMergeRequests';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { DevLinkKind, IssueDevLinkDto } from '@/types/automation';
import type { GitLabRepoMappingDto, OpenMergeRequestDto } from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';

type KindFilter = 'all' | DevLinkKind;

interface ProjectDevLinkItem extends IssueDevLinkDto {
    issue_key: string;
    issue_summary: string;
}

interface DevCounts {
    branches: number;
    commits: number;
    pull_requests: number;
    ci_runs: number;
}

function statusVariant(status: string): 'success' | 'danger' | 'warning' | 'default' | 'outline' {
    const s = status.toLowerCase();
    if (s === 'merged' || s === 'success' || s === 'passed' || s === 'active') return 'success';
    if (s === 'failure' || s === 'failed' || s === 'error' || s === 'closed' || s === 'deleted') return 'danger';
    if (s === 'running' || s === 'pending' || s === 'opened' || s === 'open') return 'warning';
    return 'outline';
}

function KindIcon({ kind }: { kind: DevLinkKind }) {
    if (kind === 'branch') return <GitBranch className="h-4 w-4 text-[var(--accent-fg)]" />;
    if (kind === 'commit') return <GitCommit className="h-4 w-4 text-[var(--text-secondary)]" />;
    if (kind === 'pull_request') return <GitPullRequest className="h-4 w-4 text-[var(--status-done-fg)]" />;
    return <Activity className="h-4 w-4 text-[var(--warning-fg)]" />;
}

export default function ProjectDevelopment({
    project,
    devLinks = [],
    counts = { branches: 0, commits: 0, pull_requests: 0, ci_runs: 0 },
    repoMappings = [],
    unlinkedMergeRequests = [],
    searchQuery = '',
    kindFilter = 'all',
    issueKey,
}: {
    project: Project;
    devLinks?: ProjectDevLinkItem[];
    counts?: DevCounts;
    repoMappings?: GitLabRepoMappingDto[];
    unlinkedMergeRequests?: OpenMergeRequestDto[];
    searchQuery?: string;
    kindFilter?: KindFilter;
    issueKey?: string | null;
}) {
    const { t, locale } = useTranslation();
    const [q, setQ] = useState(searchQuery);
    const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);

    useEffect(() => {
        setQ(searchQuery);
    }, [searchQuery]);

    useEffect(() => {
        return () => {
            if (debounceRef.current) clearTimeout(debounceRef.current);
        };
    }, []);

    const navigateFilter = (
        nextKind: KindFilter,
        nextQuery: string,
        nextIssueKey: string | null = issueKey ?? null,
    ) => {
        if (debounceRef.current) {
            clearTimeout(debounceRef.current);
            debounceRef.current = null;
        }
        const params: Record<string, string> = {};
        if (nextIssueKey) params.issue = nextIssueKey;
        if (nextKind !== 'all') params.kind = nextKind;
        if (nextQuery.trim()) params.q = nextQuery.trim();
        router.get(`/projects/${project.id}/development`, params, {
            preserveState: true,
            replace: true,
        });
    };

    const handleSearchChange = (value: string) => {
        setQ(value);
        if (debounceRef.current) clearTimeout(debounceRef.current);
        debounceRef.current = setTimeout(() => {
            navigateFilter(kindFilter, value);
        }, 300);
    };

    const submitSearch = (e: React.FormEvent) => {
        e.preventDefault();
        navigateFilter(kindFilter, q);
    };

    const clearAllFilters = () => {
        setQ('');
        navigateFilter('all', '', null);
    };

    const total = counts.branches + counts.commits + counts.pull_requests + counts.ci_runs;
    const hasFilterQuery = Boolean(searchQuery.trim() || q.trim() || kindFilter !== 'all');
    const hasAnyScopeOrFilter = Boolean(issueKey || searchQuery.trim() || kindFilter !== 'all');
    const showToolbar = total > 0 || hasAnyScopeOrFilter;
    const integrationsHref = `/projects/${project.id}/settings?section=integrations`;

    const filters: Array<{ key: KindFilter; label: string; count: number }> = [
        { key: 'all', label: t('projects.developmentPage.filterAll'), count: total },
        { key: 'branch', label: t('projects.developmentPage.branches'), count: counts.branches },
        { key: 'commit', label: t('projects.developmentPage.commits'), count: counts.commits },
        {
            key: 'pull_request',
            label: t('projects.developmentPage.pullRequests'),
            count: counts.pull_requests,
        },
        { key: 'ci_run', label: t('projects.developmentPage.ciRuns'), count: counts.ci_runs },
    ];

    return (
        <ProjectLayout project={project} activeTab="development" tabs>
            <Head title={`${project.key} · ${t('projects.developmentPage.title')}`} />
            <div className="w-full space-y-4" data-testid="project-development-page">
                {issueKey && (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-xs text-[var(--text-secondary)]">
                        <div className="flex flex-wrap items-center gap-2">
                            <span>{t('projects.developmentPage.scopedToIssue')}:</span>
                            <Link
                                href={`/browse/${issueKey}`}
                                className="rounded bg-[var(--accent-subtle)] px-2 py-0.5 font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                            >
                                {issueKey}
                            </Link>
                            <Link
                                href={developmentUrl(project.id, 'deployments', issueKey)}
                                className="font-medium text-[var(--accent-fg)] hover:underline"
                            >
                                {t('enterpriseIntegrations.sidebar.deployments')}
                            </Link>
                        </div>
                        <Button asChild size="sm" variant="outline" className="h-7 text-xs">
                            <Link href={developmentUrl(project.id, 'development')}>
                                {t('projects.developmentPage.clearIssueFilter')}
                            </Link>
                        </Button>
                    </div>
                )}

                {showToolbar && (
                    <div
                        className="flex flex-wrap items-center justify-between gap-2"
                        data-testid="development-toolbar"
                    >
                        <div className="flex min-w-0 flex-wrap items-center gap-2">
                            <form onSubmit={submitSearch} className="relative w-60 max-w-full">
                                <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                                <input
                                    value={q}
                                    onChange={(e) => handleSearchChange(e.target.value)}
                                    placeholder={t('projects.developmentPage.searchPlaceholder')}
                                    aria-label={t('projects.developmentPage.searchPlaceholder')}
                                    data-testid="development-search-input"
                                    className="h-8 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] pr-7 pl-7 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] hover:border-[var(--border-strong)] focus:border-[var(--focus-ring)] focus:outline-none focus:ring-1 focus:ring-[var(--focus-ring)]"
                                />
                                {q && (
                                    <button
                                        type="button"
                                        aria-label={t('common.close')}
                                        onClick={() => {
                                            setQ('');
                                            navigateFilter(kindFilter, '');
                                        }}
                                        className="absolute top-1/2 right-1.5 flex h-5 w-5 -translate-y-1/2 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
                                    >
                                        <X className="h-3 w-3" />
                                    </button>
                                )}
                            </form>

                            <div
                                role="tablist"
                                aria-label={t('projects.developmentPage.title')}
                                className="inline-flex max-w-full flex-wrap items-center gap-0.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-0.5"
                            >
                                {filters.map((f) => {
                                    const active = kindFilter === f.key;
                                    return (
                                        <button
                                            key={f.key}
                                            type="button"
                                            role="tab"
                                            aria-selected={active}
                                            onClick={() => navigateFilter(f.key, q)}
                                            data-testid={`development-filter-${f.key}`}
                                            className={`inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-[5px] px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] ${
                                                active
                                                    ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                                            }`}
                                        >
                                            <span>{f.label}</span>
                                            <span
                                                className={`rounded px-1.5 py-0.5 text-[10px] leading-none font-semibold tabular-nums ${
                                                    active
                                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                        : 'bg-[var(--bg-canvas)]/70 text-[var(--text-muted)]'
                                                }`}
                                            >
                                                {f.count}
                                            </span>
                                        </button>
                                    );
                                })}
                            </div>

                            {hasFilterQuery && (
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    onClick={clearAllFilters}
                                    data-testid="development-clear-filters"
                                    className="h-8 text-xs"
                                >
                                    {t('agile.board.clearFilters')}
                                </Button>
                            )}
                        </div>

                        <Button asChild size="sm" variant="outline" className="h-8 shrink-0 gap-1.5 text-xs">
                            <Link href={integrationsHref}>
                                <Plug className="h-3.5 w-3.5" />
                                <span>{t('projects.developmentPage.configureIntegrations')}</span>
                            </Link>
                        </Button>
                    </div>
                )}

                {!hasAnyScopeOrFilter && (
                    <UnlinkedMergeRequests mergeRequests={unlinkedMergeRequests} projectKey={project.key} />
                )}

                {/* Dev Links Table */}
                {devLinks.length === 0 && hasAnyScopeOrFilter ? (
                    <EmptyState
                        variant="filters"
                        title={t('common.noResults')}
                        description={t('projects.developmentPage.noMatchesDesc')}
                        actionLabel={t('agile.board.clearFilters')}
                        onAction={clearAllFilters}
                    />
                ) : devLinks.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('projects.developmentPage.emptyTitle')}
                        description={t('projects.developmentPage.emptyDesc', { key: project.key })}
                        actionLabel={t('projects.developmentPage.configureIntegrations')}
                        actionHref={integrationsHref}
                    />
                ) : (
                    <Card className="overflow-hidden">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('projects.developmentPage.activity')}</th>
                                        <th className="px-4 py-2.5">{t('projects.developmentPage.repository')}</th>
                                        <th className="px-4 py-2.5">{t('projects.developmentPage.status')}</th>
                                        <th className="px-4 py-2.5">{t('projects.developmentPage.issueKey')}</th>
                                        <th className="px-4 py-2.5">{t('projects.developmentPage.updatedAt')}</th>
                                        <th className="px-4 py-2.5 text-right">{t('common.actions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {devLinks.map((link) => (
                                        <tr
                                            key={link.id}
                                            data-testid={`dev-link-row-${link.id}`}
                                            className="hover:bg-[var(--bg-surface)]"
                                        >
                                            <td className="px-4 py-2.5">
                                                <div className="flex min-w-0 items-start gap-2.5">
                                                    <span className="mt-0.5 shrink-0">
                                                        <KindIcon kind={link.kind} />
                                                    </span>
                                                    <div className="min-w-0 space-y-1">
                                                        <p className="truncate font-medium text-[var(--text-primary)] max-w-md 2xl:max-w-3xl">
                                                            {link.title}
                                                        </p>
                                                        <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--text-muted)]">
                                                            {link.branch_name && (
                                                                <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                                                                    {link.branch_name}
                                                                </span>
                                                            )}
                                                            {link.author_name && <span>{link.author_name}</span>}
                                                        </div>
                                                    </div>
                                                </div>
                                            </td>
                                            <td className="px-4 py-2.5 font-mono text-xs text-[var(--text-secondary)]">
                                                <span className="block max-w-[200px] 2xl:max-w-[320px] truncate">
                                                    {link.repo_name}
                                                </span>
                                            </td>
                                            <td className="px-4 py-2.5">
                                                <Badge variant={statusVariant(link.status)} className="text-[11px]">
                                                    {link.status}
                                                </Badge>
                                            </td>
                                            <td className="px-4 py-2.5 text-xs">
                                                <Link
                                                    href={`/browse/${link.issue_key}`}
                                                    className="inline-flex min-w-0 items-center gap-1.5 hover:underline"
                                                >
                                                    <span className="shrink-0 rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--accent-fg)]">
                                                        {link.issue_key}
                                                    </span>
                                                    {link.issue_summary && (
                                                        <span className="max-w-[200px] 2xl:max-w-[420px] truncate text-[var(--text-secondary)]">
                                                            {link.issue_summary}
                                                        </span>
                                                    )}
                                                </Link>
                                            </td>
                                            <td className="whitespace-nowrap px-4 py-2.5 text-xs text-[var(--text-muted)] tabular-nums">
                                                {new Date(link.occurred_at).toLocaleString(locale)}
                                            </td>
                                            <td className="whitespace-nowrap px-4 py-2.5 text-right text-xs">
                                                <div className="inline-flex items-center justify-end gap-2">
                                                    {!issueKey && (
                                                        <Link
                                                            href={developmentUrl(
                                                                project.id,
                                                                'deployments',
                                                                link.issue_key,
                                                            )}
                                                            className="font-medium text-[var(--text-secondary)] hover:text-[var(--accent-fg)] hover:underline"
                                                        >
                                                            {t('enterpriseIntegrations.sidebar.deployments')}
                                                        </Link>
                                                    )}
                                                    {externalDevelopmentUrl(link.url) && (
                                                        <a
                                                            href={externalDevelopmentUrl(link.url)}
                                                            target="_blank"
                                                            rel="noreferrer"
                                                            className="inline-flex items-center gap-1 font-medium text-[var(--accent-fg)] hover:underline"
                                                        >
                                                            <span>{t('projects.developmentPage.openExternal')}</span>
                                                            <ExternalLink className="h-3.5 w-3.5" />
                                                        </a>
                                                    )}
                                                </div>
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    </Card>
                )}

                {/* Connected Repositories */}
                {repoMappings.length > 0 && (
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="flex items-center gap-2 text-sm font-semibold">
                                <FolderGit2 className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>
                                    {t('projects.developmentPage.repoMappings')} ({repoMappings.length})
                                </span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                                {repoMappings.map((repo) =>
                                    externalDevelopmentUrl(repo.web_url) ? (
                                        <a
                                            key={repo.id}
                                            href={externalDevelopmentUrl(repo.web_url)}
                                            target="_blank"
                                            rel="noreferrer"
                                            className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 text-xs transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]/40"
                                        >
                                            <div className="min-w-0 space-y-0.5">
                                                <p className="truncate font-mono font-semibold text-[var(--text-primary)]">
                                                    {repo.path_with_namespace}
                                                </p>
                                                <p className="text-[11px] text-[var(--text-muted)]">
                                                    {repo.instance_name ? `${repo.instance_name} · ` : ''}
                                                    {t('projects.developmentPage.branch')}: {repo.default_branch}
                                                </p>
                                            </div>
                                            <ExternalLink className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                        </a>
                                    ) : (
                                        <div
                                            key={repo.id}
                                            className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 text-xs"
                                        >
                                            <div className="min-w-0 space-y-0.5">
                                                <p className="truncate font-mono font-semibold text-[var(--text-primary)]">
                                                    {repo.path_with_namespace}
                                                </p>
                                                <p className="text-[11px] text-[var(--text-muted)]">
                                                    {repo.instance_name ? `${repo.instance_name} · ` : ''}
                                                    {t('projects.developmentPage.branch')}: {repo.default_branch}
                                                </p>
                                            </div>
                                        </div>
                                    ),
                                )}
                            </div>
                        </CardContent>
                    </Card>
                )}
            </div>
        </ProjectLayout>
    );
}
