import { router, usePage } from '@inertiajs/react';
import { CheckCircle2, FileCheck2, Plus, RotateCcw, XCircle } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import type { SharedPageProps, UserSummary } from '@/types/auth';

export interface ApprovalDecisionDto {
    id: number;
    approval_stage_id: number;
    reviewer_id: number;
    decision: string;
    comment: string | null;
}

export interface ApprovalStageDto {
    id: number;
    approval_request_id: number;
    stage_order: number;
    name: string;
    rule_mode: string;
    quorum_count: number;
    status: string;
}

export interface ApprovalRequestDto {
    id: number;
    project_id: number | null;
    entity_type: string;
    entity_id: number;
    title: string;
    description: string | null;
    status: string;
    current_stage: number;
}

export interface ApprovalItemDto {
    request: ApprovalRequestDto;
    stages: {
        stage: ApprovalStageDto;
        decisions: ApprovalDecisionDto[];
    }[];
}

export function GovernanceApprovalsPanel({
    projectId,
    lifecycles,
    members,
    approvals,
    canEdit,
    busy,
    setBusy,
}: {
    projectId: number;
    lifecycles: { id: number; name: string }[];
    members: UserSummary[];
    approvals: ApprovalItemDto[];
    canEdit: boolean;
    busy: boolean;
    setBusy: (b: boolean) => void;
}) {
    const { t } = useTranslation();
    const currentUserId = usePage<SharedPageProps>().props.auth.user?.id ?? null;

    const [createOpen, setCreateOpen] = useState(false);
    const [title, setTitle] = useState('');
    const [stageName, setStageName] = useState('');
    const [ruleMode, setRuleMode] = useState<'all' | 'any' | 'quorum'>('all');
    const [quorumCount, setQuorumCount] = useState('1');
    const [reviewerIds, setReviewerIds] = useState<number[]>(() => (currentUserId ? [currentUserId] : []));

    const memberMap = new Map(members.map((m) => [m.id, m]));

    const toggleReviewer = (uid: number, checked: boolean) => {
        setReviewerIds((prev) =>
            checked ? (prev.includes(uid) ? prev : [...prev, uid]) : prev.filter((id) => id !== uid),
        );
    };

    const handleCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!title.trim() || !stageName.trim() || reviewerIds.length === 0 || busy) return;
        setBusy(true);
        const res = await apiRequest('/approvals', {
            method: 'POST',
            body: {
                project_id: projectId,
                entity_type: 'phase_gate',
                entity_id: lifecycles[0]?.id ?? projectId,
                title: title.trim(),
                stages: [
                    {
                        name: stageName.trim(),
                        rule_mode: ruleMode,
                        quorum_count: Math.max(1, Number.parseInt(quorumCount, 10) || 1),
                        reviewer_ids: reviewerIds,
                    },
                ],
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setCreateOpen(false);
        setTitle('');
        setStageName('');
        setRuleMode('all');
        setQuorumCount('1');
        router.reload({ only: ['approvals'] });
    };

    const handleDecide = async (approvalId: number, decision: 'approved' | 'changes_requested' | 'rejected') => {
        if (busy) return;
        setBusy(true);
        const res = await apiRequest(`/approvals/${approvalId}/decide`, {
            method: 'POST',
            body: { decision },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        router.reload({ only: ['approvals'] });
    };

    const statusBadge = (status: string) => {
        if (status === 'approved') return 'success' as const;
        if (status === 'rejected') return 'danger' as const;
        if (status === 'changes_requested') return 'warning' as const;
        return 'outline' as const;
    };

    return (
        <>
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
                    <CardTitle className="flex items-center gap-2 text-base">
                        <FileCheck2 className="h-4 w-4" />
                        <span>{t('governanceHub.approvalsTitle')}</span>
                    </CardTitle>
                    {canEdit && (
                        <Button
                            type="button"
                            size="sm"
                            disabled={busy}
                            onClick={() => setCreateOpen(true)}
                            data-testid="governance-new-approval"
                        >
                            <Plus className="h-3.5 w-3.5" />
                            <span>{t('governanceHub.newApproval')}</span>
                        </Button>
                    )}
                </CardHeader>
                <CardContent className="space-y-3">
                    {approvals.length === 0 ? (
                        <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                            {t('governanceHub.emptyApprovals')}
                        </p>
                    ) : (
                        approvals.map(({ request, stages }) => {
                            const activeStageEntry = stages.find((s) => s.stage.stage_order === request.current_stage);
                            const canCurrentUserDecide =
                                request.status === 'pending' &&
                                currentUserId !== null &&
                                Boolean(
                                    activeStageEntry?.decisions.some(
                                        (d) => d.reviewer_id === currentUserId && d.decision === 'pending',
                                    ),
                                );

                            return (
                                <div
                                    key={request.id}
                                    className="space-y-2.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3"
                                >
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <span className="font-medium text-sm text-[var(--text-primary)]">
                                                {request.title}
                                            </span>
                                            <Badge variant={statusBadge(request.status)}>{request.status}</Badge>
                                            <Badge variant="outline">{request.entity_type}</Badge>
                                        </div>
                                        {canCurrentUserDecide && (
                                            <div className="flex flex-wrap items-center gap-1.5">
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    disabled={busy}
                                                    onClick={() => void handleDecide(request.id, 'approved')}
                                                >
                                                    <CheckCircle2 className="h-3.5 w-3.5" />
                                                    <span>{t('governanceHub.approveAction')}</span>
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    disabled={busy}
                                                    onClick={() => void handleDecide(request.id, 'changes_requested')}
                                                >
                                                    <RotateCcw className="h-3.5 w-3.5" />
                                                    <span>{t('governanceHub.changesRequestedAction')}</span>
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="destructive"
                                                    disabled={busy}
                                                    onClick={() => void handleDecide(request.id, 'rejected')}
                                                >
                                                    <XCircle className="h-3.5 w-3.5" />
                                                    <span>{t('governanceHub.rejectAction')}</span>
                                                </Button>
                                            </div>
                                        )}
                                    </div>
                                    <div className="space-y-1.5">
                                        {stages.map(({ stage, decisions }) => (
                                            <div
                                                key={stage.id}
                                                className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
                                            >
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <span className="font-medium">
                                                        {stage.stage_order}. {stage.name}
                                                    </span>
                                                    <Badge variant="outline">{stage.rule_mode}</Badge>
                                                    <Badge variant={statusBadge(stage.status)}>{stage.status}</Badge>
                                                </div>
                                                <div className="flex flex-wrap items-center gap-1.5">
                                                    {decisions.map((d) => {
                                                        const reviewer = memberMap.get(d.reviewer_id);
                                                        return (
                                                            <Badge key={d.id} variant={statusBadge(d.decision)}>
                                                                {reviewer ? reviewer.name : `#${d.reviewer_id}`}:{' '}
                                                                {d.decision}
                                                            </Badge>
                                                        );
                                                    })}
                                                </div>
                                            </div>
                                        ))}
                                    </div>
                                </div>
                            );
                        })
                    )}
                </CardContent>
            </Card>

            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('governanceHub.newApproval')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleCreate(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('governanceHub.approvalTitleLabel')}</Label>
                            <Input value={title} onChange={(e) => setTitle(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('governanceHub.stagePlaceholder')}</Label>
                            <Input value={stageName} onChange={(e) => setStageName(e.target.value)} required />
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                            <div className="space-y-1">
                                <Label>{t('governanceHub.ruleModeLabel')}</Label>
                                <Select
                                    value={ruleMode}
                                    onValueChange={(v) => setRuleMode(v as 'all' | 'any' | 'quorum')}
                                >
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="all">all</SelectItem>
                                        <SelectItem value="any">any</SelectItem>
                                        <SelectItem value="quorum">quorum</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            {ruleMode === 'quorum' && (
                                <div className="space-y-1">
                                    <Label>Quorum</Label>
                                    <Input
                                        type="number"
                                        min={1}
                                        value={quorumCount}
                                        onChange={(e) => setQuorumCount(e.target.value)}
                                    />
                                </div>
                            )}
                        </div>
                        <div className="space-y-1.5">
                            <Label>{t('governanceHub.reviewerLabel')}</Label>
                            <div className="max-h-40 space-y-1.5 overflow-y-auto rounded-md border border-[var(--border-subtle)] p-2.5">
                                {members.map((m) => {
                                    const checked = reviewerIds.includes(m.id);
                                    return (
                                        <div key={m.id} className="flex items-center gap-2 text-xs">
                                            <Checkbox
                                                id={`approval-rev-${m.id}`}
                                                checked={checked}
                                                onCheckedChange={(val) => toggleReviewer(m.id, val === true)}
                                            />
                                            <Label htmlFor={`approval-rev-${m.id}`} className="cursor-pointer text-xs">
                                                {m.name} ({m.email})
                                            </Label>
                                        </div>
                                    );
                                })}
                            </div>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                disabled={busy || !title.trim() || !stageName.trim() || reviewerIds.length === 0}
                            >
                                {busy ? t('common.creating') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </>
    );
}
