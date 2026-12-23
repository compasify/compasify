import { router, usePage } from '@inertiajs/react';
import { FileCheck2, Plus, X } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { ApprovalDecisionForm } from '@/components/approvals/ApprovalDecisionForm';
import { ApprovalDueDate } from '@/components/approvals/ApprovalDueDate';
import { ApprovalHistory } from '@/components/approvals/ApprovalHistory';
import { ApprovalSentFacts } from '@/components/approvals/ApprovalSentFacts';
import { ApprovalOutcomeBadge, ApprovalSteps } from '@/components/approvals/ApprovalSteps';
import { ApproverPreview, PreviewStatus } from '@/components/approvals/ApproverPreview';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { dueAtFromDay, today } from '@/components/approvals/due';
import { approvalTypeLabel } from '@/components/approvals/labels';
import { PersonChip } from '@/components/approvals/PersonChip';
import { ReviewerPicker } from '@/components/approvals/ReviewerPicker';
import { refusalText } from '@/components/approvals/refusals';
import { changedPreview, choicesOf, useApproverPreview } from '@/components/approvals/useApproverPreview';
import { approvalsChanged } from '@/components/approvals/useWaitingApprovals';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import type { ApprovalRule, ApprovalVerdict, ProjectApprovalItem, ReviewerOption } from '@/types/approvals';
import type { SharedPageProps } from '@/types/auth';

export function GovernanceApprovalsPanel({
    projectId,
    gates,
    approvals,
    canEdit,
    canAdminister,
    busy,
    setBusy,
}: {
    projectId: number;
    /** The project's phase gates; only these can be sent for approval. */
    gates: { id: number; name: string }[];
    approvals: ProjectApprovalItem[];
    canEdit: boolean;
    canAdminister: boolean;
    busy: boolean;
    setBusy: (b: boolean) => void;
}) {
    const { t } = useTranslation();
    const currentUserId = usePage<SharedPageProps>().props.auth.user?.id ?? null;

    const [createOpen, setCreateOpen] = useState(false);
    const [gateId, setGateId] = useState('');
    const [title, setTitle] = useState('');
    const [dueDay, setDueDay] = useState('');
    const [stepName, setStepName] = useState('');
    const [rule, setRule] = useState<ApprovalRule>('all');
    const [requiredCount, setRequiredCount] = useState('1');
    const [reviewers, setReviewers] = useState<ReviewerOption[]>([]);
    const [cancelling, setCancelling] = useState<number | null>(null);

    // With one gate there is nothing to choose.
    const selectedGate = gateId || (gates.length === 1 ? String(gates[0].id) : '');
    // Every gate follows the project's flow, so the first one tells which form to show until one is chosen.
    const previewGate = selectedGate || (gates[0] ? String(gates[0].id) : '');
    const approvers = useApproverPreview('phase_gate', createOpen && previewGate ? Number(previewGate) : null);
    const flowDecides = approvers.preview?.configured === true;
    const reviewersUrl = `/approvals/reviewers?entity_type=phase_gate&entity_id=${selectedGate}`;
    const required = Number.parseInt(requiredCount, 10) || 0;
    const ready =
        selectedGate !== '' &&
        title.trim() !== '' &&
        approvers.ready &&
        (flowDecides ||
            (stepName.trim() !== '' &&
                reviewers.length > 0 &&
                (rule !== 'quorum' || (required >= 1 && required <= reviewers.length))));

    /** Sends a change and reloads either way, so that actions which no longer apply disappear. */
    const change = async (url: string, method: 'POST' | 'PATCH' | 'DELETE', body?: unknown) => {
        if (busy) return null;
        setBusy(true);
        const res = await apiRequest<{ auto_transition_failed?: boolean }>(url, {
            method,
            body,
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        const changed = changedPreview(res.status, res.data);
        if (changed) {
            approvers.show(changed);
            if (changed.configured && !flowDecides) {
                approvers.setChoices(choicesOf(reviewers, changed, currentUserId));
            }
            toast.warning(t('approvalPreview.changed'));
            return null;
        }
        if (res.ok) approvalsChanged();
        else toast.error(res.error ? refusalText(res.error, t) : t('errors.serverErrorTitle'));
        router.reload({ only: ['approvals', 'governance'] });
        return res.ok ? (res.data ?? {}) : null;
    };

    const handleCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!ready) return;
        const created = await change('/approvals', 'POST', {
            project_id: projectId,
            entity_type: 'phase_gate',
            entity_id: Number(selectedGate),
            title: title.trim(),
            due_at: dueAtFromDay(dueDay),
            ...(flowDecides
                ? {}
                : {
                      stages: [
                          {
                              name: stepName.trim(),
                              rule_mode: rule,
                              quorum_count: rule === 'quorum' ? required : 1,
                              reviewer_ids: reviewers.map((user) => user.id),
                          },
                      ],
                  }),
            ...approvers.body,
        });
        if (!created) return;
        setCreateOpen(false);
        setGateId('');
        setTitle('');
        setDueDay('');
        setStepName('');
        setRule('all');
        setRequiredCount('1');
        setReviewers([]);
    };

    const handleDecide = async (
        approvalId: number,
        decision: ApprovalVerdict,
        comment: string | null,
        onBehalf: boolean,
    ): Promise<boolean> => {
        const decided = await change(`/approvals/${approvalId}/decide`, 'POST', {
            decision,
            comment,
            ...(onBehalf ? { override: true } : {}),
        });
        if (decided?.auto_transition_failed) toast.warning(t('governanceHub.transitionFailedToast'));
        return decided !== null;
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
                            className="max-sm:h-11"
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
                        approvals.map((item) => {
                            const { request } = item;
                            const gate =
                                request.entity_type === 'phase_gate'
                                    ? gates.find((entry) => entry.id === request.entity_id)
                                    : undefined;
                            return (
                                <div
                                    key={request.id}
                                    id={`approval-${request.id}`}
                                    className="min-w-0 scroll-mt-20 space-y-2.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 target:border-[var(--accent-primary)]"
                                    data-testid={`governance-approval-${request.id}`}
                                >
                                    <div className="flex flex-wrap items-center gap-2">
                                        <span className="min-w-0 text-sm font-medium wrap-anywhere text-[var(--text-primary)]">
                                            {request.title}
                                        </span>
                                        <ApprovalOutcomeBadge outcome={request.status} />
                                        <Badge variant="outline">
                                            {approvalTypeLabel(request.entity_type, t)}
                                            {gate ? `: ${gate.name}` : ''}
                                        </Badge>
                                        <ApprovalDueDate
                                            dueAt={request.due_at}
                                            open={request.status === 'pending'}
                                            busy={busy}
                                            onChange={
                                                item.can_change_approvers
                                                    ? (dueAt) =>
                                                          void change(`/approvals/${request.id}/approvers`, 'PATCH', {
                                                              due_at: dueAt,
                                                          })
                                                    : undefined
                                            }
                                        />
                                    </div>
                                    {item.requested_by && (
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('governanceHub.sentBy', { name: item.requested_by.name })}
                                        </p>
                                    )}
                                    {request.description && (
                                        <p className="text-xs wrap-anywhere text-[var(--text-secondary)]">
                                            {request.description}
                                        </p>
                                    )}
                                    <ApprovalSentFacts
                                        entityType={request.entity_type}
                                        meta={request.subject_meta}
                                        changed={item.has_newer_changes}
                                    />
                                    <ApprovalSteps
                                        steps={item.steps}
                                        closed={request.status !== 'pending'}
                                        changes={
                                            item.can_change_approvers
                                                ? {
                                                      searchUrl: `/approvals/reviewers?approval_id=${request.id}`,
                                                      busy,
                                                      onAdd: (step, userId) =>
                                                          void change(`/approvals/${request.id}/approvers`, 'PATCH', {
                                                              add: [userId],
                                                              stage_order: step.stage_order,
                                                          }),
                                                      onRemove: (step, userId) =>
                                                          void change(`/approvals/${request.id}/approvers`, 'PATCH', {
                                                              remove: [userId],
                                                              stage_order: step.stage_order,
                                                          }),
                                                  }
                                                : undefined
                                        }
                                    />
                                    <ApprovalDecisionForm
                                        canDecide={item.can_decide}
                                        canOverride={item.can_override}
                                        allowReject
                                        handOver={{
                                            steps: item.steps,
                                            from: item.hand_over_steps,
                                            searchUrl: `/approvals/reviewers?approval_id=${request.id}`,
                                            requesterId: request.requester_id,
                                            onHandOver: async (stepNumber, userId, comment) => {
                                                const done = await change(
                                                    `/approvals/${request.id}/hand-over`,
                                                    'POST',
                                                    { stage_order: stepNumber, user_id: userId, comment },
                                                );
                                                if (done) toast.success(t('approvalReview.handedOverToast'));
                                                return done !== null;
                                            },
                                        }}
                                        busy={busy}
                                        onDecide={(verdict, comment, onBehalf) =>
                                            handleDecide(request.id, verdict, comment, onBehalf)
                                        }
                                    />
                                    <div className="flex flex-wrap items-start justify-between gap-2">
                                        <details className="min-w-0 flex-1 text-xs">
                                            <summary className="cursor-pointer py-1 font-medium text-[var(--text-secondary)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none">
                                                {t('approvalReview.history')}
                                            </summary>
                                            <div className="pt-1.5">
                                                <ApprovalHistory events={item.events} steps={item.steps} />
                                            </div>
                                        </details>
                                        {item.can_cancel && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="text-[var(--danger-fg)] max-sm:h-11"
                                                disabled={busy}
                                                onClick={() => setCancelling(request.id)}
                                                data-testid="approval-cancel"
                                            >
                                                <X className="h-3.5 w-3.5" />
                                                {t('approvalReview.cancelRequest')}
                                            </Button>
                                        )}
                                    </div>
                                </div>
                            );
                        })
                    )}
                </CardContent>
            </Card>

            <ConfirmDialog
                open={cancelling !== null}
                onOpenChange={(next) => !next && setCancelling(null)}
                title={t('approvalReview.cancelTitle')}
                description={t('approvalReview.cancelDesc')}
                confirmLabel={t('approvalReview.cancelRequest')}
                cancelLabel={t('approvalReview.keepRequest')}
                destructive
                onConfirm={() => void change(`/approvals/${cancelling}`, 'DELETE')}
            />

            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent
                    className="max-w-md"
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('governanceHub.newApproval')}</DialogTitle>
                        </DialogHeader>
                    }
                >
                    {gates.length === 0 ? (
                        <p className="text-sm text-[var(--text-secondary)]" data-testid="governance-no-gate">
                            {canAdminister ? t('governanceHub.noGateAdmin') : t('governanceHub.noGateMember')}
                        </p>
                    ) : (
                        <form onSubmit={(e) => void handleCreate(e)} className="space-y-3">
                            <div className="space-y-1">
                                <Label htmlFor="approval-gate">{t('governanceHub.typePhaseGate')}</Label>
                                <Select value={selectedGate} onValueChange={setGateId}>
                                    <SelectTrigger id="approval-gate" data-testid="governance-approval-gate">
                                        <SelectValue placeholder={t('governanceHub.chooseGate')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {gates.map((gate) => (
                                            <SelectItem key={gate.id} value={String(gate.id)}>
                                                {gate.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="approval-title">{t('governanceHub.approvalTitleLabel')}</Label>
                                <Input
                                    id="approval-title"
                                    value={title}
                                    maxLength={200}
                                    onChange={(e) => setTitle(e.target.value)}
                                    required
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="approval-due">{t('docs.approvals.dueDateLabel')}</Label>
                                <Input
                                    id="approval-due"
                                    type="date"
                                    min={today()}
                                    value={dueDay}
                                    onChange={(e) => setDueDay(e.target.value)}
                                />
                            </div>
                            {!approvers.preview ? (
                                <PreviewStatus error={approvers.error} onRetry={() => void approvers.reload()} />
                            ) : flowDecides ? (
                                <div className="space-y-1.5">
                                    <p className="text-sm font-medium text-[var(--text-primary)]">
                                        {t('approvalPreview.title')}
                                    </p>
                                    <ApproverPreview
                                        preview={approvers.preview}
                                        choices={approvers.choices}
                                        onChoose={approvers.setChoices}
                                        searchUrl={reviewersUrl}
                                        currentUserId={currentUserId}
                                        disabled={busy || selectedGate === ''}
                                    />
                                </div>
                            ) : (
                                <>
                                    <div className="space-y-1">
                                        <Label htmlFor="approval-step">{t('governanceHub.stepNameLabel')}</Label>
                                        <Input
                                            id="approval-step"
                                            value={stepName}
                                            placeholder={t('governanceHub.stepNamePlaceholder')}
                                            onChange={(e) => setStepName(e.target.value)}
                                            required
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="approval-rule">{t('governanceHub.ruleModeLabel')}</Label>
                                        <Select value={rule} onValueChange={(value) => setRule(value as ApprovalRule)}>
                                            <SelectTrigger id="approval-rule">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="all">{t('approvalReview.ruleAll')}</SelectItem>
                                                <SelectItem value="any">{t('approvalReview.ruleAny')}</SelectItem>
                                                <SelectItem value="quorum">
                                                    {t('governanceHub.ruleSetNumber')}
                                                </SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </div>
                                    {rule === 'quorum' && (
                                        <div className="space-y-1">
                                            <Label htmlFor="approval-required">
                                                {t('governanceHub.requiredCountLabel')}
                                            </Label>
                                            <Input
                                                id="approval-required"
                                                type="number"
                                                min={1}
                                                max={Math.max(1, reviewers.length)}
                                                value={requiredCount}
                                                onChange={(e) => setRequiredCount(e.target.value)}
                                            />
                                        </div>
                                    )}
                                    <div className="space-y-1.5">
                                        <Label>{t('governanceHub.reviewerLabel')}</Label>
                                        <div className="flex flex-wrap items-center gap-1.5">
                                            {reviewers.map((user) => (
                                                <PersonChip
                                                    key={user.id}
                                                    name={user.name}
                                                    onRemove={() =>
                                                        setReviewers((prev) =>
                                                            prev.filter((other) => other.id !== user.id),
                                                        )
                                                    }
                                                />
                                            ))}
                                            <ReviewerPicker
                                                searchUrl={reviewersUrl}
                                                excludeIds={reviewers.map((user) => user.id)}
                                                onSelect={(user) => setReviewers((prev) => [...prev, user])}
                                                label={t('approvalReview.addReviewer')}
                                                disabled={selectedGate === ''}
                                                testId="governance-pick-reviewers"
                                            />
                                        </div>
                                    </div>
                                </>
                            )}
                            <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                                <Button type="button" variant="ghost" onClick={() => setCreateOpen(false)}>
                                    {t('common.cancel')}
                                </Button>
                                <Button
                                    type="submit"
                                    disabled={busy || !ready}
                                    data-testid="governance-approval-submit"
                                >
                                    {busy ? t('common.creating') : t('common.create')}
                                </Button>
                            </div>
                        </form>
                    )}
                </DialogContent>
            </Dialog>
        </>
    );
}
