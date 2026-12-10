import { Activity, ExternalLink, GitBranch, GitCommit, GitPullRequest } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import type { IssueDevLinkDto } from '@/types/m4';

function statusBadgeVariant(status: string): 'success' | 'danger' | 'default' | 'outline' {
    const s = status.toLowerCase();
    if (s === 'merged' || s === 'success' || s === 'passed' || s === 'active') return 'success';
    if (s === 'failure' || s === 'failed' || s === 'error' || s === 'closed' || s === 'deleted') return 'danger';
    return 'default';
}

export function DevPanel({ links, compact = false }: { links: IssueDevLinkDto[]; compact?: boolean }) {
    const { t } = useTranslation();

    const branches = links.filter((l) => l.kind === 'branch');
    const commits = links.filter((l) => l.kind === 'commit');
    const prs = links.filter((l) => l.kind === 'pull_request');
    const ciRuns = links.filter((l) => l.kind === 'ci_run');

    return (
        <div className="space-y-3" data-testid="dev-panel">
            <div className="flex items-center justify-between">
                <span className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                    <GitBranch className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                    <span>{t('m4.devPanel.title')}</span>
                </span>
                <Badge variant="outline" className="text-[10px]">
                    {links.length}
                </Badge>
            </div>

            {links.length === 0 ? (
                <p className="text-xs text-[var(--text-muted)]">{t('m4.devPanel.empty')}</p>
            ) : (
                <div className="space-y-2.5 text-xs">
                    {prs.length > 0 && (
                        <div className="space-y-1">
                            <span className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('m4.devPanel.pullRequests')} ({prs.length})
                            </span>
                            {prs.slice(0, compact ? 2 : 8).map((pr) => (
                                <a
                                    key={pr.id}
                                    href={pr.url || '#'}
                                    target="_blank"
                                    rel="noreferrer"
                                    className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]"
                                >
                                    <span className="flex min-w-0 items-center gap-1.5">
                                        <GitPullRequest className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                        <span className="truncate font-medium text-[var(--text-primary)]">
                                            {pr.title}
                                        </span>
                                    </span>
                                    <span className="flex shrink-0 items-center gap-1.5">
                                        <Badge variant={statusBadgeVariant(pr.status)} className="text-[10px]">
                                            {pr.status}
                                        </Badge>
                                        <ExternalLink className="h-3 w-3 text-[var(--text-muted)]" />
                                    </span>
                                </a>
                            ))}
                        </div>
                    )}

                    {branches.length > 0 && (
                        <div className="space-y-1">
                            <span className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('m4.devPanel.branches')} ({branches.length})
                            </span>
                            {branches.slice(0, compact ? 2 : 6).map((b) => (
                                <a
                                    key={b.id}
                                    href={b.url || '#'}
                                    target="_blank"
                                    rel="noreferrer"
                                    className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]"
                                >
                                    <span className="flex min-w-0 items-center gap-1.5">
                                        <GitBranch className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                        <span className="truncate font-mono text-[11px]">{b.title}</span>
                                    </span>
                                    <Badge variant="outline" className="text-[10px]">
                                        {b.status}
                                    </Badge>
                                </a>
                            ))}
                        </div>
                    )}

                    {commits.length > 0 && !compact && (
                        <div className="space-y-1">
                            <span className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('m4.devPanel.commits')} ({commits.length})
                            </span>
                            {commits.slice(0, 6).map((c) => (
                                <a
                                    key={c.id}
                                    href={c.url || '#'}
                                    target="_blank"
                                    rel="noreferrer"
                                    className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]"
                                >
                                    <span className="flex min-w-0 items-center gap-1.5">
                                        <GitCommit className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                        <span className="truncate">{c.title}</span>
                                    </span>
                                    <span className="shrink-0 font-mono text-[10px] text-[var(--text-muted)]">
                                        {c.external_id.slice(0, 7)}
                                    </span>
                                </a>
                            ))}
                        </div>
                    )}

                    {ciRuns.length > 0 && (
                        <div className="space-y-1">
                            <span className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('m4.devPanel.ciStatus')} ({ciRuns.length})
                            </span>
                            {ciRuns.slice(0, compact ? 2 : 5).map((ci) => (
                                <a
                                    key={ci.id}
                                    href={ci.url || '#'}
                                    target="_blank"
                                    rel="noreferrer"
                                    className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]"
                                >
                                    <span className="flex min-w-0 items-center gap-1.5">
                                        <Activity className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                        <span className="truncate">{ci.title}</span>
                                    </span>
                                    <Badge variant={statusBadgeVariant(ci.status)} className="text-[10px]">
                                        {ci.status}
                                    </Badge>
                                </a>
                            ))}
                        </div>
                    )}
                </div>
            )}
        </div>
    );
}
