import { Link, router } from '@inertiajs/react';
import { Activity, Blocks, CheckCircle2, ExternalLink, MessageSquare, Plus, Puzzle, Sparkles, Zap } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { AUTOMATION_TEMPLATES } from '@/lib/automationTemplates';
import type { ChatConnectionDto, ChatProjectChannelDto } from '@/types/enterprise-integrations';
import type {
    Project,
    ProjectAutomationRuleSummaryDto,
    ProjectAutomationRunSummaryDto,
    ProjectInstalledAppDto,
} from '@/types/org';

type AutomationSettingsTab = 'flows' | 'audit' | 'templates';

function getInitialAutomationTab(): AutomationSettingsTab {
    if (typeof window === 'undefined') return 'flows';
    const raw = new URLSearchParams(window.location.search).get('tab');
    return raw === 'audit' || raw === 'templates' ? raw : 'flows';
}

export function AutomationSettingsSection({
    project,
    rules,
    recentRuns,
    canAdminister,
}: {
    project: Project;
    rules: ProjectAutomationRuleSummaryDto[];
    recentRuns: ProjectAutomationRunSummaryDto[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();
    const [tab, setTab] = useState<AutomationSettingsTab>(getInitialAutomationTab);

    const selectTab = (next: AutomationSettingsTab) => {
        setTab(next);
        if (typeof window !== 'undefined') {
            const url = new URL(window.location.href);
            url.searchParams.set('tab', next);
            window.history.replaceState(window.history.state, '', url.toString());
        }
    };

    const toggleRule = (rule: ProjectAutomationRuleSummaryDto, enabled: boolean) => {
        if (!canAdminister) return;
        router.patch(
            `/projects/${project.id}/automation/${rule.id}`,
            { is_enabled: enabled },
            { preserveScroll: true },
        );
    };

    const runStatusVariant = (status: string) => {
        const lower = status.toLowerCase();
        if (lower.includes('success') || lower.includes('complete')) return 'success' as const;
        if (lower.includes('fail') || lower.includes('error')) return 'danger' as const;
        return 'outline' as const;
    };

    return (
        <div className="space-y-5" data-testid="project-automation-section">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="inline-flex rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-1">
                    {(['flows', 'audit', 'templates'] as const).map((key) => (
                        <button
                            key={key}
                            type="button"
                            onClick={() => selectTab(key)}
                            className={`cursor-pointer rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
                                tab === key
                                    ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            {t(`projects.automation.tabs.${key}` as never)}
                            {key === 'flows' && rules.length > 0 && (
                                <span className="ml-1.5 rounded bg-[var(--bg-subtle)] px-1 text-[10px]">
                                    {rules.length}
                                </span>
                            )}
                        </button>
                    ))}
                </div>

                <div className="flex items-center gap-2">
                    <Button variant="outline" size="sm" asChild>
                        <Link href={`/projects/${project.id}/automation`} className="gap-1.5">
                            <span>{t('projects.automation.openFullPage')}</span>
                            <ExternalLink className="size-3.5" />
                        </Link>
                    </Button>
                    {canAdminister && (
                        <Button size="sm" asChild>
                            <Link href={`/projects/${project.id}/automation/builder`} className="gap-1.5">
                                <Plus className="size-3.5" />
                                <span>{t('projects.automation.createFlow')}</span>
                            </Link>
                        </Button>
                    )}
                </div>
            </div>

            {tab === 'flows' && (
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Zap className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.automation.flowsTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('projects.automation.flowsSubtitle')}</CardDescription>
                    </CardHeader>
                    <CardContent>
                        {rules.length === 0 ? (
                            <div className="space-y-3 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] py-10 text-center">
                                <p className="text-sm text-[var(--text-muted)]">
                                    {t('projects.automation.emptyFlows')}
                                </p>
                                <div className="flex justify-center gap-2">
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        onClick={() => selectTab('templates')}
                                    >
                                        {t('projects.automation.browseTemplates')}
                                    </Button>
                                    {canAdminister && (
                                        <Button size="sm" asChild>
                                            <Link href={`/projects/${project.id}/automation/builder`}>
                                                {t('projects.automation.createFlow')}
                                            </Link>
                                        </Button>
                                    )}
                                </div>
                            </div>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-subtle)]">
                                {rules.map((rule) => (
                                    <div
                                        key={rule.id}
                                        className="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
                                    >
                                        <div className="min-w-0 flex-1">
                                            <div className="flex items-center gap-2">
                                                <Link
                                                    href={`/projects/${project.id}/automation/${rule.id}/edit`}
                                                    className="truncate text-sm font-medium text-[var(--text-primary)] hover:text-[var(--accent-fg)]"
                                                >
                                                    {rule.name}
                                                </Link>
                                                <Badge variant="outline" className="font-mono text-[10px]">
                                                    {rule.trigger_type}
                                                </Badge>
                                            </div>
                                            {rule.description && (
                                                <p className="mt-0.5 truncate text-xs text-[var(--text-muted)]">
                                                    {rule.description}
                                                </p>
                                            )}
                                        </div>
                                        <div className="flex items-center gap-3">
                                            <Switch
                                                checked={rule.is_enabled}
                                                disabled={!canAdminister}
                                                onCheckedChange={(val) => toggleRule(rule, val)}
                                                aria-label={rule.name}
                                            />
                                            <Button variant="ghost" size="sm" asChild>
                                                <Link href={`/projects/${project.id}/automation/${rule.id}/edit`}>
                                                    {t('common.edit')}
                                                </Link>
                                            </Button>
                                        </div>
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            )}

            {tab === 'audit' && (
                <Card>
                    <CardHeader className="flex flex-row items-center justify-between gap-4">
                        <div className="space-y-1">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Activity className="size-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.automation.auditTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('projects.automation.auditSubtitle')}</CardDescription>
                        </div>
                        <Button variant="outline" size="sm" asChild>
                            <Link href={`/projects/${project.id}/automation/audit-log`} className="gap-1.5">
                                <span>{t('projects.automation.fullAuditLink')}</span>
                                <ExternalLink className="size-3.5" />
                            </Link>
                        </Button>
                    </CardHeader>
                    <CardContent>
                        {recentRuns.length === 0 ? (
                            <p className="rounded-lg border border-dashed border-[var(--border-default)] py-8 text-center text-sm text-[var(--text-muted)]">
                                {t('projects.automation.emptyAudit')}
                            </p>
                        ) : (
                            <div className="overflow-x-auto rounded-lg border border-[var(--border-subtle)]">
                                <table className="w-full text-left text-xs">
                                    <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        <tr>
                                            <th className="px-3.5 py-2.5">{t('projects.automation.flowCol')}</th>
                                            <th className="px-3.5 py-2.5">{t('projects.emailAudit.statusCol')}</th>
                                            <th className="px-3.5 py-2.5">{t('projects.automation.durationCol')}</th>
                                            <th className="px-3.5 py-2.5">{t('projects.emailAudit.dateCol')}</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[var(--border-subtle)]">
                                        {recentRuns.map((run) => (
                                            <tr key={run.id}>
                                                <td className="px-3.5 py-2.5 font-medium text-[var(--text-primary)]">
                                                    {run.rule_name}
                                                </td>
                                                <td className="px-3.5 py-2.5">
                                                    <Badge variant={runStatusVariant(run.status)}>{run.status}</Badge>
                                                </td>
                                                <td className="px-3.5 py-2.5 text-[var(--text-muted)]">
                                                    {run.duration_ms != null ? `${run.duration_ms} ms` : '—'}
                                                </td>
                                                <td className="px-3.5 py-2.5 text-[var(--text-muted)]">
                                                    {new Date(run.started_at).toLocaleString()}
                                                </td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>
                        )}
                    </CardContent>
                </Card>
            )}

            {tab === 'templates' && (
                <div className="grid gap-4 md:grid-cols-3" data-testid="automation-templates-grid">
                    {AUTOMATION_TEMPLATES.map((tpl) => (
                        <Card
                            key={tpl.id}
                            className="flex flex-col justify-between"
                            data-testid={`automation-tpl-${tpl.id}`}
                        >
                            <CardHeader>
                                <div className="flex items-center justify-between gap-2">
                                    {tpl.category === 'manual' ? (
                                        <Zap className="size-4 text-amber-500" />
                                    ) : (
                                        <Sparkles className="size-4 text-[var(--accent-fg)]" />
                                    )}
                                    <Badge
                                        variant={tpl.category === 'manual' ? 'primary' : 'outline'}
                                        className="font-mono text-[10px]"
                                    >
                                        {tpl.triggerType}
                                    </Badge>
                                </div>
                                <CardTitle className="pt-1 text-sm">{t(tpl.titleKey)}</CardTitle>
                                <CardDescription className="text-xs">{t(tpl.descKey)}</CardDescription>
                            </CardHeader>
                            <CardContent>
                                <Button variant="outline" size="sm" className="w-full" asChild>
                                    <Link
                                        href={`/projects/${project.id}/automation/builder?template=${encodeURIComponent(tpl.id)}`}
                                        data-testid={`use-automation-tpl-${tpl.id}`}
                                    >
                                        {t('projects.automation.useTemplate')}
                                    </Link>
                                </Button>
                            </CardContent>
                        </Card>
                    ))}
                </div>
            )}
        </div>
    );
}

export function AppsSettingsSection({
    project,
    installedApps,
    chatConnections,
    chatProjectChannels,
    canAdminister,
    onGoToIntegrations,
}: {
    project: Project;
    installedApps: ProjectInstalledAppDto[];
    chatConnections: ChatConnectionDto[];
    chatProjectChannels: ChatProjectChannelDto[];
    canAdminister: boolean;
    onGoToIntegrations: () => void;
}) {
    const { t } = useTranslation();

    const slackConnections = chatConnections.filter((c) => c.platform?.toLowerCase().includes('slack'));
    const teamsConnections = chatConnections.filter((c) => c.platform?.toLowerCase().includes('teams'));
    const slackChannels = chatProjectChannels.filter((ch) =>
        slackConnections.some((c) => c.id === ch.chat_connection_id),
    );
    const teamsChannels = chatProjectChannels.filter((ch) =>
        teamsConnections.some((c) => c.id === ch.chat_connection_id),
    );

    return (
        <div className="space-y-6" data-testid="project-apps-section">
            {/* Built-in Messaging Apps (Jira: Slack & Microsoft Teams) */}
            <div className="grid gap-4 md:grid-cols-2">
                <Card>
                    <CardHeader>
                        <div className="flex items-center justify-between gap-2">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <MessageSquare className="size-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.apps.slackTitle')}</span>
                            </CardTitle>
                            <Badge variant={slackChannels.length > 0 ? 'success' : 'outline'}>
                                {slackChannels.length > 0
                                    ? t('projects.apps.connectedCount', { count: slackChannels.length })
                                    : t('projects.apps.notConnected')}
                            </Badge>
                        </div>
                        <CardDescription>{t('projects.apps.slackDesc')}</CardDescription>
                    </CardHeader>
                    <CardContent className="flex flex-wrap items-center justify-between gap-2">
                        <span className="text-xs text-[var(--text-muted)]">
                            {slackChannels.length > 0
                                ? slackChannels.map((c) => `#${c.channel_name}`).join(', ')
                                : t('projects.apps.connectViaIntegrations')}
                        </span>
                        <Button type="button" variant="outline" size="sm" onClick={onGoToIntegrations}>
                            {slackChannels.length > 0 ? t('projects.apps.manageChannels') : t('projects.apps.connect')}
                        </Button>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <div className="flex items-center justify-between gap-2">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <MessageSquare className="size-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.apps.teamsTitle')}</span>
                            </CardTitle>
                            <Badge variant={teamsChannels.length > 0 ? 'success' : 'outline'}>
                                {teamsChannels.length > 0
                                    ? t('projects.apps.connectedCount', { count: teamsChannels.length })
                                    : t('projects.apps.notConnected')}
                            </Badge>
                        </div>
                        <CardDescription>{t('projects.apps.teamsDesc')}</CardDescription>
                    </CardHeader>
                    <CardContent className="flex flex-wrap items-center justify-between gap-2">
                        <span className="text-xs text-[var(--text-muted)]">
                            {teamsChannels.length > 0
                                ? teamsChannels.map((c) => `#${c.channel_name}`).join(', ')
                                : t('projects.apps.connectViaIntegrations')}
                        </span>
                        <Button type="button" variant="outline" size="sm" onClick={onGoToIntegrations}>
                            {teamsChannels.length > 0 ? t('projects.apps.manageChannels') : t('projects.apps.connect')}
                        </Button>
                    </CardContent>
                </Card>
            </div>

            {/* Installed Extensions / Plugins */}
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
                    <div className="space-y-1">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Puzzle className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.apps.installedTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('projects.apps.installedSubtitle')}</CardDescription>
                    </div>
                    {canAdminister && (
                        <Button variant="outline" size="sm" asChild>
                            <Link href="/admin/integrations" className="gap-1.5">
                                <Blocks className="size-3.5" />
                                <span>{t('projects.apps.browseOrgApps')}</span>
                                <ExternalLink className="size-3.5" />
                            </Link>
                        </Button>
                    )}
                </CardHeader>
                <CardContent>
                    {installedApps.length === 0 ? (
                        <p className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] py-8 text-center text-sm text-[var(--text-muted)]">
                            {t('projects.apps.emptyInstalled')}
                        </p>
                    ) : (
                        <div className="grid gap-3 md:grid-cols-2">
                            {installedApps.map((app) => (
                                <div
                                    key={app.id}
                                    className="flex items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5"
                                >
                                    <div className="min-w-0 space-y-0.5">
                                        <div className="flex items-center gap-2">
                                            <span className="truncate text-sm font-medium text-[var(--text-primary)]">
                                                {app.display_name}
                                            </span>
                                            <Badge
                                                variant={app.enabled ? 'success' : 'outline'}
                                                className="text-[10px]"
                                            >
                                                {app.enabled ? (
                                                    <span className="inline-flex items-center gap-1">
                                                        <CheckCircle2 className="size-2.5" />
                                                        {t('common.active')}
                                                    </span>
                                                ) : (
                                                    t('common.disabled')
                                                )}
                                            </Badge>
                                        </div>
                                        <p className="text-[11px] capitalize text-[var(--text-muted)]">
                                            {app.category} ·{' '}
                                            {app.project_scoped
                                                ? t('projects.fields.scopeProject')
                                                : t('projects.fields.scopeAllSpaces')}
                                        </p>
                                    </div>
                                    <Button variant="outline" size="sm" asChild>
                                        <Link href={`/projects/${project.id}/apps/${app.plugin_id}`}>
                                            {t('projects.apps.openApp')}
                                        </Link>
                                    </Button>
                                </div>
                            ))}
                        </div>
                    )}
                </CardContent>
            </Card>
        </div>
    );
}
