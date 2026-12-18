import { Head, Link, router, usePage } from '@inertiajs/react';
import { History, Pencil, Plus, Trash2, Zap } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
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
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { AutomationRuleDto } from '@/types/automation';
import type { SharedPageProps } from '@/types/auth';
import type { Project } from '@/types/org';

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
    const { t } = useTranslation();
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

    return (
        <Wrapper project={project}>
            <Head title={t('platform.automation.title')} />
            <div className="space-y-5" data-testid="automation-index">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-xl font-bold text-[var(--text-primary)]">
                            <Zap className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('platform.automation.title')}</span>
                            {isGlobal && <Badge variant="outline">{t('ui.automationGlobalScope')}</Badge>}
                        </h1>
                        <p className="mt-1 text-sm text-[var(--text-muted)]">{t('platform.automation.subtitle')}</p>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        {project && (
                            <>
                                <Button variant="outline" size="sm" asChild>
                                    <Link href={`/projects/${project.id}/settings?section=automation&tab=templates`}>
                                        {t('projects.automation.browseTemplates')}
                                    </Link>
                                </Button>
                                <Button variant="outline" size="sm" asChild>
                                    <Link href={`/projects/${project.id}/automation/audit-log`}>
                                        <History className="mr-1.5 h-3.5 w-3.5" />
                                        {t('platform.automation.auditLog')}
                                    </Link>
                                </Button>
                            </>
                        )}
                        <Button asChild data-testid="create-automation-rule-btn">
                            <Link href={`${basePath}/builder`}>
                                <Plus className="mr-1.5 h-4 w-4" />
                                {t('platform.automation.createRule')}
                            </Link>
                        </Button>
                    </div>
                </div>

                {rules.length === 0 ? (
                    <EmptyState
                        variant="automation"
                        actionLabel={t('empty.automation.cta')}
                        actionHref={`${basePath}/builder`}
                    />
                ) : (
                    <div className="space-y-3">
                        {rules.map((rule) => (
                            <Card key={rule.id} data-testid={`automation-rule-card-${rule.id}`}>
                                <CardHeader className="pb-2">
                                    <div className="flex flex-wrap items-center justify-between gap-3">
                                        <div className="min-w-0 space-y-1">
                                            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
                                                <span>{rule.name}</span>
                                                <Badge variant="outline" className="font-mono text-[11px]">
                                                    {rule.trigger_type}
                                                </Badge>
                                                <Badge variant={rule.is_enabled ? 'success' : 'default'}>
                                                    {rule.is_enabled
                                                        ? t('platform.automation.enabled')
                                                        : t('platform.automation.disabled')}
                                                </Badge>
                                            </CardTitle>
                                            {rule.description && (
                                                <p className="text-xs text-[var(--text-muted)]">{rule.description}</p>
                                            )}
                                        </div>

                                        <div className="flex items-center gap-2">
                                            <Switch
                                                checked={rule.is_enabled}
                                                disabled={!rule.is_enabled && rule.actor_user_id !== user?.id}
                                                onCheckedChange={() => toggleRule(rule)}
                                                aria-label={rule.name}
                                            />
                                            <Button variant="outline" size="sm" asChild>
                                                <Link href={`${basePath}/${rule.id}/runs`}>
                                                    <History className="mr-1.5 h-3.5 w-3.5" />
                                                    {t('platform.automation.auditLog')}
                                                </Link>
                                            </Button>
                                            <Button variant="outline" size="sm" asChild>
                                                <Link href={`${basePath}/${rule.id}/edit`}>
                                                    <Pencil className="mr-1.5 h-3.5 w-3.5" />
                                                    {t('common.edit')}
                                                </Link>
                                            </Button>
                                            <Button
                                                variant="ghost"
                                                size="icon"
                                                onClick={() => setDeleteTarget(rule)}
                                                aria-label={t('common.delete')}
                                            >
                                                <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
                                            </Button>
                                        </div>
                                    </div>
                                </CardHeader>
                                <CardContent className="pt-0 text-xs text-[var(--text-muted)] flex flex-wrap gap-4">
                                    <span>
                                        {t('platform.automation.conditions')}: {rule.condition_count}
                                    </span>
                                    <span>
                                        {t('platform.automation.branches')}: {rule.branch_count}
                                    </span>
                                    <span>
                                        {t('platform.automation.actions')}: {rule.action_count}
                                    </span>
                                    <span>
                                        {t('platform.automation.lastRun')}:{' '}
                                        {rule.last_triggered_at
                                            ? new Date(rule.last_triggered_at).toLocaleString()
                                            : t('platform.automation.neverRun')}
                                    </span>
                                </CardContent>
                            </Card>
                        ))}
                    </div>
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
