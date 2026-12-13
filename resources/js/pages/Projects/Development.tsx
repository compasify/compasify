import { Head, Link, router } from '@inertiajs/react';
import { Activity, ExternalLink, FolderGit2, GitBranch, GitCommit, GitPullRequest, Search } from 'lucide-react';
import { useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { developmentUrl, externalDevelopmentUrl } from '@/components/issues/development-links';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { DevLinkKind, IssueDevLinkDto } from '@/types/automation';
import type { GitLabRepoMappingDto } from '@/types/enterprise-integrations';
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
    if (kind === 'commit') return <GitCommit className="h-4 w-4 text-[#904EE2]" />;
    if (kind === 'pull_request') return <GitPullRequest className="h-4 w-4 text-[#1F845A]" />;
    return <Activity className="h-4 w-4 text-[#E56910]" />;
}

export default function ProjectDevelopment({
    project,
    devLinks = [],
    counts = { branches: 0, commits: 0, pull_requests: 0, ci_runs: 0 },
    repoMappings = [],
    searchQuery = '',
    kindFilter = 'all',
    issueKey,
}: {
    project: Project;
    devLinks?: ProjectDevLinkItem[];
    counts?: DevCounts;
    repoMappings?: GitLabRepoMappingDto[];
    searchQuery?: string;
    kindFilter?: KindFilter;
    issueKey?: string | null;
}) {
    const { t } = useTranslation();
    const [q, setQ] = useState(searchQuery);

    const navigateFilter = (nextKind: KindFilter, nextQuery: string) => {
        const params: Record<string, string> = {};
        if (issueKey) params.issue = issueKey;
        if (nextKind !== 'all') params.kind = nextKind;
        if (nextQuery.trim()) params.q = nextQuery.trim();
        router.get(`/projects/${project.id}/development`, params, {
            preserveState: true,
            replace: true,
        });
    };

    const submitSearch = (e: React.FormEvent) => {
        e.preventDefault();
        navigateFilter(kindFilter, q);
    };

    const total = counts.branches + counts.commits + counts.pull_requests + counts.ci_runs;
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
            <div className="space-y-6" data-testid="project-development-page">
                {issueKey && (
                    <div className="flex flex-wrap items-center gap-3 text-xs">
                        <Link
                            href={`/browse/${issueKey}`}
                            className="font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                        >
                            {issueKey}
                        </Link>
                        <Link href={developmentUrl(project.id, 'development')} className="hover:underline">
                            {t('projects.developmentPage.filterAll')}
                        </Link>
                        <Link
                            href={developmentUrl(project.id, 'deployments', issueKey)}
                            className="text-[var(--accent-fg)] hover:underline"
                        >
                            {t('enterpriseIntegrations.sidebar.deployments')}
                        </Link>
                    </div>
                )}
                <div className="flex flex-wrap items-center gap-1.5">
                    <form onSubmit={submitSearch} className="flex max-w-full items-center gap-1.5">
                        <div className="relative">
                            <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                            <Input
                                value={q}
                                onChange={(e) => setQ(e.target.value)}
                                placeholder={t('projects.developmentPage.searchPlaceholder')}
                                type="search"
                                aria-label={t('projects.developmentPage.searchPlaceholder')}
                                className="h-8 w-48 max-w-full pl-7 text-[13px]"
                                data-testid="development-search-input"
                            />
                        </div>
                        <Button type="submit" size="sm" variant="outline" className="h-8 text-xs">
                            {t('common.search')}
                        </Button>
                    </form>
                    {filters.map((f) => (
                        <Button
                            key={f.key}
                            type="button"
                            size="sm"
                            variant={kindFilter === f.key ? 'default' : 'outline'}
                            onClick={() => navigateFilter(f.key, q)}
                            data-testid={`development-filter-${f.key}`}
                            className="h-8 gap-1.5 text-xs"
                        >
                            <span>{f.label}</span>
                            <Badge variant={kindFilter === f.key ? 'outline' : 'default'} className="text-[10px]">
                                {f.count}
                            </Badge>
                        </Button>
                    ))}
                </div>

                {/* Dev Links List */}
                {devLinks.length === 0 && (issueKey || searchQuery || kindFilter !== 'all') ? (
                    <p role="status">{t('common.noResults')}</p>
                ) : devLinks.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('projects.developmentPage.emptyTitle')}
                        description={t('projects.developmentPage.emptyDesc', { key: project.key })}
                    />
                ) : (
                    <Card className="overflow-hidden">
                        <div className="divide-y divide-[var(--border-subtle)]">
                            {devLinks.map((link) => (
                                <div
                                    key={link.id}
                                    data-testid={`dev-link-row-${link.id}`}
                                    className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-xs hover:bg-[var(--bg-surface)]"
                                >
                                    <div className="flex min-w-0 items-start gap-2.5">
                                        <span className="mt-0.5 shrink-0">
                                            <KindIcon kind={link.kind} />
                                        </span>
                                        <div className="min-w-0 space-y-1">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="font-semibold text-[var(--text-primary)]">
                                                    {link.title}
                                                </span>
                                                <Badge variant={statusVariant(link.status)} className="text-[10px]">
                                                    {link.status}
                                                </Badge>
                                            </div>
                                            <div className="flex flex-wrap items-center gap-2 text-[11px] text-[var(--text-muted)]">
                                                <span className="font-mono">{link.repo_name}</span>
                                                {link.branch_name && (
                                                    <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px]">
                                                        {link.branch_name}
                                                    </span>
                                                )}
                                                {link.author_name && <span>· {link.author_name}</span>}
                                                <span>· {new Date(link.occurred_at).toLocaleString()}</span>
                                            </div>
                                        </div>
                                    </div>

                                    <div className="flex shrink-0 items-center gap-2">
                                        <Link
                                            href={`/browse/${link.issue_key}`}
                                            className="rounded bg-[var(--accent-subtle)] px-2 py-0.5 font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                                        >
                                            {link.issue_key}
                                        </Link>
                                        {!issueKey && (
                                            <Link
                                                href={developmentUrl(project.id, 'deployments', link.issue_key)}
                                                className="text-[var(--accent-fg)] hover:underline"
                                            >
                                                {t('enterpriseIntegrations.sidebar.deployments')}
                                            </Link>
                                        )}
                                        {externalDevelopmentUrl(link.url) && (
                                            <a
                                                href={externalDevelopmentUrl(link.url)}
                                                target="_blank"
                                                rel="noreferrer"
                                                className="inline-flex items-center gap-1 text-[var(--accent-fg)] hover:underline"
                                            >
                                                <span>{t('projects.developmentPage.openExternal')}</span>
                                                <ExternalLink className="h-3.5 w-3.5" />
                                            </a>
                                        )}
                                    </div>
                                </div>
                            ))}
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
                                            className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 text-xs hover:border-[var(--accent-primary)]"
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
