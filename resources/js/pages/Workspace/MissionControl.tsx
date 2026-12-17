import { Head, Link } from '@inertiajs/react';
import { Activity, AlertTriangle } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { Organization } from '@/types/org';

interface MissionRow {
    project_id: number;
    key: string;
    name: string;
    latest_update: { status: string; summary: string } | null;
    update_missing: boolean;
    hill_avg_position: number | null;
    metrics: { total_issues: number; done_issues: number; overdue_issues: number };
}

export default function MissionControl({
    organization,
    projects,
}: {
    organization: Organization;
    projects: MissionRow[];
}) {
    const { t } = useTranslation();

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('missionControl.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                        <Activity className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('missionControl.title')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('missionControl.subtitle')}</p>
                </div>

                <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-3">
                    {projects.map((p) => (
                        <Card key={p.project_id}>
                            <CardContent className="space-y-3 p-4">
                                <div className="flex items-start justify-between gap-2">
                                    <Link
                                        href={`/projects/${p.project_id}/health`}
                                        className="font-semibold text-sm hover:text-[var(--accent-fg)] hover:underline"
                                    >
                                        <span className="mr-1.5 font-mono text-xs text-[var(--text-muted)]">
                                            {p.key}
                                        </span>
                                        {p.name}
                                    </Link>
                                    {p.update_missing && (
                                        <Badge variant="warning" className="gap-1 text-[10px]">
                                            <AlertTriangle className="h-2.5 w-2.5" />
                                            <span>{t('missionControl.updateMissing')}</span>
                                        </Badge>
                                    )}
                                </div>
                                {p.latest_update ? (
                                    <div className="space-y-1 text-xs">
                                        <Badge variant="outline">{p.latest_update.status}</Badge>
                                        <p className="text-[var(--text-secondary)] line-clamp-2">
                                            {p.latest_update.summary}
                                        </p>
                                    </div>
                                ) : (
                                    <p className="text-xs text-[var(--text-muted)]">
                                        {t('missionControl.noUpdatesYet')}
                                    </p>
                                )}
                                <div className="flex flex-wrap items-center gap-2 text-[11px] text-[var(--text-muted)]">
                                    <span>
                                        {p.metrics.done_issues}/{p.metrics.total_issues} done
                                    </span>
                                    {p.metrics.overdue_issues > 0 && (
                                        <Badge variant="danger" className="text-[10px]">
                                            {t('missionControl.overdueCount', { count: p.metrics.overdue_issues })}
                                        </Badge>
                                    )}
                                    {p.hill_avg_position !== null && (
                                        <Badge variant="outline" className="text-[10px]">
                                            {t('missionControl.hillAvg', { pos: p.hill_avg_position })}
                                        </Badge>
                                    )}
                                </div>
                            </CardContent>
                        </Card>
                    ))}
                </div>
            </div>
        </AppShell>
    );
}
