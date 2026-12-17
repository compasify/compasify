import { Head, router } from '@inertiajs/react';
import { Calendar, CheckCircle2, Gauge, Plus, ShieldAlert, ShieldCheck } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';

interface GovernancePayload {
    lifecycles: {
        id: number;
        name: string;
        stage_order: number;
        is_gate: boolean;
        status: string;
        gate_status: string;
    }[];
    raid: {
        id: number;
        kind: string;
        title: string;
        probability: number;
        impact: number;
        risk_score: number;
        status: string;
        mitigation_plan: string | null;
    }[];
    meetings: {
        meeting: { id: number; title: string; scheduled_at: string; status: string };
        agenda_items: { id: number; title: string; item_kind: string; linked_issue_id: number | null }[];
    }[];
    vsa_dora: {
        vsa: {
            avg_issue_lead_time_hours: number;
            stages: { status_id: number; status_name: string; avg_hours: number; transitions: number }[];
        };
        dora: {
            deployments_count: number;
            deployment_frequency_per_day: number;
            lead_time_for_changes_hours: number;
            change_failure_rate_pct: number;
            mttr_hours: number;
        };
    };
}

export default function Governance({
    project,
    governance,
}: {
    project: { id: number; key: string; name: string };
    governance: GovernancePayload;
}) {
    const { t } = useTranslation();
    const [stageName, setStageName] = useState('');
    const [raidTitle, setRaidTitle] = useState('');
    const [raidKind, setRaidKind] = useState('risk');
    const [raidProb, setRaidProb] = useState('3');
    const [raidImpact, setRaidImpact] = useState('4');
    const [meetingTitle, setMeetingTitle] = useState('');
    const [busy, setBusy] = useState(false);

    const requestJson = async (url: string, method: 'POST' | 'PATCH', body: Record<string, unknown>) => {
        setBusy(true);
        try {
            const res = await fetch(url, {
                method,
                headers: buildJsonHeaders(),
                body: JSON.stringify(body),
            });
            if (res.ok) {
                router.reload({ only: ['governance'] });
            }
        } finally {
            setBusy(false);
        }
    };

    const { dora, vsa } = governance.vsa_dora;

    return (
        <AppShell>
            <Head title={`${project.name} · ${t('governanceHub.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                        <ShieldCheck className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>
                            {project.key} · {t('governanceHub.title')}
                        </span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('governanceHub.subtitle')}</p>
                </div>

                {/* DORA 4 Metrics */}
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Gauge className="h-4 w-4" />
                            <span>{t('governanceHub.doraTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="grid gap-4 sm:grid-cols-4">
                        <div className="rounded-md border border-[var(--border-subtle)] p-3">
                            <div className="text-xs text-[var(--text-muted)]">{t('governanceHub.deployFreq')}</div>
                            <div className="text-xl font-semibold">{dora.deployment_frequency_per_day}/day</div>
                        </div>
                        <div className="rounded-md border border-[var(--border-subtle)] p-3">
                            <div className="text-xs text-[var(--text-muted)]">{t('governanceHub.leadTime')}</div>
                            <div className="text-xl font-semibold">{dora.lead_time_for_changes_hours}h</div>
                        </div>
                        <div className="rounded-md border border-[var(--border-subtle)] p-3">
                            <div className="text-xs text-[var(--text-muted)]">{t('governanceHub.changeFailure')}</div>
                            <div className="text-xl font-semibold">{dora.change_failure_rate_pct}%</div>
                        </div>
                        <div className="rounded-md border border-[var(--border-subtle)] p-3">
                            <div className="text-xs text-[var(--text-muted)]">{t('governanceHub.mttr')}</div>
                            <div className="text-xl font-semibold">{dora.mttr_hours}h</div>
                        </div>
                    </CardContent>
                </Card>

                {/* VSA Stage Dwell Times */}
                {vsa.stages.length > 0 && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('governanceHub.vsaTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="flex flex-wrap gap-3">
                            {vsa.stages.map((st) => (
                                <div
                                    key={st.status_id}
                                    className="rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                >
                                    <div className="font-medium">{st.status_name}</div>
                                    <div className="text-xs text-[var(--text-muted)]">
                                        {st.avg_hours}h avg · {st.transitions} transitions
                                    </div>
                                </div>
                            ))}
                        </CardContent>
                    </Card>
                )}

                <div className="grid gap-6 lg:grid-cols-2">
                    {/* Project Lifecycles & Phase Gates */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('governanceHub.lifecyclesTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            <div className="flex gap-2">
                                <Input
                                    value={stageName}
                                    onChange={(e) => setStageName(e.target.value)}
                                    placeholder="e.g. Gate 1: Architecture Sign-off"
                                />
                                <Button
                                    disabled={busy || !stageName.trim()}
                                    onClick={() => {
                                        void requestJson(`/projects/${project.id}/lifecycles`, 'POST', {
                                            name: stageName.trim(),
                                            stage_order: governance.lifecycles.length + 1,
                                            is_gate: true,
                                        });
                                        setStageName('');
                                    }}
                                >
                                    <Plus className="mr-1 h-4 w-4" />
                                    {t('governanceHub.addStage')}
                                </Button>
                            </div>
                            <div className="space-y-2">
                                {governance.lifecycles.map((s) => (
                                    <div
                                        key={s.id}
                                        className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                    >
                                        <div className="flex items-center gap-2">
                                            <span className="font-medium">{s.name}</span>
                                            <Badge variant="outline">{s.status}</Badge>
                                            {s.is_gate && (
                                                <Badge variant={s.gate_status === 'go' ? 'default' : 'outline'}>
                                                    Gate: {s.gate_status}
                                                </Badge>
                                            )}
                                        </div>
                                        {s.is_gate && s.gate_status === 'pending' && (
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() =>
                                                    requestJson(`/projects/${project.id}/lifecycles/${s.id}`, 'PATCH', {
                                                        status: 'completed',
                                                        gate_status: 'go',
                                                    })
                                                }
                                            >
                                                <CheckCircle2 className="mr-1 h-3.5 w-3.5" />
                                                Go
                                            </Button>
                                        )}
                                    </div>
                                ))}
                            </div>
                        </CardContent>
                    </Card>

                    {/* RAID Log */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <ShieldAlert className="h-4 w-4" />
                                <span>{t('governanceHub.raidTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            <div className="grid gap-2 sm:grid-cols-4">
                                <Input
                                    className="sm:col-span-2"
                                    value={raidTitle}
                                    onChange={(e) => setRaidTitle(e.target.value)}
                                    placeholder="Risk or dependency title"
                                />
                                <Select value={raidKind} onValueChange={setRaidKind}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="risk">Risk</SelectItem>
                                        <SelectItem value="assumption">Assumption</SelectItem>
                                        <SelectItem value="issue">Issue</SelectItem>
                                        <SelectItem value="dependency">Dependency</SelectItem>
                                    </SelectContent>
                                </Select>
                                <Button
                                    disabled={busy || !raidTitle.trim()}
                                    onClick={() => {
                                        void requestJson(`/projects/${project.id}/raid`, 'POST', {
                                            kind: raidKind,
                                            title: raidTitle.trim(),
                                            probability: Number(raidProb),
                                            impact: Number(raidImpact),
                                        });
                                        setRaidTitle('');
                                    }}
                                >
                                    <Plus className="mr-1 h-4 w-4" />
                                    {t('governanceHub.addRaid')}
                                </Button>
                            </div>
                            <div className="flex gap-2">
                                <Select value={raidProb} onValueChange={setRaidProb}>
                                    <SelectTrigger className="w-36">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {[1, 2, 3, 4, 5].map((n) => (
                                            <SelectItem key={n} value={String(n)}>
                                                Prob: {n}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Select value={raidImpact} onValueChange={setRaidImpact}>
                                    <SelectTrigger className="w-36">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {[1, 2, 3, 4, 5].map((n) => (
                                            <SelectItem key={n} value={String(n)}>
                                                Impact: {n}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-2">
                                {governance.raid.map((item) => (
                                    <div
                                        key={item.id}
                                        className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                    >
                                        <div>
                                            <div className="font-medium">{item.title}</div>
                                            <div className="text-xs text-[var(--text-muted)]">
                                                {item.kind} · P{item.probability} × I{item.impact}
                                            </div>
                                        </div>
                                        <Badge variant={item.risk_score >= 15 ? 'danger' : 'outline'}>
                                            Score {item.risk_score}
                                        </Badge>
                                    </div>
                                ))}
                            </div>
                        </CardContent>
                    </Card>
                </div>

                {/* Structured Dynamic Meetings */}
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Calendar className="h-4 w-4" />
                            <span>{t('governanceHub.meetingsTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="flex gap-2">
                            <Input
                                value={meetingTitle}
                                onChange={(e) => setMeetingTitle(e.target.value)}
                                placeholder="Weekly PMO Sync"
                            />
                            <Button
                                disabled={busy || !meetingTitle.trim()}
                                onClick={() => {
                                    void requestJson(`/projects/${project.id}/meetings`, 'POST', {
                                        title: meetingTitle.trim(),
                                    });
                                    setMeetingTitle('');
                                }}
                            >
                                <Plus className="mr-1 h-4 w-4" />
                                {t('governanceHub.addMeeting')}
                            </Button>
                        </div>
                        <div className="space-y-3">
                            {governance.meetings.map(({ meeting, agenda_items }) => (
                                <div
                                    key={meeting.id}
                                    className="rounded-md border border-[var(--border-subtle)] p-3 space-y-2"
                                >
                                    <div className="flex items-center justify-between">
                                        <span className="font-medium">{meeting.title}</span>
                                        <Badge variant="outline">{meeting.status}</Badge>
                                    </div>
                                    {agenda_items.map((ag) => (
                                        <div
                                            key={ag.id}
                                            className="flex items-center justify-between rounded bg-[var(--surface-subtle)] px-2.5 py-1.5 text-xs"
                                        >
                                            <span>
                                                [{ag.item_kind}] {ag.title}
                                            </span>
                                            {ag.linked_issue_id ? (
                                                <Badge variant="outline">Issue #{ag.linked_issue_id}</Badge>
                                            ) : (
                                                <Button
                                                    size="sm"
                                                    variant="ghost"
                                                    disabled={busy}
                                                    onClick={() =>
                                                        requestJson(
                                                            `/meeting-agenda/${ag.id}/convert-issue`,
                                                            'POST',
                                                            {},
                                                        )
                                                    }
                                                >
                                                    {t('governanceHub.convertAction')}
                                                </Button>
                                            )}
                                        </div>
                                    ))}
                                </div>
                            ))}
                        </div>
                    </CardContent>
                </Card>
            </div>
        </AppShell>
    );
}
