import { Head, Link } from '@inertiajs/react';
import { ArrowLeft, Clock, History } from 'lucide-react';
import type { ReactNode } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { AutomationRuleDto, AutomationRuleRunDto, AutomationRunStatus } from '@/types/automation';
import type { Project } from '@/types/org';

function Wrapper({ project, children }: { project: Project | null; children: ReactNode }) {
    if (project) {
        return <ProjectLayout project={project}>{children}</ProjectLayout>;
    }
    return (
        <AppShell>
            <div className="mx-auto max-w-5xl p-6">{children}</div>
        </AppShell>
    );
}

function runBadgeVariant(status: AutomationRunStatus): 'success' | 'danger' | 'warning' | 'default' {
    if (status === 'success') return 'success';
    if (status === 'failed') return 'danger';
    if (status === 'skipped_cycle_guard' || status === 'partial') return 'warning';
    return 'default';
}

export default function AutomationAuditLog({
    project,
    rule,
    runs,
    ruleNames = {},
}: {
    project: Project | null;
    rule: AutomationRuleDto | null;
    runs: AutomationRuleRunDto[];
    ruleNames?: Record<string, string>;
}) {
    const { t, locale } = useTranslation();
    const basePath = project ? `/projects/${project.id}/automation` : '/admin/automation';

    const pageTitle = rule
        ? `${rule.name} · ${t('platform.automation.auditLog')}`
        : `${project?.name ?? ''} · ${t('projects.automationAudit.title')}`;

    const headingTitle = rule ? rule.name : t('projects.automationAudit.title');
    const headingSubtitle = rule
        ? t('platform.automation.auditLog')
        : t('projects.automationAudit.subtitle', { name: project?.name ?? '' });

    return (
        <Wrapper project={project}>
            <Head title={pageTitle} />
            <div className="space-y-5" data-testid="automation-audit-log">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex items-center gap-3">
                        <Button variant="outline" size="sm" asChild>
                            <Link href={basePath}>
                                <ArrowLeft className="mr-1.5 h-3.5 w-3.5" />
                                {rule ? t('platform.automation.title') : t('projects.automationAudit.backToRules')}
                            </Link>
                        </Button>
                        <div>
                            <h1 className="flex items-center gap-2 text-xl font-bold text-[var(--text-primary)]">
                                <History className="h-5 w-5 text-[var(--accent-fg)]" />
                                <span>{headingTitle}</span>
                            </h1>
                            <p className="text-xs text-[var(--text-muted)]">{headingSubtitle}</p>
                        </div>
                    </div>
                </div>

                {runs.length === 0 ? (
                    <Card>
                        <CardContent className="py-10 text-center text-sm text-[var(--text-muted)]">
                            {rule ? t('platform.automation.noRuns') : t('projects.automationAudit.noRuns')}
                        </CardContent>
                    </Card>
                ) : (
                    <div className="space-y-3">
                        {runs.map((run) => {
                            const resolvedRuleName =
                                rule?.name ?? ruleNames[String(run.automation_rule_id)] ?? `#${run.automation_rule_id}`;
                            return (
                                <Card key={run.id} data-testid={`automation-run-${run.id}`}>
                                    <CardHeader className="pb-2">
                                        <div className="flex flex-wrap items-center justify-between gap-2">
                                            <CardTitle className="flex flex-wrap items-center gap-2 text-sm">
                                                <span>{t('ui.automationRunNumber', { id: run.id })}</span>
                                                {!rule && (
                                                    <Badge variant="outline" className="text-[11px]">
                                                        {resolvedRuleName}
                                                    </Badge>
                                                )}
                                                <Badge variant={runBadgeVariant(run.status)}>
                                                    {t(`ui.automationRunStatus.${run.status}`)}
                                                </Badge>
                                                {run.trigger_issue_id && (
                                                    <span className="font-mono text-[11px] text-[var(--text-muted)]">
                                                        {t('ui.automationIssueNumber', {
                                                            id: run.trigger_issue_id,
                                                        })}
                                                    </span>
                                                )}
                                                {run.workflow_run_id && (
                                                    <span className="font-mono text-[11px] text-[var(--text-muted)]">
                                                        {t('ui.automationWorkflow', {
                                                            name: run.workflow_run_id.slice(0, 8),
                                                        })}
                                                    </span>
                                                )}
                                            </CardTitle>
                                            <div className="flex items-center gap-3 text-xs text-[var(--text-muted)]">
                                                <span className="flex items-center gap-1">
                                                    <Clock className="h-3 w-3" />
                                                    {run.duration_ms ?? 0}ms
                                                </span>
                                                <span>{t('ui.automationAttempts', { count: run.attempts })}</span>
                                                <span>{new Date(run.started_at).toLocaleString(locale)}</span>
                                            </div>
                                        </div>
                                    </CardHeader>
                                    <CardContent className="space-y-2 text-xs">
                                        {run.error_message && (
                                            <p className="rounded bg-rose-500/10 px-2.5 py-1.5 text-[var(--danger-fg)]">
                                                {run.error_message}
                                            </p>
                                        )}
                                        {Array.isArray(run.steps_log) && run.steps_log.length > 0 && (
                                            <div className="space-y-1">
                                                {run.steps_log
                                                    .filter((step) => step.step !== 'subtask_creation')
                                                    .map((s, idx) => (
                                                        <div
                                                            key={idx}
                                                            className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5"
                                                        >
                                                            <span className="font-mono text-[11px]">
                                                                {s.step || `step_${idx}`}
                                                            </span>
                                                            <span className="flex-1 text-[var(--text-secondary)]">
                                                                {s.detail}
                                                            </span>
                                                            <Badge variant="outline" className="text-[10px]">
                                                                {s.status}
                                                            </Badge>
                                                        </div>
                                                    ))}
                                            </div>
                                        )}
                                    </CardContent>
                                </Card>
                            );
                        })}
                    </div>
                )}
            </div>
        </Wrapper>
    );
}
