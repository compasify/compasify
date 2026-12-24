import { Head, Link, router, usePage } from '@inertiajs/react';
import { History, Pencil, Plus, Trash2, Zap } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { SettingsCard, SettingsPageHeader, SettingsRow, SettingsRows } from '@/components/settings/SettingsPrimitives';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { type TranslationKey, useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { AutomationRuleDto } from '@/types/automation';
import type { SharedPageProps } from '@/types/auth';
import type { Project } from '@/types/org';

const TRIGGER_LABELS: Record<string, TranslationKey> = {
    issue_created: 'ui.trigIssueCreated',
    issue_updated: 'ui.trigIssueUpdated',
    issue_transitioned: 'ui.trigIssueTransitioned',
    field_value_changed: 'ui.trigFieldChanged',
    comment_added: 'ui.trigCommentAdded',
    sprint_started: 'ui.trigSprintStarted',
    sprint_completed: 'ui.trigSprintCompleted',
    scheduled: 'ui.trigScheduled',
    incoming_webhook: 'ui.trigWebhook',
    manual_button: 'automationV2.trigManualButton',
    'release.published': 'docsAutomation.trigReleasePublished',
    'page.created': 'docsAutomation.trig_page_created',
    'page.updated': 'docsAutomation.trig_page_updated',
    'page.published': 'docsAutomation.trig_page_published',
    'page.commented': 'docsAutomation.trig_page_commented',
    'page.approval_requested': 'docsAutomation.trig_page_approval_requested',
    'page.approved': 'docsAutomation.trig_page_approved',
    'page.verified_expired': 'docsAutomation.trig_page_verified_expired',
    'page.stale': 'docsAutomation.trig_page_stale',
};

function Wrapper({ project, children }: { project: Project | null; children: ReactNode }) {
    if (project) {
        return <ProjectLayout project={project}>{children}</ProjectLayout>;
    }
    return <OrgAdminLayout>{children}</OrgAdminLayout>;
}

export default function AutomationIndex({
    project,
    rules,
    isGlobal,
}: {
    project: Project | null;
    rules: AutomationRuleDto[];
    isGlobal: boolean;
}) {
    const { t, locale } = useTranslation();
    const user = usePage<SharedPageProps>().props.auth.user;
    const basePath = project ? `/projects/${project.id}/automation` : '/admin/automation';
    const [deleteTarget, setDeleteTarget] = useState<AutomationRuleDto | null>(null);

    const toggleRule = (rule: AutomationRuleDto) => {
        if (!rule.is_enabled && rule.actor_user_id !== user?.id) return;
        router.patch(`${basePath}/${rule.id}`, { is_enabled: !rule.is_enabled }, { preserveScroll: true });
    };

    const confirmDeleteRule = () => {
        if (!deleteTarget) return;
        router.delete(`${basePath}/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
        });
    };

    const createButton = (label: string) => (
        <Button asChild size="sm" data-testid="create-automation-rule-btn">
            <Link href={`${basePath}/builder`}>
                <Plus className="h-4 w-4" />
                {label}
            </Link>
        </Button>
    );

    return (
        <Wrapper project={project}>
            <Head title={t('platform.automation.title')} />
            <div data-testid="automation-index">
                <SettingsPageHeader
                    icon={Zap}
                    title={t('platform.automation.title')}
                    subtitle={t('platform.automation.subtitle')}
                    badges={isGlobal && <Badge variant="outline">{t('ui.automationGlobalScope')}</Badge>}
                    actions={
                        project && (
                            <>
                                <Button variant="outline" size="sm" asChild>
                                    <Link href={`/projects/${project.id}/settings?section=automation&tab=templates`}>
                                        {t('projects.automation.browseTemplates')}
                                    </Link>
                                </Button>
                                <Button variant="outline" size="sm" asChild>
                                    <Link href={`/projects/${project.id}/automation/audit-log`}>
                                        <History className="h-3.5 w-3.5" />
                                        {t('platform.automation.auditLog')}
                                    </Link>
                                </Button>
                            </>
                        )
                    }
                />

                {rules.length === 0 ? (
                    <EmptyState variant="automation" secondaryAction={createButton(t('empty.automation.cta'))} />
                ) : (
                    <SettingsCard
                        title={t('platform.automation.rulesListTitle')}
                        count={rules.length}
                        action={createButton(t('platform.automation.createRule'))}
                    >
                        <SettingsRows>
                            {rules.map((rule) => {
                                const triggerLabel = TRIGGER_LABELS[rule.trigger_type];
                                return (
                                    <SettingsRow
                                        key={rule.id}
                                        data-testid={`automation-rule-card-${rule.id}`}
                                        icon={Zap}
                                        inactive={!rule.is_enabled}
                                        title={rule.name}
                                        meta={
                                            <span className="text-xs font-normal text-[var(--text-muted)]">
                                                {triggerLabel ? t(triggerLabel) : rule.trigger_type}
                                            </span>
                                        }
                                        description={
                                            <>
                                                {rule.description && <p>{rule.description}</p>}
                                                <p className="mt-0.5 flex flex-wrap gap-x-3">
                                                    <span>
                                                        {t('platform.automation.conditionCount', {
                                                            count: rule.condition_count,
                                                        })}
                                                    </span>
                                                    <span>
                                                        {t('platform.automation.branchCount', {
                                                            count: rule.branch_count,
                                                        })}
                                                    </span>
                                                    <span>
                                                        {t('platform.automation.actionCount', {
                                                            count: rule.action_count,
                                                        })}
                                                    </span>
                                                    <span>
                                                        {t('platform.automation.lastRun')}:{' '}
                                                        {rule.last_triggered_at
                                                            ? new Date(rule.last_triggered_at).toLocaleString(locale)
                                                            : t('platform.automation.neverRun')}
                                                    </span>
                                                </p>
                                            </>
                                        }
                                        actions={
                                            <>
                                                <Switch
                                                    checked={rule.is_enabled}
                                                    disabled={!rule.is_enabled && rule.actor_user_id !== user?.id}
                                                    onCheckedChange={() => toggleRule(rule)}
                                                    aria-label={rule.name}
                                                    className="mr-2 disabled:pointer-events-none disabled:opacity-50"
                                                />
                                                <Button
                                                    variant="ghost"
                                                    size="icon"
                                                    className="max-sm:size-10"
                                                    title={t('platform.automation.auditLog')}
                                                    aria-label={`${t('platform.automation.auditLog')}: ${rule.name}`}
                                                    asChild
                                                >
                                                    <Link href={`${basePath}/${rule.id}/runs`}>
                                                        <History className="h-4 w-4" />
                                                    </Link>
                                                </Button>
                                                <Button
                                                    variant="ghost"
                                                    size="icon"
                                                    className="max-sm:size-10"
                                                    title={t('common.edit')}
                                                    aria-label={`${t('common.edit')}: ${rule.name}`}
                                                    asChild
                                                >
                                                    <Link href={`${basePath}/${rule.id}/edit`}>
                                                        <Pencil className="h-4 w-4" />
                                                    </Link>
                                                </Button>
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    size="icon"
                                                    className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] max-sm:size-10"
                                                    onClick={() => setDeleteTarget(rule)}
                                                    title={t('common.delete')}
                                                    aria-label={`${t('common.delete')}: ${rule.name}`}
                                                >
                                                    <Trash2 className="h-4 w-4" />
                                                </Button>
                                            </>
                                        }
                                    />
                                );
                            })}
                        </SettingsRows>
                    </SettingsCard>
                )}
            </div>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('ui.automationDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('ui.automationDeleteDesc', { name: deleteTarget?.name ?? '' })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmDeleteRule}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </Wrapper>
    );
}
