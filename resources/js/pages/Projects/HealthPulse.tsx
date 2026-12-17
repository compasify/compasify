import { Head } from '@inertiajs/react';
import { Activity, Camera, Plus } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import type { Project } from '@/types/org';

interface HealthUpdateDto {
    id: number;
    status: 'on_track' | 'at_risk' | 'off_track' | 'paused';
    summary: string;
    risks: string | null;
    created_at: string;
}

interface HillScopeDto {
    id: number;
    name: string;
    color: string;
    position: number;
}

function hillY(pos: number): number {
    // Smooth Gaussian hill peaking at pos = 50 (y = 20) and sitting at baseline (y = 110) at 0 & 100
    const x = (pos - 50) / 22;
    return 110 - 90 * Math.exp(-(x * x));
}

export default function ProjectHealthPulse({
    project,
    updates: initialUpdates,
    scopes: initialScopes,
    canEdit,
}: {
    project: Project;
    updates: HealthUpdateDto[];
    scopes: HillScopeDto[];
    canEdit: boolean;
}) {
    const { t } = useTranslation();
    const [updates, setUpdates] = useState<HealthUpdateDto[]>(initialUpdates);
    const [scopes, setScopes] = useState<HillScopeDto[]>(initialScopes);

    const [status, setStatus] = useState<'on_track' | 'at_risk' | 'off_track' | 'paused'>('on_track');
    const [summary, setSummary] = useState('');
    const [risks, setRisks] = useState('');
    const [newScopeName, setNewScopeName] = useState('');

    const postUpdate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!summary.trim()) return;
        const res = await fetch(`/projects/${project.id}/health`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ status, summary: summary.trim(), risks: risks.trim() || null }),
        });
        if (res.ok) {
            const data = (await res.json()) as { update: HealthUpdateDto };
            setUpdates((prev) => [data.update, ...prev]);
            setSummary('');
            setRisks('');
            toast.success(t('healthPulse.updateSavedToast'));
        }
    };

    const addScope = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!newScopeName.trim()) return;
        const res = await fetch(`/projects/${project.id}/hill-chart/scopes`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ name: newScopeName.trim(), position: 15 }),
        });
        if (res.ok) {
            const data = (await res.json()) as { scope: HillScopeDto };
            setScopes((prev) => [...prev, data.scope]);
            setNewScopeName('');
        }
    };

    const moveScope = async (scope: HillScopeDto, position: number) => {
        setScopes((prev) => prev.map((s) => (s.id === scope.id ? { ...s, position } : s)));
        await fetch(`/projects/${project.id}/hill-chart/scopes/${scope.id}`, {
            method: 'PATCH',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ position }),
        });
    };

    const saveSnapshot = async () => {
        const label = `Snapshot ${new Date().toISOString().slice(0, 10)}`;
        const res = await fetch(`/projects/${project.id}/hill-chart/snapshots`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ label }),
        });
        if (res.ok) toast.success(label);
    };

    const statusBadgeVariant = (st: HealthUpdateDto['status']) =>
        st === 'on_track' ? 'success' : st === 'at_risk' ? 'warning' : st === 'off_track' ? 'danger' : 'outline';

    return (
        <ProjectLayout project={project} tabs activeTab="health">
            <Head title={`${project.key} · ${t('healthPulse.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-xl font-bold">
                        <Activity className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('healthPulse.title')}</span>
                    </h1>
                    <p className="text-xs text-[var(--text-muted)]">{t('healthPulse.subtitle')}</p>
                </div>

                {/* Shape Up Hill Chart */}
                <Card>
                    <CardHeader className="flex flex-row items-center justify-between pb-2">
                        <CardTitle className="text-sm">{t('healthPulse.hillChartTitle')}</CardTitle>
                        {canEdit && (
                            <Button type="button" size="sm" variant="outline" onClick={() => void saveSnapshot()}>
                                <Camera className="h-3.5 w-3.5" />
                                <span>{t('healthPulse.snapshotButton')}</span>
                            </Button>
                        )}
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <svg viewBox="0 0 420 135" className="w-full max-w-2xl">
                            <line
                                x1="210"
                                y1="12"
                                x2="210"
                                y2="115"
                                stroke="currentColor"
                                strokeOpacity="0.2"
                                strokeDasharray="3 3"
                            />
                            <path
                                d={Array.from(
                                    { length: 101 },
                                    (_, i) => `${i === 0 ? 'M' : 'L'} ${10 + i * 4} ${hillY(i).toFixed(1)}`,
                                ).join(' ')}
                                fill="none"
                                stroke="currentColor"
                                strokeOpacity="0.35"
                                strokeWidth="2"
                            />
                            {scopes.map((s) => (
                                <g key={s.id}>
                                    <circle
                                        cx={10 + s.position * 4}
                                        cy={hillY(s.position)}
                                        r="6"
                                        fill={s.color || '#0C66E4'}
                                    />
                                    <text
                                        x={10 + s.position * 4}
                                        y={hillY(s.position) - 10}
                                        textAnchor="middle"
                                        fontSize="9"
                                        fill="currentColor"
                                    >
                                        {s.name}
                                    </text>
                                </g>
                            ))}
                            <text x="105" y="130" textAnchor="middle" fontSize="9" fill="currentColor" opacity="0.6">
                                {t('healthPulse.uphillLabel')}
                            </text>
                            <text x="315" y="130" textAnchor="middle" fontSize="9" fill="currentColor" opacity="0.6">
                                {t('healthPulse.downhillLabel')}
                            </text>
                        </svg>

                        {canEdit && (
                            <div className="space-y-2">
                                {scopes.map((s) => (
                                    <div key={s.id} className="flex items-center gap-3 text-xs">
                                        <span className="w-40 truncate font-medium">{s.name}</span>
                                        <input
                                            type="range"
                                            min={0}
                                            max={100}
                                            value={s.position}
                                            onChange={(e) => void moveScope(s, Number(e.target.value))}
                                            className="flex-1"
                                        />
                                        <span className="w-10 text-right font-mono">{s.position}%</span>
                                    </div>
                                ))}
                                <form onSubmit={(e) => void addScope(e)} className="flex gap-2 pt-2">
                                    <Input
                                        value={newScopeName}
                                        onChange={(e) => setNewScopeName(e.target.value)}
                                        placeholder={t('healthPulse.scopePlaceholder')}
                                        className="h-8 max-w-xs text-xs"
                                    />
                                    <Button type="submit" size="sm" variant="outline" className="h-8">
                                        <Plus className="h-3.5 w-3.5" />
                                        <span>{t('healthPulse.addScope')}</span>
                                    </Button>
                                </form>
                            </div>
                        )}
                    </CardContent>
                </Card>

                {/* Status Update Form + History */}
                {canEdit && (
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-sm">{t('healthPulse.postUpdate')}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={(e) => void postUpdate(e)} className="space-y-3">
                                <Select value={status} onValueChange={(v) => setStatus(v as HealthUpdateDto['status'])}>
                                    <SelectTrigger className="w-52">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="on_track">{t('healthPulse.statusOnTrack')}</SelectItem>
                                        <SelectItem value="at_risk">{t('healthPulse.statusAtRisk')}</SelectItem>
                                        <SelectItem value="off_track">{t('healthPulse.statusOffTrack')}</SelectItem>
                                        <SelectItem value="paused">{t('healthPulse.statusPaused')}</SelectItem>
                                    </SelectContent>
                                </Select>
                                <Textarea
                                    rows={2}
                                    value={summary}
                                    onChange={(e) => setSummary(e.target.value)}
                                    placeholder={t('healthPulse.summaryPlaceholder')}
                                    required
                                />
                                <Input
                                    value={risks}
                                    onChange={(e) => setRisks(e.target.value)}
                                    placeholder={t('healthPulse.risksPlaceholder')}
                                />
                                <Button type="submit" size="sm">
                                    {t('healthPulse.postUpdate')}
                                </Button>
                            </form>
                        </CardContent>
                    </Card>
                )}

                <div className="space-y-2.5">
                    {updates.map((u) => (
                        <Card key={u.id}>
                            <CardContent className="space-y-1.5 p-4 text-sm">
                                <div className="flex items-center justify-between">
                                    <Badge variant={statusBadgeVariant(u.status)}>{u.status}</Badge>
                                    <span className="text-xs text-[var(--text-muted)]">
                                        {new Date(u.created_at).toLocaleString()}
                                    </span>
                                </div>
                                <p>{u.summary}</p>
                                {u.risks && <p className="text-xs text-[var(--danger-fg)]">{u.risks}</p>}
                            </CardContent>
                        </Card>
                    ))}
                </div>
            </div>
        </ProjectLayout>
    );
}
