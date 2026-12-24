import { Link, router } from '@inertiajs/react';
import { ExternalLink, MessageSquare, Plus, Puzzle, Sparkles, Zap } from 'lucide-react';
import { useState } from 'react';
import { isDocsTrigger } from '@/components/automation/DocsAutomationFields';
import {
    SettingsCard,
    SettingsEmpty,
    SettingsRow,
    SettingsRows,
    SettingsTable,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { type TranslationKey, useTranslation } from '@/i18n';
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

const TRIGGER_KEYS: Record<string, TranslationKey> = {
    issue_created: 'ui.trigIssueCreated',
    issue_updated: 'ui.trigIssueUpdated',
    issue_transitioned: 'ui.trigIssueTransitioned',
    field_value_changed: 'ui.trigFieldChanged',
    comment_added: 'ui.trigCommentAdded',
    sprint_started: 'ui.trigSprintStarted',
    sprint_completed: 'ui.trigSprintCompleted',
    'release.published': 'docsAutomation.trigReleasePublished',
    scheduled: 'ui.trigScheduled',
    manual_button: 'automationV2.trigManualButton',
    incoming_webhook: 'ui.trigWebhook',
};

const RUN_STATUS_KEYS: Record<string, TranslationKey> = {
    queued: 'ui.automationRunStatus.queued',
    running: 'ui.automationRunStatus.running',
    success: 'ui.automationRunStatus.success',
    partial: 'ui.automationRunStatus.partial',
    failed: 'ui.automationRunStatus.failed',
    skipped_cycle_guard: 'ui.automationRunStatus.skipped_cycle_guard',
};

const APP_CATEGORY_KEYS: Record<string, TranslationKey> = {
    identity: 'integrations.marketplace.categories.identity',
    wiki: 'integrations.marketplace.categories.wiki',
    scm_cicd: 'integrations.marketplace.categories.scm_cicd',
    chat_ops: 'integrations.marketplace.categories.chat_ops',
    email: 'integrations.marketplace.categories.email',
    monitoring: 'integrations.marketplace.categories.monitoring',
};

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

    const triggerLabel = (trigger: string) => {
        if (isDocsTrigger(trigger)) return t(`docsAutomation.trig_${trigger.replace('.', '_')}` as TranslationKey);
        return TRIGGER_KEYS[trigger] ? t(TRIGGER_KEYS[trigger]) : trigger;
    };

    return (
        <Tabs
            value={tab}
            onValueChange={(next) => selectTab(next as AutomationSettingsTab)}
            data-testid="project-automation-section"
        >
            <TabsList className="max-w-full overflow-x-auto">
                {(['flows', 'audit', 'templates'] as const).map((key) => (
                    <TabsTrigger key={key} value={key} className="whitespace-nowrap max-sm:min-h-10">
                        {t(`projects.automation.tabs.${key}`)}
                    </TabsTrigger>
                ))}
            </TabsList>

            <TabsContent value="flows">
                <SettingsCard
                    title={t('projects.automation.flowsTitle')}
                    count={rules.length || undefined}
                    action={
                        <>
                            <Button variant="outline" size="sm" asChild>
                                <Link href={`/projects/${project.id}/automation`}>
                                    {t('projects.automation.openFullPage')}
                                    <ExternalLink className="size-3.5" />
                                </Link>
                            </Button>
                            {canAdminister && (
                                <Button size="sm" asChild>
                                    <Link href={`/projects/${project.id}/automation/builder`}>
                                        <Plus className="size-3.5" />
                                        {t('projects.automation.createFlow')}
                                    </Link>
                                </Button>
                            )}
                        </>
                    }
                >
                    {rules.length === 0 ? (
                        <div className="flex flex-col items-center gap-3 border-t border-[var(--border-subtle)] px-5 py-8 text-center">
                            <p className="text-sm text-[var(--text-muted)]">{t('projects.automation.emptyFlows')}</p>
                            <Button type="button" variant="outline" size="sm" onClick={() => selectTab('templates')}>
                                {t('projects.automation.browseTemplates')}
                            </Button>
                        </div>
                    ) : (
                        <SettingsRows>
                            {rules.map((rule) => (
                                <SettingsRow
                                    key={rule.id}
                                    icon={Zap}
                                    inactive={!rule.is_enabled}
                                    title={
                                        <Link
                                            href={`/projects/${project.id}/automation/${rule.id}/edit`}
                                            className="hover:text-[var(--accent-fg)]"
                                        >
                                            {rule.name}
                                        </Link>
                                    }
                                    meta={
                                        <span className="text-xs font-normal text-[var(--text-muted)]">
                                            {triggerLabel(rule.trigger_type)}
                                        </span>
                                    }
                                    description={rule.description}
                                    actions={
                                        <>
                                            <Button variant="ghost" size="sm" asChild>
                                                <Link
                                                    href={`/projects/${project.id}/automation/${rule.id}/edit`}
                                                    aria-label={`${t('common.edit')}: ${rule.name}`}
                                                >
                                                    {t('common.edit')}
                                                </Link>
                                            </Button>
                                            <Switch
                                                checked={rule.is_enabled}
                                                disabled={!canAdminister}
                                                onCheckedChange={(val) => toggleRule(rule, val)}
                                                aria-label={rule.name}
                                                className="disabled:pointer-events-none disabled:opacity-50"
                                            />
                                        </>
                                    }
                                />
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>
            </TabsContent>

            <TabsContent value="audit">
                <SettingsCard
                    title={t('projects.automation.auditTitle')}
                    action={
                        <Button variant="outline" size="sm" asChild>
                            <Link href={`/projects/${project.id}/automation/audit-log`}>
                                {t('projects.automation.fullAuditLink')}
                                <ExternalLink className="size-3.5" />
                            </Link>
                        </Button>
                    }
                >
                    {recentRuns.length === 0 ? (
                        <SettingsEmpty>{t('projects.automation.emptyAudit')}</SettingsEmpty>
                    ) : (
                        <SettingsTable>
                            <table>
                                <thead>
                                    <tr>
                                        <th>{t('projects.automation.flowCol')}</th>
                                        <th>{t('projects.emailAudit.statusCol')}</th>
                                        <th>{t('projects.automation.durationCol')}</th>
                                        <th>{t('projects.emailAudit.dateCol')}</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {recentRuns.map((run) => (
                                        <tr key={run.id}>
                                            <td className="min-w-40 font-medium text-[var(--text-primary)]">
                                                {run.rule_name}
                                            </td>
                                            <td className="whitespace-nowrap">
                                                <Badge variant={runStatusVariant(run.status)}>
                                                    {RUN_STATUS_KEYS[run.status]
                                                        ? t(RUN_STATUS_KEYS[run.status])
                                                        : run.status}
                                                </Badge>
                                            </td>
                                            <td className="whitespace-nowrap text-[var(--text-muted)]">
                                                {run.duration_ms != null ? `${run.duration_ms} ms` : '—'}
                                            </td>
                                            <td className="whitespace-nowrap text-[var(--text-muted)]">
                                                {new Date(run.started_at).toLocaleString()}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </SettingsTable>
                    )}
                </SettingsCard>
            </TabsContent>

            <TabsContent value="templates">
                <SettingsCard>
                    <SettingsRows className="border-t-0" data-testid="automation-templates-grid">
                        {AUTOMATION_TEMPLATES.map((tpl) => (
                            <SettingsRow
                                key={tpl.id}
                                icon={tpl.category === 'manual' ? Zap : Sparkles}
                                title={t(tpl.titleKey)}
                                meta={
                                    <span className="text-xs font-normal text-[var(--text-muted)]">
                                        {triggerLabel(tpl.triggerType)}
                                    </span>
                                }
                                description={t(tpl.descKey)}
                                actions={
                                    <Button variant="outline" size="sm" asChild>
                                        <Link
                                            href={`/projects/${project.id}/automation/builder?template=${encodeURIComponent(tpl.id)}`}
                                            data-testid={`use-automation-tpl-${tpl.id}`}
                                            aria-label={`${t('projects.automation.useTemplate')}: ${t(tpl.titleKey)}`}
                                        >
                                            {t('projects.automation.useTemplate')}
                                        </Link>
                                    </Button>
                                }
                                data-testid={`automation-tpl-${tpl.id}`}
                            />
                        ))}
                    </SettingsRows>
                </SettingsCard>
            </TabsContent>
        </Tabs>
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

    const chatApps = [
        {
            key: 'slack',
            title: t('projects.apps.slackTitle'),
            description: t('projects.apps.slackDesc'),
            channels: slackChannels,
        },
        {
            key: 'teams',
            title: t('projects.apps.teamsTitle'),
            description: t('projects.apps.teamsDesc'),
            channels: teamsChannels,
        },
    ];

    return (
        <div className="space-y-6" data-testid="project-apps-section">
            <SettingsCard
                title={t('projects.toolchain.chatTitle')}
                description={t('projects.apps.connectViaIntegrations')}
            >
                <SettingsRows>
                    {chatApps.map(({ key, title, description, channels }) => {
                        const connected = channels.length > 0;
                        const action = connected ? t('projects.apps.manageChannels') : t('projects.apps.connect');
                        return (
                            <SettingsRow
                                key={key}
                                icon={MessageSquare}
                                title={title}
                                meta={
                                    connected ? (
                                        <Badge variant="success">
                                            {t('projects.apps.connectedCount', { count: channels.length })}
                                        </Badge>
                                    ) : (
                                        <span className="text-xs font-normal text-[var(--text-muted)]">
                                            {t('projects.apps.notConnected')}
                                        </span>
                                    )
                                }
                                description={
                                    connected ? channels.map((c) => `#${c.channel_name}`).join(', ') : description
                                }
                                actions={
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        onClick={onGoToIntegrations}
                                        aria-label={`${action}: ${title}`}
                                    >
                                        {action}
                                    </Button>
                                }
                            />
                        );
                    })}
                </SettingsRows>
            </SettingsCard>

            <SettingsCard
                title={t('projects.apps.installedTitle')}
                count={installedApps.length || undefined}
                action={
                    canAdminister && (
                        <Button variant="outline" size="sm" asChild>
                            <Link href="/admin/integrations">
                                {t('projects.apps.browseOrgApps')}
                                <ExternalLink className="size-3.5" />
                            </Link>
                        </Button>
                    )
                }
            >
                {installedApps.length === 0 ? (
                    <SettingsEmpty>{t('projects.apps.emptyInstalled')}</SettingsEmpty>
                ) : (
                    <SettingsRows>
                        {installedApps.map((app) => (
                            <SettingsRow
                                key={app.id}
                                icon={Puzzle}
                                inactive={!app.enabled}
                                title={app.display_name}
                                meta={!app.enabled && <Badge>{t('common.disabled')}</Badge>}
                                description={`${
                                    APP_CATEGORY_KEYS[app.category] ? t(APP_CATEGORY_KEYS[app.category]) : app.category
                                } · ${
                                    app.project_scoped
                                        ? t('projects.fields.scopeProject')
                                        : t('projects.fields.scopeAllSpaces')
                                }`}
                                actions={
                                    <Button variant="outline" size="sm" asChild>
                                        <Link
                                            href={`/projects/${project.id}/apps/${app.plugin_id}`}
                                            aria-label={`${t('projects.apps.openApp')}: ${app.display_name}`}
                                        >
                                            {t('projects.apps.openApp')}
                                        </Link>
                                    </Button>
                                }
                            />
                        ))}
                    </SettingsRows>
                )}
            </SettingsCard>
        </div>
    );
}
