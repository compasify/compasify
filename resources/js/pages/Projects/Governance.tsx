import { Head, router } from '@inertiajs/react';
import {
    ArrowRight,
    Calendar,
    CheckCircle2,
    Gauge,
    Pencil,
    Plus,
    ShieldAlert,
    ShieldCheck,
    XCircle,
} from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { GovernanceApprovalsPanel } from '@/components/project-tools/GovernanceApprovalsPanel';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { apiRequest } from '@/lib/http';
import type { ProjectApprovalItem } from '@/types/approvals';
import type { Project } from '@/types/org';

interface LifecycleStageDto {
    id: number;
    name: string;
    stage_order: number;
    is_gate: boolean;
    status: string;
    gate_status: string;
}

interface RaidItemDto {
    id: number;
    kind: string;
    title: string;
    probability: number;
    impact: number;
    risk_score: number;
    status: string;
    mitigation_plan: string | null;
}

interface AgendaItemDto {
    id: number;
    title: string;
    item_kind: string;
    linked_issue_id: number | null;
}

interface MeetingRowDto {
    meeting: { id: number; title: string; scheduled_at: string; status: string };
    agenda_items: AgendaItemDto[];
}

interface GovernancePayload {
    lifecycles: LifecycleStageDto[];
    raid: RaidItemDto[];
    meetings: MeetingRowDto[];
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
    canEdit = false,
    canAdminister = false,
    approvals = [],
}: {
    project: Project;
    governance: GovernancePayload;
    canEdit?: boolean;
    canAdminister?: boolean;
    approvals?: ProjectApprovalItem[];
}) {
    const { t } = useTranslation();
    const [stageName, setStageName] = useState('');
    const [raidTitle, setRaidTitle] = useState('');
    const [raidKind, setRaidKind] = useState('risk');
    const [raidProb, setRaidProb] = useState('3');
    const [raidImpact, setRaidImpact] = useState('4');

    const [editingRaid, setEditingRaid] = useState<RaidItemDto | null>(null);
    const [editRaidStatus, setEditRaidStatus] = useState('open');
    const [editRaidProb, setEditRaidProb] = useState('3');
    const [editRaidImpact, setEditRaidImpact] = useState('3');
    const [editRaidMitigation, setEditRaidMitigation] = useState('');

    const [meetingTitle, setMeetingTitle] = useState('');
    const [agendaTitles, setAgendaTitles] = useState<Record<number, string>>({});
    const [agendaKinds, setAgendaKinds] = useState<Record<number, string>>({});
    const [carryoverTargets, setCarryoverTargets] = useState<Record<number, string>>({});

    const [busy, setBusy] = useState(false);

    const mutate = async (
        url: string,
        method: 'POST' | 'PATCH',
        body: Record<string, unknown>,
        onSuccess?: () => void,
    ) => {
        if (busy) return;
        setBusy(true);
        const res = await apiRequest(url, {
            method,
            body,
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        onSuccess?.();
        router.reload({ only: ['governance', 'approvals'] });
    };

    const openEditRaid = (item: RaidItemDto) => {
        setEditingRaid(item);
        setEditRaidStatus(item.status || 'open');
        setEditRaidProb(String(item.probability));
        setEditRaidImpact(String(item.impact));
        setEditRaidMitigation(item.mitigation_plan ?? '');
    };

    const handleSaveRaid = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!editingRaid) return;
        await mutate(
            `/projects/${project.id}/raid/${editingRaid.id}`,
            'PATCH',
            {
                status: editRaidStatus,
                probability: Number(editRaidProb) || 3,
                impact: Number(editRaidImpact) || 3,
                mitigation_plan: editRaidMitigation.trim() || null,
            },
            () => setEditingRaid(null),
        );
    };

    const { dora, vsa } = governance.vsa_dora;

    return (
        <ProjectLayout project={project} tabs activeTab="governance">
            <Head title={`${project.key} · ${t('governanceHub.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-xl font-bold tracking-tight text-[var(--text-primary)]">
                        <ShieldCheck className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('governanceHub.title')}</span>
                    </h1>
                    <p className="text-xs text-[var(--text-muted)]">{t('governanceHub.subtitle')}</p>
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
                        <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3">
                            <div className="text-xs text-[var(--text-muted)]">{t('governanceHub.deployFreq')}</div>
                            <div className="text-xl font-semibold">{dora.deployment_frequency_per_day}/d</div>
                        </div>
                        <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3">
                            <div className="text-xs text-[var(--text-muted)]">{t('governanceHub.leadTime')}</div>
                            <div className="text-xl font-semibold">{dora.lead_time_for_changes_hours}h</div>
                        </div>
                        <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3">
                            <div className="text-xs text-[var(--text-muted)]">{t('governanceHub.changeFailure')}</div>
                            <div className="text-xl font-semibold">{dora.change_failure_rate_pct}%</div>
                        </div>
                        <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3">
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
                                    className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-sm"
                                >
                                    <div className="font-medium text-[var(--text-primary)]">{st.status_name}</div>
                                    <div className="text-xs text-[var(--text-muted)]">
                                        {t('governanceHub.avgHoursLabel', { hours: st.avg_hours })} ·{' '}
                                        {t('governanceHub.transitionsCount', { count: st.transitions })}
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
                            {canAdminister && (
                                <div className="flex gap-2">
                                    <Input
                                        value={stageName}
                                        onChange={(e) => setStageName(e.target.value)}
                                        placeholder={t('governanceHub.stagePlaceholder')}
                                        data-testid="governance-stage-input"
                                    />
                                    <Button
                                        type="button"
                                        disabled={busy || !stageName.trim()}
                                        onClick={() =>
                                            void mutate(
                                                `/projects/${project.id}/lifecycles`,
                                                'POST',
                                                {
                                                    name: stageName.trim(),
                                                    stage_order: governance.lifecycles.length + 1,
                                                    is_gate: true,
                                                },
                                                () => setStageName(''),
                                            )
                                        }
                                        data-testid="governance-stage-add"
                                    >
                                        <Plus className="mr-1 h-4 w-4" />
                                        <span>{t('governanceHub.addStage')}</span>
                                    </Button>
                                </div>
                            )}
                            {governance.lifecycles.length === 0 ? (
                                <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                                    {t('governanceHub.emptyLifecycles')}
                                </p>
                            ) : (
                                <div className="space-y-2">
                                    {governance.lifecycles.map((s) => (
                                        <div
                                            key={s.id}
                                            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-sm"
                                        >
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="font-medium text-[var(--text-primary)]">{s.name}</span>
                                                <Badge variant="outline">{s.status}</Badge>
                                                {s.is_gate && (
                                                    <Badge
                                                        variant={
                                                            s.gate_status === 'go'
                                                                ? 'success'
                                                                : s.gate_status === 'no_go'
                                                                  ? 'danger'
                                                                  : 'outline'
                                                        }
                                                    >
                                                        {s.gate_status === 'go'
                                                            ? t('governanceHub.gateGo')
                                                            : s.gate_status === 'no_go'
                                                              ? t('governanceHub.gateNoGo')
                                                              : t('governanceHub.gatePending')}
                                                    </Badge>
                                                )}
                                            </div>
                                            {canAdminister && (
                                                <div className="flex flex-wrap items-center gap-1.5">
                                                    <Select
                                                        value={s.status}
                                                        disabled={busy}
                                                        onValueChange={(nextStatus) =>
                                                            void mutate(
                                                                `/projects/${project.id}/lifecycles/${s.id}`,
                                                                'PATCH',
                                                                { status: nextStatus },
                                                            )
                                                        }
                                                    >
                                                        <SelectTrigger className="h-7 w-32 text-xs">
                                                            <SelectValue />
                                                        </SelectTrigger>
                                                        <SelectContent>
                                                            <SelectItem value="not_started">not_started</SelectItem>
                                                            <SelectItem value="in_progress">
                                                                {t('governanceHub.statusInProgress')}
                                                            </SelectItem>
                                                            <SelectItem value="completed">completed</SelectItem>
                                                            <SelectItem value="blocked">
                                                                {t('governanceHub.statusBlocked')}
                                                            </SelectItem>
                                                        </SelectContent>
                                                    </Select>
                                                    {s.is_gate && s.gate_status !== 'go' && (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            disabled={busy}
                                                            onClick={() =>
                                                                void mutate(
                                                                    `/projects/${project.id}/lifecycles/${s.id}`,
                                                                    'PATCH',
                                                                    { status: 'completed', gate_status: 'go' },
                                                                )
                                                            }
                                                        >
                                                            <CheckCircle2 className="mr-1 h-3.5 w-3.5" />
                                                            <span>{t('governanceHub.gateGo')}</span>
                                                        </Button>
                                                    )}
                                                    {s.is_gate && s.gate_status !== 'no_go' && (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="ghost"
                                                            className="text-[var(--danger-fg)]"
                                                            disabled={busy}
                                                            onClick={() =>
                                                                void mutate(
                                                                    `/projects/${project.id}/lifecycles/${s.id}`,
                                                                    'PATCH',
                                                                    { status: 'blocked', gate_status: 'no_go' },
                                                                )
                                                            }
                                                        >
                                                            <XCircle className="mr-1 h-3.5 w-3.5" />
                                                            <span>{t('governanceHub.gateNoGo')}</span>
                                                        </Button>
                                                    )}
                                                </div>
                                            )}
                                        </div>
                                    ))}
                                </div>
                            )}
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
                            {canEdit && (
                                <>
                                    <div className="grid gap-2 sm:grid-cols-4">
                                        <Input
                                            className="sm:col-span-2"
                                            value={raidTitle}
                                            onChange={(e) => setRaidTitle(e.target.value)}
                                            placeholder={t('governanceHub.raidPlaceholder')}
                                            data-testid="governance-raid-input"
                                        />
                                        <Select value={raidKind} onValueChange={setRaidKind}>
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="risk">risk</SelectItem>
                                                <SelectItem value="assumption">assumption</SelectItem>
                                                <SelectItem value="issue">issue</SelectItem>
                                                <SelectItem value="dependency">dependency</SelectItem>
                                            </SelectContent>
                                        </Select>
                                        <Button
                                            type="button"
                                            disabled={busy || !raidTitle.trim()}
                                            onClick={() =>
                                                void mutate(
                                                    `/projects/${project.id}/raid`,
                                                    'POST',
                                                    {
                                                        kind: raidKind,
                                                        title: raidTitle.trim(),
                                                        probability: Number(raidProb),
                                                        impact: Number(raidImpact),
                                                    },
                                                    () => setRaidTitle(''),
                                                )
                                            }
                                            data-testid="governance-raid-add"
                                        >
                                            <Plus className="mr-1 h-4 w-4" />
                                            <span>{t('governanceHub.addRaid')}</span>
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
                                                        {t('governanceHub.probShort')}: {n}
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
                                                        {t('governanceHub.impactShort')}: {n}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                </>
                            )}
                            {governance.raid.length === 0 ? (
                                <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                                    {t('governanceHub.emptyRaid')}
                                </p>
                            ) : (
                                <div className="space-y-2">
                                    {governance.raid.map((item) => (
                                        <div
                                            key={item.id}
                                            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-sm"
                                        >
                                            <div className="min-w-0">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <span className="font-medium text-[var(--text-primary)]">
                                                        {item.title}
                                                    </span>
                                                    <Badge variant="outline">{item.status}</Badge>
                                                </div>
                                                <div className="text-xs text-[var(--text-muted)]">
                                                    {item.kind} · {t('governanceHub.probShort')} {item.probability} ×{' '}
                                                    {t('governanceHub.impactShort')} {item.impact}
                                                </div>
                                                {item.mitigation_plan && (
                                                    <p className="mt-1 text-xs text-[var(--text-secondary)]">
                                                        {item.mitigation_plan}
                                                    </p>
                                                )}
                                            </div>
                                            <div className="flex items-center gap-2">
                                                <Badge variant={item.risk_score >= 15 ? 'danger' : 'outline'}>
                                                    {t('governanceHub.riskScoreLabel')}: {item.risk_score}
                                                </Badge>
                                                {canEdit && (
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        className="h-7 w-7"
                                                        disabled={busy}
                                                        onClick={() => openEditRaid(item)}
                                                        aria-label={t('common.edit')}
                                                    >
                                                        <Pencil className="h-3.5 w-3.5" />
                                                    </Button>
                                                )}
                                            </div>
                                        </div>
                                    ))}
                                </div>
                            )}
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
                        {canEdit && (
                            <div className="flex gap-2">
                                <Input
                                    value={meetingTitle}
                                    onChange={(e) => setMeetingTitle(e.target.value)}
                                    placeholder={t('governanceHub.meetingPlaceholder')}
                                    data-testid="governance-meeting-input"
                                />
                                <Button
                                    type="button"
                                    disabled={busy || !meetingTitle.trim()}
                                    onClick={() =>
                                        void mutate(
                                            `/projects/${project.id}/meetings`,
                                            'POST',
                                            { title: meetingTitle.trim() },
                                            () => setMeetingTitle(''),
                                        )
                                    }
                                    data-testid="governance-meeting-add"
                                >
                                    <Plus className="mr-1 h-4 w-4" />
                                    <span>{t('governanceHub.addMeeting')}</span>
                                </Button>
                            </div>
                        )}
                        {governance.meetings.length === 0 ? (
                            <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                                {t('governanceHub.emptyMeetings')}
                            </p>
                        ) : (
                            <div className="space-y-3">
                                {governance.meetings.map(({ meeting, agenda_items }) => {
                                    const otherMeetings = governance.meetings.filter(
                                        (m) => m.meeting.id !== meeting.id,
                                    );
                                    const targetId =
                                        carryoverTargets[meeting.id] ??
                                        (otherMeetings[0] ? String(otherMeetings[0].meeting.id) : '');
                                    const newAgendaTitle = agendaTitles[meeting.id] ?? '';
                                    const newAgendaKind = agendaKinds[meeting.id] ?? 'topic';

                                    return (
                                        <div
                                            key={meeting.id}
                                            className="space-y-3 rounded-md border border-[var(--border-subtle)] p-3"
                                        >
                                            <div className="flex flex-wrap items-center justify-between gap-2">
                                                <div className="flex items-center gap-2">
                                                    <span className="font-medium text-[var(--text-primary)]">
                                                        {meeting.title}
                                                    </span>
                                                    <Badge variant="outline">{meeting.status}</Badge>
                                                </div>
                                                {canEdit && otherMeetings.length > 0 && agenda_items.length > 0 && (
                                                    <div className="flex flex-wrap items-center gap-1.5">
                                                        <Select
                                                            value={targetId}
                                                            onValueChange={(val) =>
                                                                setCarryoverTargets((prev) => ({
                                                                    ...prev,
                                                                    [meeting.id]: val,
                                                                }))
                                                            }
                                                        >
                                                            <SelectTrigger className="h-7 w-44 text-xs">
                                                                <SelectValue
                                                                    placeholder={t(
                                                                        'governanceHub.carryoverTargetLabel',
                                                                    )}
                                                                />
                                                            </SelectTrigger>
                                                            <SelectContent>
                                                                {otherMeetings.map((om) => (
                                                                    <SelectItem
                                                                        key={om.meeting.id}
                                                                        value={String(om.meeting.id)}
                                                                    >
                                                                        {om.meeting.title}
                                                                    </SelectItem>
                                                                ))}
                                                            </SelectContent>
                                                        </Select>
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            disabled={busy || !targetId}
                                                            onClick={() =>
                                                                void mutate(
                                                                    `/projects/${project.id}/meetings/${meeting.id}/carryover`,
                                                                    'POST',
                                                                    { target_meeting_id: Number(targetId) },
                                                                )
                                                            }
                                                        >
                                                            <ArrowRight className="mr-1 h-3.5 w-3.5" />
                                                            <span>{t('governanceHub.carryoverButton')}</span>
                                                        </Button>
                                                    </div>
                                                )}
                                            </div>

                                            <div className="space-y-1.5">
                                                {agenda_items.map((ag) => (
                                                    <div
                                                        key={ag.id}
                                                        className="flex flex-wrap items-center justify-between gap-2 rounded bg-[var(--bg-subtle)] px-2.5 py-1.5 text-xs"
                                                    >
                                                        <span>
                                                            [{ag.item_kind}] {ag.title}
                                                        </span>
                                                        {ag.linked_issue_id ? (
                                                            <Badge variant="outline">
                                                                {t('agentFleetHub.issueLabel')} #{ag.linked_issue_id}
                                                            </Badge>
                                                        ) : (
                                                            canEdit && (
                                                                <Button
                                                                    type="button"
                                                                    size="sm"
                                                                    variant="ghost"
                                                                    disabled={busy}
                                                                    onClick={() =>
                                                                        void mutate(
                                                                            `/meeting-agenda/${ag.id}/convert-issue`,
                                                                            'POST',
                                                                            {},
                                                                        )
                                                                    }
                                                                >
                                                                    {t('governanceHub.convertAction')}
                                                                </Button>
                                                            )
                                                        )}
                                                    </div>
                                                ))}
                                            </div>

                                            {canEdit && (
                                                <div className="flex flex-wrap gap-2">
                                                    <Input
                                                        value={newAgendaTitle}
                                                        onChange={(e) =>
                                                            setAgendaTitles((prev) => ({
                                                                ...prev,
                                                                [meeting.id]: e.target.value,
                                                            }))
                                                        }
                                                        placeholder={t('governanceHub.agendaItemPlaceholder')}
                                                        className="h-8 flex-1 text-xs"
                                                    />
                                                    <Select
                                                        value={newAgendaKind}
                                                        onValueChange={(val) =>
                                                            setAgendaKinds((prev) => ({
                                                                ...prev,
                                                                [meeting.id]: val,
                                                            }))
                                                        }
                                                    >
                                                        <SelectTrigger className="h-8 w-36 text-xs">
                                                            <SelectValue />
                                                        </SelectTrigger>
                                                        <SelectContent>
                                                            <SelectItem value="topic">
                                                                {t('governanceHub.itemKindTopic')}
                                                            </SelectItem>
                                                            <SelectItem value="decision">
                                                                {t('governanceHub.itemKindDecision')}
                                                            </SelectItem>
                                                            <SelectItem value="action_item">
                                                                {t('governanceHub.itemKindAction')}
                                                            </SelectItem>
                                                            <SelectItem value="backlog">
                                                                {t('governanceHub.itemKindBacklog')}
                                                            </SelectItem>
                                                        </SelectContent>
                                                    </Select>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        className="h-8"
                                                        disabled={busy || !newAgendaTitle.trim()}
                                                        onClick={() =>
                                                            void mutate(
                                                                `/projects/${project.id}/meetings/${meeting.id}/agenda`,
                                                                'POST',
                                                                {
                                                                    title: newAgendaTitle.trim(),
                                                                    item_kind: newAgendaKind,
                                                                },
                                                                () =>
                                                                    setAgendaTitles((prev) => ({
                                                                        ...prev,
                                                                        [meeting.id]: '',
                                                                    })),
                                                            )
                                                        }
                                                    >
                                                        <Plus className="mr-1 h-3.5 w-3.5" />
                                                        <span>{t('governanceHub.addAgendaItem')}</span>
                                                    </Button>
                                                </div>
                                            )}
                                        </div>
                                    );
                                })}
                            </div>
                        )}
                    </CardContent>
                </Card>

                <GovernanceApprovalsPanel
                    projectId={project.id}
                    gates={governance.lifecycles.filter((stage) => stage.is_gate)}
                    approvals={approvals}
                    canEdit={canEdit}
                    canAdminister={canAdminister}
                    busy={busy}
                    setBusy={setBusy}
                />
            </div>

            <Dialog open={editingRaid !== null} onOpenChange={(o) => !o && setEditingRaid(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{editingRaid?.title}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleSaveRaid(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('governanceHub.raidStatusLabel')}</Label>
                            <Select value={editRaidStatus} onValueChange={setEditRaidStatus}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="open">open</SelectItem>
                                    <SelectItem value="mitigating">mitigating</SelectItem>
                                    <SelectItem value="accepted">accepted</SelectItem>
                                    <SelectItem value="closed">closed</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                            <div className="space-y-1">
                                <Label>{t('governanceHub.probShort')}</Label>
                                <Select value={editRaidProb} onValueChange={setEditRaidProb}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {[1, 2, 3, 4, 5].map((n) => (
                                            <SelectItem key={n} value={String(n)}>
                                                {n}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('governanceHub.impactShort')}</Label>
                                <Select value={editRaidImpact} onValueChange={setEditRaidImpact}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {[1, 2, 3, 4, 5].map((n) => (
                                            <SelectItem key={n} value={String(n)}>
                                                {n}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('governanceHub.mitigationPlaceholder')}</Label>
                            <Textarea
                                rows={3}
                                value={editRaidMitigation}
                                onChange={(e) => setEditRaidMitigation(e.target.value)}
                                placeholder={t('governanceHub.mitigationPlaceholder')}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setEditingRaid(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={busy}>
                                {busy ? t('common.saving') : t('governanceHub.updateRaid')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
