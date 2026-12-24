import { Head, Link } from '@inertiajs/react';
import { Activity, AlertTriangle, ExternalLink, GitCommit, Rocket, Server } from 'lucide-react';
import { EmptyState } from '@/components/empty/EmptyState';
import { developmentUrl, externalDevelopmentUrl } from '@/components/issues/development-links';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { AlertIncidentDto, DevDeploymentDto, DevPipelineDto } from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';

interface EnvironmentItem {
    name?: string;
    environment_name?: string;
    status?: string;
    latest_status?: string;
    web_url?: string | null;
    external_url?: string | null;
    occurred_at?: string | null;
    last_deployed_at?: string | null;
}

function statusVariant(status: string): 'success' | 'danger' | 'warning' | 'default' {
    const s = status.toLowerCase();
    if (s === 'success' || s === 'passed' || s === 'resolved' || s === 'available') return 'success';
    if (s === 'failed' || s === 'failure' || s === 'firing' || s === 'canceled') return 'danger';
    if (s === 'running' || s === 'pending' || s === 'created') return 'warning';
    return 'default';
}

function TrackedIssue({ issueKey }: { issueKey?: string | null }) {
    if (!issueKey) return null;
    return (
        <Link
            href={`/browse/${issueKey}`}
            className="rounded bg-[var(--accent-subtle)] px-2 py-0.5 font-mono font-semibold text-[var(--accent-fg)] hover:underline"
        >
            {issueKey}
        </Link>
    );
}

export default function ProjectDeployments({
    project,
    environments = [],
    pipelines: allPipelines = [],
    deployments: allDeployments = [],
    alertIncidents: allIncidents = [],
    issueKey,
    issueKeys = {},
}: {
    project: Project;
    environments?: Array<string | EnvironmentItem>;
    pipelines?: DevPipelineDto[];
    deployments?: DevDeploymentDto[];
    alertIncidents?: AlertIncidentDto[];
    issueKey?: string | null;
    issueKeys?: Record<number, string>;
}) {
    const { t, locale } = useTranslation();

    const search = useProjectSearch();
    const allEnvs: EnvironmentItem[] = environments.map((env) => (typeof env === 'string' ? { name: env } : env));
    const envStatus = (env: EnvironmentItem) => env.latest_status ?? env.status ?? 'available';
    const statuses = new Set([
        ...allEnvs.map(envStatus),
        ...allDeployments.map((d) => d.status),
        ...allPipelines.map((p) => p.status),
        ...allIncidents.map((i) => i.status),
    ]);
    const normalizedEnvs = allEnvs.filter(
        (env) => search.includes(envStatus(env)) && search.matches(env.name, env.environment_name, envStatus(env)),
    );
    const deployments = allDeployments.filter(
        (d) =>
            search.includes(d.status) &&
            search.matches(
                d.environment_name,
                d.status,
                d.repo_name,
                d.git_ref,
                d.commit_sha,
                issueKeys[d.issue_id ?? 0],
            ),
    );
    const pipelines = allPipelines.filter(
        (p) =>
            search.includes(p.status) &&
            search.matches(
                p.status,
                p.external_id,
                p.repo_name,
                p.git_ref,
                p.provider,
                p.commit_sha,
                issueKeys[p.issue_id ?? 0],
            ),
    );
    const alertIncidents = allIncidents.filter(
        (i) => search.includes(i.status) && search.matches(i.status, i.provider, i.severity, i.title, i.issue_key),
    );
    const filtering = Boolean(search.controls.query.trim() || search.controls.selected.length);

    return (
        <ProjectLayout project={project} activeTab="deployments" tabs>
            <Head title={`${project.key} · ${t('enterpriseIntegrations.sidebar.deployments')}`} />
            <div className="space-y-6" data-testid="project-deployments-page">
                {issueKey && (
                    <div className="flex flex-wrap items-center gap-3 text-xs">
                        <TrackedIssue issueKey={issueKey} />
                        <Link href={developmentUrl(project.id, 'deployments')} className="hover:underline">
                            {t('projects.developmentPage.filterAll')}
                        </Link>
                        <Link
                            href={developmentUrl(project.id, 'development', issueKey)}
                            className="text-[var(--accent-fg)] hover:underline"
                        >
                            {t('projects.views.development')}
                        </Link>
                    </div>
                )}
                {statuses.size > 0 && (
                    <ProjectSearch
                        {...search.controls}
                        options={Object.fromEntries([...statuses].sort().map((status) => [status, status]))}
                        empty={
                            !normalizedEnvs.length && !deployments.length && !pipelines.length && !alertIncidents.length
                        }
                    />
                )}
                {/* Environments */}
                <Card hidden={filtering && !normalizedEnvs.length}>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Server className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>
                                {t('enterpriseIntegrations.gitlab.environmentsTitle')} ({normalizedEnvs.length})
                            </span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        {normalizedEnvs.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('enterpriseIntegrations.gitlab.noEnvironments')}
                            </p>
                        ) : (
                            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                                {normalizedEnvs.map((env, idx) => {
                                    const envName = env.name ?? env.environment_name ?? `env-${idx}`;
                                    const st = env.latest_status ?? env.status ?? 'available';
                                    const url = externalDevelopmentUrl(env.web_url ?? env.external_url);
                                    return (
                                        <div
                                            key={`${envName}-${idx}`}
                                            className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 space-y-1.5"
                                        >
                                            <div className="flex items-center justify-between gap-2">
                                                <span className="font-semibold text-sm text-[var(--text-primary)]">
                                                    {envName}
                                                </span>
                                                <Badge variant={statusVariant(st)} className="text-[10px]">
                                                    {st}
                                                </Badge>
                                            </div>
                                            {url && (
                                                <a
                                                    href={url}
                                                    target="_blank"
                                                    rel="noreferrer"
                                                    className="inline-flex items-center gap-1 text-xs text-[var(--accent-fg)] hover:underline"
                                                >
                                                    <span className="truncate max-w-[200px]">{url}</span>
                                                    <ExternalLink className="h-3 w-3 shrink-0" />
                                                </a>
                                            )}
                                        </div>
                                    );
                                })}
                            </div>
                        )}
                    </CardContent>
                </Card>

                {/* Deployments */}
                <Card hidden={filtering && !deployments.length}>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Rocket className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>
                                {t('enterpriseIntegrations.gitlab.deploymentsTitle')} ({deployments.length})
                            </span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        {deployments.length === 0 ? (
                            <EmptyState
                                variant="generic"
                                title={t('enterpriseIntegrations.gitlab.deploymentsTitle')}
                                description={t('enterpriseIntegrations.gitlab.noDeployments')}
                            />
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)] text-xs">
                                {deployments.map((dep) => (
                                    <div
                                        key={dep.id}
                                        className="flex flex-wrap items-center justify-between gap-3 py-2.5"
                                        data-testid={`deployment-row-${dep.id}`}
                                    >
                                        <div className="min-w-0 space-y-0.5">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <Badge variant="outline" className="text-[10px] uppercase">
                                                    {dep.environment_name}
                                                </Badge>
                                                <Badge variant={statusVariant(dep.status)} className="text-[10px]">
                                                    {dep.status}
                                                </Badge>
                                                <span className="font-medium text-[var(--text-primary)]">
                                                    {dep.repo_name}
                                                </span>
                                                <span className="font-mono text-[11px] text-[var(--text-muted)]">
                                                    {dep.git_ref}
                                                </span>
                                                {dep.commit_sha && (
                                                    <span className="inline-flex items-center gap-0.5 font-mono text-[11px] text-[var(--text-muted)]">
                                                        <GitCommit className="h-3 w-3" />
                                                        {dep.commit_sha.slice(0, 7)}
                                                    </span>
                                                )}
                                                <TrackedIssue issueKey={issueKeys[dep.issue_id ?? 0]} />
                                            </div>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {dep.provider}
                                                {dep.actor_name ? ` · ${dep.actor_name}` : ''} ·{' '}
                                                {new Date(dep.occurred_at).toLocaleString(locale)}
                                            </p>
                                        </div>
                                        {externalDevelopmentUrl(dep.web_url) && (
                                            <a
                                                href={externalDevelopmentUrl(dep.web_url)}
                                                target="_blank"
                                                rel="noreferrer"
                                                className="text-[var(--accent-fg)] hover:underline inline-flex items-center gap-1"
                                            >
                                                <span>{t('integrations.slots.openExternal')}</span>
                                                <ExternalLink className="h-3 w-3" />
                                            </a>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>

                {/* Pipelines */}
                <Card hidden={filtering && !pipelines.length}>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Activity className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>
                                {t('enterpriseIntegrations.gitlab.pipelinesTitle')} ({pipelines.length})
                            </span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        {pipelines.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('enterpriseIntegrations.gitlab.noPipelines')}
                            </p>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)] text-xs">
                                {pipelines.map((pl) => (
                                    <div
                                        key={pl.id}
                                        className="flex flex-wrap items-center justify-between gap-3 py-2.5"
                                        data-testid={`pipeline-row-${pl.id}`}
                                    >
                                        <div className="min-w-0 space-y-0.5">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <Badge variant={statusVariant(pl.status)} className="text-[10px]">
                                                    {pl.status}
                                                </Badge>
                                                <span className="font-mono font-semibold text-[var(--text-primary)]">
                                                    #{pl.external_id}
                                                </span>
                                                <span>{pl.repo_name}</span>
                                                <span className="font-mono text-[11px] text-[var(--text-muted)]">
                                                    {pl.git_ref}
                                                </span>
                                                <TrackedIssue issueKey={issueKeys[pl.issue_id ?? 0]} />
                                            </div>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {pl.provider}
                                                {pl.duration_secs !== null ? ` · ${pl.duration_secs}s` : ''} ·{' '}
                                                {new Date(pl.occurred_at).toLocaleString(locale)}
                                            </p>
                                        </div>
                                        {externalDevelopmentUrl(pl.web_url) && (
                                            <a
                                                href={externalDevelopmentUrl(pl.web_url)}
                                                target="_blank"
                                                rel="noreferrer"
                                                className="text-[var(--accent-fg)] hover:underline inline-flex items-center gap-1"
                                            >
                                                <span>{t('integrations.slots.openExternal')}</span>
                                                <ExternalLink className="h-3 w-3" />
                                            </a>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>

                {/* Alert Incidents */}
                <Card hidden={filtering && !alertIncidents.length}>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <AlertTriangle className="h-4 w-4 text-[var(--warning-fg)]" />
                            <span>
                                {t('enterpriseIntegrations.ciAlerts.incidentsTitle')} ({alertIncidents.length})
                            </span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        {alertIncidents.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('enterpriseIntegrations.ciAlerts.noIncidents')}
                            </p>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)] text-xs">
                                {alertIncidents.map((inc) => (
                                    <div
                                        key={inc.id}
                                        className="flex flex-wrap items-center justify-between gap-3 py-2.5"
                                    >
                                        <div className="min-w-0 space-y-0.5">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <Badge
                                                    variant={inc.status === 'resolved' ? 'success' : 'danger'}
                                                    className="text-[10px] uppercase"
                                                >
                                                    {inc.status}
                                                </Badge>
                                                <Badge variant="outline" className="text-[10px]">
                                                    {inc.provider} · {inc.severity}
                                                </Badge>
                                                <span className="font-semibold text-[var(--text-primary)]">
                                                    {inc.title}
                                                </span>
                                            </div>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('enterpriseIntegrations.ciAlerts.occurrences', {
                                                    count: inc.occurrence_count,
                                                })}{' '}
                                                · {new Date(inc.last_seen_at).toLocaleString(locale)}
                                            </p>
                                        </div>
                                        <div className="flex items-center gap-2">
                                            <TrackedIssue issueKey={inc.issue_key} />
                                            {externalDevelopmentUrl(inc.external_url) && (
                                                <a
                                                    href={externalDevelopmentUrl(inc.external_url)}
                                                    target="_blank"
                                                    rel="noreferrer"
                                                    className="text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                                >
                                                    <ExternalLink className="h-3.5 w-3.5" />
                                                </a>
                                            )}
                                        </div>
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            </div>
        </ProjectLayout>
    );
}
