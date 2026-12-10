import { Head, Link, router } from '@inertiajs/react';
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
import { AppShell } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { AutomationRuleDto } from '@/types/m4';
import type { Project } from '@/types/org';

function Wrapper({ project, children }: { project: Project | null; children: ReactNode }) {
    if (project) {
        return <ProjectLayout project={project}>{children}</ProjectLayout>;
    }
    return (
        <AppShell>
            <div className="mx-auto max-w-6xl p-6">{children}</div>
        </AppShell>
    );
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
    const basePath = project ? `/projects/${project.id}/automation` : '/admin/automation';
    const [deleteTarget, setDeleteTarget] = useState<AutomationRuleDto | null>(null);

    const toggleRule = (rule: AutomationRuleDto) => {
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
            <Head title={t('m4.automation.title')} />
            <div className="space-y-5" data-testid="automation-index">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-xl font-bold text-[var(--text-primary)]">
                            <Zap className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('m4.automation.title')}</span>
                            {isGlobal && <Badge variant="outline">Global</Badge>}
                        </h1>
                        <p className="mt-1 text-sm text-[var(--text-muted)]">{t('m4.automation.subtitle')}</p>
                    </div>
                    <Button asChild data-testid="create-automation-rule-btn">
                        <Link href={`${basePath}/builder`}>
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('m4.automation.createRule')}
                        </Link>
                    </Button>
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
                                                        ? t('m4.automation.enabled')
                                                        : t('m4.automation.disabled')}
                                                </Badge>
                                            </CardTitle>
                                            {rule.description && (
                                                <p className="text-xs text-[var(--text-muted)]">{rule.description}</p>
                                            )}
                                        </div>

                                        <div className="flex items-center gap-2">
                                            <Switch
                                                checked={rule.is_enabled}
                                                onCheckedChange={() => toggleRule(rule)}
                                                aria-label={rule.name}
                                            />
                                            <Button variant="outline" size="sm" asChild>
                                                <Link href={`${basePath}/${rule.id}/runs`}>
                                                    <History className="mr-1.5 h-3.5 w-3.5" />
                                                    {t('m4.automation.auditLog')}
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
                                        {t('m4.automation.conditions')}: {rule.rule_tree.conditions?.length ?? 0}
                                    </span>
                                    <span>
                                        {t('m4.automation.branches')}: {rule.rule_tree.branches?.length ?? 0}
                                    </span>
                                    <span>
                                        {t('m4.automation.actions')}: {rule.rule_tree.actions?.length ?? 0}
                                    </span>
                                    <span>
                                        {t('m4.automation.lastRun')}:{' '}
                                        {rule.last_triggered_at
                                            ? new Date(rule.last_triggered_at).toLocaleString()
                                            : t('m4.automation.neverRun')}
                                    </span>
                                    {rule.webhook_token && (
                                        <span className="font-mono text-[11px]">
                                            POST /api/v1/automation/webhooks/{rule.webhook_token}
                                        </span>
                                    )}
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                )}
            </div>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('m5Extra.automationDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('m5Extra.automationDeleteDesc', { name: deleteTarget?.name ?? '' })}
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
