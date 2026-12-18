import { Head, Link, router } from '@inertiajs/react';
import { Activity, AlertTriangle, Columns3, HeartPulse, Search } from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { apiRequest } from '@/lib/http';
import type { Organization } from '@/types/org';

type HealthStatus = 'on_track' | 'at_risk' | 'off_track' | 'paused';
type StatusFilter = 'all' | 'missing' | 'at_risk' | 'off_track' | 'on_track';

interface MissionRow {
    project_id: number;
    key: string;
    name: string;
    latest_update: { status: HealthStatus; summary: string; risks?: string | null } | null;
    update_missing: boolean;
    hill_avg_position: number | null;
    metrics: { total_issues: number; done_issues: number; overdue_issues: number };
    can_edit?: boolean;
}

export default function MissionControl({
    organization,
    projects,
}: {
    organization: Organization;
    projects: MissionRow[];
}) {
    const { t } = useTranslation();
    const [search, setSearch] = useState('');
    const [filter, setFilter] = useState<StatusFilter>('all');

    const [updateTarget, setUpdateTarget] = useState<MissionRow | null>(null);
    const [healthStatus, setHealthStatus] = useState<HealthStatus>('on_track');
    const [healthSummary, setHealthSummary] = useState('');
    const [healthRisks, setHealthRisks] = useState('');
    const [submitting, setSubmitting] = useState(false);

    const kpis = useMemo(() => {
        let onTrack = 0;
        let atRiskOrOff = 0;
        let missing = 0;
        for (const p of projects) {
            if (p.update_missing) missing += 1;
            if (p.latest_update?.status === 'on_track') onTrack += 1;
            if (p.latest_update?.status === 'at_risk' || p.latest_update?.status === 'off_track') atRiskOrOff += 1;
        }
        return {
            total: projects.length,
            onTrack,
            atRiskOrOff,
            missing,
        };
    }, [projects]);

    const filteredProjects = useMemo(() => {
        const q = search.trim().toLowerCase();
        return projects.filter((p) => {
            if (q && !p.name.toLowerCase().includes(q) && !p.key.toLowerCase().includes(q)) {
                return false;
            }
            if (filter === 'missing') return p.update_missing;
            if (filter === 'at_risk') return p.latest_update?.status === 'at_risk';
            if (filter === 'off_track') return p.latest_update?.status === 'off_track';
            if (filter === 'on_track') return p.latest_update?.status === 'on_track';
            return true;
        });
    }, [projects, search, filter]);

    const statusBadgeVariant = (st: HealthStatus) =>
        st === 'on_track' ? 'success' : st === 'at_risk' ? 'warning' : st === 'off_track' ? 'danger' : 'outline';

    const statusLabel = (st: HealthStatus) => {
        if (st === 'on_track') return t('healthPulse.statusOnTrack');
        if (st === 'at_risk') return t('healthPulse.statusAtRisk');
        if (st === 'off_track') return t('healthPulse.statusOffTrack');
        return t('healthPulse.statusPaused');
    };

    const openQuickUpdate = (row: MissionRow) => {
        setUpdateTarget(row);
        setHealthStatus(row.latest_update?.status ?? 'on_track');
        setHealthSummary('');
        setHealthRisks('');
    };

    const handleSubmitUpdate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!updateTarget || !healthSummary.trim()) return;
        setSubmitting(true);
        try {
            const res = await apiRequest(`/projects/${updateTarget.project_id}/health`, {
                method: 'POST',
                body: {
                    status: healthStatus,
                    summary: healthSummary.trim(),
                    risks: healthRisks.trim() || null,
                },
                fallbackError: t('errors.serverErrorTitle'),
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('healthPulse.updateSavedToast'));
            setUpdateTarget(null);
            setHealthSummary('');
            setHealthRisks('');
            router.reload({ only: ['projects'] });
        } finally {
            setSubmitting(false);
        }
    };

    const filterButtons: { key: StatusFilter; label: string }[] = [
        { key: 'all', label: t('missionControl.filterAll') },
        { key: 'missing', label: t('missionControl.filterMissing') },
        { key: 'at_risk', label: t('missionControl.filterAtRisk') },
        { key: 'off_track', label: t('missionControl.filterOffTrack') },
        { key: 'on_track', label: t('missionControl.filterOnTrack') },
    ];

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('missionControl.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                        <Activity className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('missionControl.title')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('missionControl.subtitle')}</p>
                </div>

                {/* Portfolio KPI Strip */}
                <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs font-medium text-[var(--text-muted)]">
                                {t('missionControl.totalProjects')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-2xl font-semibold">{kpis.total}</CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs font-medium text-[var(--text-muted)]">
                                {t('missionControl.onTrackCount')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-2xl font-semibold text-[var(--status-done-fg)]">
                            {kpis.onTrack}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs font-medium text-[var(--text-muted)]">
                                {t('missionControl.atRiskCount')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-2xl font-semibold text-[var(--danger-fg)]">
                            {kpis.atRiskOrOff}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs font-medium text-[var(--text-muted)]">
                                {t('missionControl.missingUpdatesCount')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-2xl font-semibold text-[var(--warning-fg)]">
                            {kpis.missing}
                        </CardContent>
                    </Card>
                </div>

                {/* Search & Status Filters */}
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="relative w-full max-w-sm">
                        <Search className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-[var(--text-muted)]" />
                        <Input
                            value={search}
                            onChange={(e) => setSearch(e.target.value)}
                            placeholder={t('missionControl.searchPlaceholder')}
                            className="pl-9"
                        />
                    </div>
                    <div className="flex flex-wrap items-center gap-1.5">
                        {filterButtons.map((fb) => (
                            <Button
                                key={fb.key}
                                type="button"
                                size="sm"
                                variant={filter === fb.key ? 'default' : 'outline'}
                                onClick={() => setFilter(fb.key)}
                            >
                                {fb.label}
                            </Button>
                        ))}
                    </div>
                </div>

                {filteredProjects.length === 0 ? (
                    <Card>
                        <CardContent className="py-12 text-center text-sm text-[var(--text-muted)]">
                            {t('missionControl.empty')}
                        </CardContent>
                    </Card>
                ) : (
                    <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-3">
                        {filteredProjects.map((p) => (
                            <Card key={p.project_id} className="flex flex-col justify-between">
                                <CardContent className="flex flex-1 flex-col justify-between space-y-3 p-4">
                                    <div className="space-y-3">
                                        <div className="flex items-start justify-between gap-2">
                                            <Link
                                                href={`/projects/${p.project_id}/health`}
                                                className="text-sm font-semibold text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline"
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
                                                <Badge variant={statusBadgeVariant(p.latest_update.status)}>
                                                    {statusLabel(p.latest_update.status)}
                                                </Badge>
                                                <p className="line-clamp-2 text-[var(--text-secondary)]">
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
                                                {t('missionControl.doneProgress', {
                                                    done: p.metrics.done_issues,
                                                    total: p.metrics.total_issues,
                                                })}
                                            </span>
                                            {p.metrics.overdue_issues > 0 && (
                                                <Badge variant="danger" className="text-[10px]">
                                                    {t('missionControl.overdueCount', {
                                                        count: p.metrics.overdue_issues,
                                                    })}
                                                </Badge>
                                            )}
                                            {p.hill_avg_position !== null && (
                                                <Badge variant="outline" className="text-[10px]">
                                                    {t('missionControl.hillAvg', { pos: p.hill_avg_position })}
                                                </Badge>
                                            )}
                                        </div>
                                    </div>

                                    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-3">
                                        <div className="flex items-center gap-1.5">
                                            <Button type="button" size="sm" variant="outline" asChild>
                                                <Link href={`/projects/${p.project_id}/health`}>
                                                    <HeartPulse className="h-3.5 w-3.5" />
                                                    <span>{t('missionControl.openHealth')}</span>
                                                </Link>
                                            </Button>
                                            <Button type="button" size="sm" variant="ghost" asChild>
                                                <Link href={`/projects/${p.project_id}/board`}>
                                                    <Columns3 className="h-3.5 w-3.5" />
                                                    <span>{t('missionControl.openBoard')}</span>
                                                </Link>
                                            </Button>
                                        </div>
                                        {p.can_edit && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                onClick={() => openQuickUpdate(p)}
                                                data-testid={`quick-update-${p.project_id}`}
                                            >
                                                {t('missionControl.quickUpdate')}
                                            </Button>
                                        )}
                                    </div>
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                )}
            </div>

            <Dialog open={updateTarget !== null} onOpenChange={(o) => !o && setUpdateTarget(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>
                            {t('healthPulse.postUpdate')}
                            {updateTarget ? ` · ${updateTarget.key}` : ''}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleSubmitUpdate(e)} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label>{t('missionControl.quickUpdate')}</Label>
                            <Select value={healthStatus} onValueChange={(v) => setHealthStatus(v as HealthStatus)}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="on_track">{t('healthPulse.statusOnTrack')}</SelectItem>
                                    <SelectItem value="at_risk">{t('healthPulse.statusAtRisk')}</SelectItem>
                                    <SelectItem value="off_track">{t('healthPulse.statusOffTrack')}</SelectItem>
                                    <SelectItem value="paused">{t('healthPulse.statusPaused')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1.5">
                            <Label>{t('common.description')}</Label>
                            <Textarea
                                rows={3}
                                value={healthSummary}
                                onChange={(e) => setHealthSummary(e.target.value)}
                                placeholder={t('healthPulse.summaryPlaceholder')}
                                required
                            />
                        </div>
                        <div className="space-y-1.5">
                            <Input
                                value={healthRisks}
                                onChange={(e) => setHealthRisks(e.target.value)}
                                placeholder={t('healthPulse.risksPlaceholder')}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setUpdateTarget(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={submitting || !healthSummary.trim()}>
                                {submitting ? t('common.saving') : t('healthPulse.postUpdate')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </AppShell>
    );
}
