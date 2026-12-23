import { AlertTriangle, BadgeCheck, CheckCircle2, GitCompare, History, ShieldCheck, X } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { ApprovalDecisionForm } from '@/components/approvals/ApprovalDecisionForm';
import { ApprovalDueDate } from '@/components/approvals/ApprovalDueDate';
import { ApprovalHistory } from '@/components/approvals/ApprovalHistory';
import { ApprovalOutcomeBadge, ApprovalSteps } from '@/components/approvals/ApprovalSteps';
import { ApproverPreview, PreviewStatus } from '@/components/approvals/ApproverPreview';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { dayFromDueAt, dueAtFromDay, stillAhead, today } from '@/components/approvals/due';
import { PersonChip } from '@/components/approvals/PersonChip';
import { ReviewerPicker } from '@/components/approvals/ReviewerPicker';
import { refusalText } from '@/components/approvals/refusals';
import { changedPreview, choicesFrom, choicesOf, useApproverPreview } from '@/components/approvals/useApproverPreview';
import { approvalsChanged } from '@/components/approvals/useWaitingApprovals';
import { SubmittedVersionDialog, type SubmittedView } from '@/components/docs/SubmittedVersionDialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Separator } from '@/components/ui/separator';
import { useTranslation } from '@/i18n';
import { docsRequest, isUntitled } from '@/lib/docsApi';
import type { ApprovalVerdict, ReviewerOption } from '@/types/approvals';
import type {
    PageApprovalDto,
    PageApprovalStatus,
    PageApprovalsResponse,
    PageDto,
    PageVerificationStatus,
    PublishDraft,
} from '@/types/docs';

export function ApprovalStatusBadge({
    status,
    editedAfterApproval,
}: {
    status?: PageApprovalStatus;
    editedAfterApproval?: boolean;
}) {
    const { t } = useTranslation();
    if (!status || status === 'draft') {
        return <Badge variant="outline">{t('docs.approvals.statusDraft')}</Badge>;
    }
    if (status === 'in_review') {
        return <Badge variant="primary">{t('docs.approvals.statusInReview')}</Badge>;
    }
    if (status === 'changes_requested') {
        return <Badge variant="warning">{t('docs.approvals.statusChangesRequested')}</Badge>;
    }
    return (
        <span className="inline-flex items-center gap-1">
            <Badge variant="success">
                <CheckCircle2 className="h-3 w-3" />
                {t('docs.approvals.statusApproved')}
            </Badge>
            {editedAfterApproval && (
                <Badge variant="warning" data-testid="edited-after-approval-badge">
                    {t('docs.approvals.editedAfterApproval')}
                </Badge>
            )}
        </span>
    );
}

export function VerificationStatusBadge({ status }: { status?: PageVerificationStatus }) {
    const { t } = useTranslation();
    if (status === 'verified') {
        return (
            <Badge variant="success" data-testid="page-verified-badge">
                <BadgeCheck className="h-3 w-3" />
                {t('docs.verification.verifiedBadge')}
            </Badge>
        );
    }
    if (status === 'needs_review') {
        return (
            <Badge variant="warning" data-testid="page-needs-review-badge">
                <AlertTriangle className="h-3 w-3" />
                {t('docs.verification.needsReviewBadge')}
            </Badge>
        );
    }
    return null;
}

export function PageApprovalPanel({
    open,
    onOpenChange,
    page,
    currentUserId,
    canManage,
    isGuest = false,
    defaultVerifyDays = 90,
    initialApproval = null,
    publish = null,
    onPageGovernanceUpdated,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    page: PageDto;
    currentUserId: number | null;
    canManage: boolean;
    isGuest?: boolean;
    defaultVerifyDays?: number;
    initialApproval?: PageApprovalDto | null;
    /** Set when what is sent from here is to be published once approved. */
    publish?: PublishDraft | null;
    onPageGovernanceUpdated: (patch: Partial<PageDto>, approval?: PageApprovalDto | null) => void;
}) {
    const { t, locale } = useTranslation();
    const [loaded, setLoaded] = useState(false);
    const [activeApproval, setActiveApproval] = useState<PageApprovalDto | null>(initialApproval);
    const [history, setHistory] = useState<PageApprovalDto[]>([]);
    const [canSubmit, setCanSubmit] = useState(false);
    const [busy, setBusy] = useState(false);
    const [versionView, setVersionView] = useState<SubmittedView | null>(null);
    const [confirming, setConfirming] = useState<'cancel' | 'resubmit' | null>(null);

    // Request approval form
    const [selectedReviewers, setSelectedReviewers] = useState<ReviewerOption[]>([]);
    const [dueAt, setDueAt] = useState('');
    const [note, setNote] = useState('');
    const formRef = useRef<HTMLFormElement>(null);
    const approvers = useApproverPreview('page', open && loaded && canSubmit && !isGuest ? page.id : null);
    const flowDecides = approvers.preview?.configured === true;

    // Verification form
    const [verifyDays, setVerifyDays] = useState<string>(String(defaultVerifyDays || 90));
    const [verifying, setVerifying] = useState(false);

    const reviewersUrl = `/docs/${page.id}/approvals/reviewers`;
    const onUpdatedRef = useRef(onPageGovernanceUpdated);
    onUpdatedRef.current = onPageGovernanceUpdated;

    // While the panel is open the request on screen only changes when this panel reloads it, so
    // that a decision is never sent for a version that slid into place unseen.
    useEffect(() => {
        if (!open) {
            setActiveApproval(initialApproval);
            setLoaded(false);
            setVersionView(null);
            setConfirming(null);
        }
    }, [open, initialApproval]);

    const apply = useCallback((data: PageApprovalsResponse) => {
        setActiveApproval(data.active);
        setHistory(data.history ?? []);
        setCanSubmit(data.can_submit);
        setLoaded(true);
        onUpdatedRef.current(
            { approval_status: data.approval_status, edited_after_approval: data.edited_after_approval },
            data.active,
        );
    }, []);

    const loadApprovals = useCallback(async () => {
        const res = await docsRequest<PageApprovalsResponse>('GET', `/docs/${page.id}/approvals`);
        if (res.ok && res.data) {
            apply(res.data);
            return res.data;
        }
        setLoaded(true);
        toast.error(res.message ?? t('docs.errors.generic'));
        return null;
    }, [page.id, apply, t]);

    useEffect(() => {
        if (open && !isGuest) {
            void loadApprovals();
        }
    }, [open, isGuest, loadApprovals]);

    const refusal = (message: string | null) => (message ? refusalText(message, t) : t('docs.errors.generic'));

    const change = async (
        method: 'POST' | 'PATCH' | 'DELETE',
        path: string,
        body: unknown,
        success: string,
    ): Promise<boolean> => {
        if (busy) return false;
        setBusy(true);
        const res = await docsRequest<PageApprovalsResponse>(method, `/docs/${page.id}/approvals${path}`, body);
        setBusy(false);
        if (res.ok && res.data) {
            apply(res.data);
            approvalsChanged();
            toast.success(success);
            return true;
        }
        toast.error(refusal(res.message));
        await loadApprovals();
        return false;
    };

    const send = async (body: Record<string, unknown>, success: string): Promise<boolean> => {
        if (busy) return false;
        setBusy(true);
        const res = await docsRequest<PageApprovalsResponse>('POST', `/docs/${page.id}/approvals`, {
            ...body,
            ...approvers.body,
            ...(publish ? { publish } : {}),
        });
        setBusy(false);
        if (res.ok && res.data) {
            apply(res.data);
            approvalsChanged();
            toast.success(success);
            return true;
        }
        const changed = changedPreview(res.status, res.data);
        if (changed) {
            // Shown again with the sender's own picks kept, so that nobody unseen is asked.
            approvers.show(changed);
            if (changed.configured && !flowDecides) {
                approvers.setChoices(choicesOf(selectedReviewers, changed, currentUserId));
            }
            toast.warning(t('approvalPreview.changed'));
            return false;
        }
        toast.error(refusal(res.message));
        void approvers.reload();
        await loadApprovals();
        return false;
    };

    const handleRequestApproval = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!approvers.ready) return;
        if (!flowDecides && selectedReviewers.length === 0) {
            toast.error(t('docs.approvals.selectAtLeastOne'));
            return;
        }
        const sent = await send(
            {
                ...(flowDecides ? {} : { reviewer_ids: selectedReviewers.map((u) => u.id) }),
                due_at: dueAtFromDay(dueAt),
                note: note.trim() || null,
            },
            t('docs.approvals.requestedToast'),
        );
        if (sent) {
            setSelectedReviewers([]);
            approvers.setChoices({});
            setDueAt('');
            setNote('');
        }
    };

    /** With a flow the approvers may be others by now, so the form shows them before sending. */
    const startResubmit = () => {
        if (!activeApproval || !approvers.preview) return;
        if (!flowDecides) {
            setConfirming('resubmit');
            return;
        }
        approvers.setChoices(choicesFrom(activeApproval.steps, approvers.preview, currentUserId));
        setNote(activeApproval.note ?? '');
        setDueAt(dayFromDueAt(stillAhead(activeApproval.due_at)));
        formRef.current?.scrollIntoView({ block: 'start' });
        formRef.current?.focus();
    };

    const handleResubmit = () => {
        if (!activeApproval) return;
        void send(
            {
                reviewer_ids: [
                    ...new Set(activeApproval.reviewers.filter((r) => r.origin !== 'override').map((r) => r.user_id)),
                ],
                due_at: stillAhead(activeApproval.due_at),
                note: activeApproval.note,
            },
            t('docs.approvals.resubmittedToast'),
        );
    };

    const handleDecision = async (
        decision: ApprovalVerdict,
        comment: string | null,
        onBehalf: boolean,
    ): Promise<boolean> => {
        if (!activeApproval || busy) return false;
        setBusy(true);
        const res = await docsRequest<PageApprovalsResponse>('POST', `/docs/${page.id}/approvals/decide`, {
            decision,
            comment,
            approval_id: activeApproval.id,
            // Whoever was removed meanwhile must not end up answering as an administrator.
            override: onBehalf,
        });
        setBusy(false);
        if (res.ok && res.data) {
            apply(res.data);
            approvalsChanged();
            toast.success(
                decision !== 'approved'
                    ? t('docs.approvals.decidedChangesToast')
                    : res.data.approval_status === 'approved'
                      ? t('docs.approvals.decidedApprovedToast')
                      : t('docs.approvals.decidedStillWaitingToast'),
            );
            return true;
        }
        const latest = await loadApprovals();
        if (res.status === 409) {
            const open = latest?.active?.outcome === 'pending' ? latest.active : null;
            toast.warning(
                !open
                    ? t('docs.approvals.noLongerOpen')
                    : open.id === activeApproval.id
                      ? t('docs.approvals.noLongerReviewer')
                      : t('docs.approvals.sentAgain'),
            );
        } else {
            toast.error(refusal(res.message));
        }
        return false;
    };

    const handleVerify = async () => {
        if (verifying) return;
        setVerifying(true);
        const res = await docsRequest<PageDto>('POST', `/docs/${page.id}/verify`, {
            ttl_days: Number(verifyDays) || 90,
        });
        setVerifying(false);
        if (res.ok && res.data) {
            onPageGovernanceUpdated({
                verification_status: res.data.verification_status ?? 'verified',
                verified_at: res.data.verified_at,
                verified_until: res.data.verified_until,
                verified_by_id: res.data.verified_by_id,
                verified_by: res.data.verified_by,
            });
            toast.success(t('docs.verification.verifiedToast'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleUnverify = async () => {
        if (verifying) return;
        setVerifying(true);
        const res = await docsRequest<PageDto>('DELETE', `/docs/${page.id}/verify`);
        setVerifying(false);
        if (res.ok) {
            onPageGovernanceUpdated({
                verification_status: 'unverified',
                verified_at: null,
                verified_until: null,
                verified_by_id: null,
                verified_by: null,
            });
            toast.success(t('docs.verification.unverifiedToast'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const fmtDate = (iso: string) =>
        new Date(iso).toLocaleDateString(locale === 'vi' ? 'vi-VN' : 'en-US', { dateStyle: 'medium' });
    const fmtDateTime = (iso: string) =>
        new Date(iso).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US', { dateStyle: 'medium', timeStyle: 'short' });

    const pending = activeApproval?.outcome === 'pending';
    const myAnswer = activeApproval?.can_decide
        ? activeApproval.steps
              .filter((step) => step.is_current)
              .flatMap((step) => step.reviewers)
              .find((row) => row.user_id === currentUserId)?.decision
        : undefined;
    const sentLine = () => {
        if (!activeApproval) return '';
        const date = fmtDateTime(activeApproval.created_at);
        const number = activeApproval.submitted_version_number ?? '';
        if (!activeApproval.submitted_version_id) return t('docs.approvals.noSavedCopy', { date });
        if (activeApproval.can_decide) return t('docs.approvals.reviewingVersion', { number, date });
        const name = activeApproval.requested_by?.name ?? t('approvalReview.someone');
        return t('docs.approvals.sentVersion', { number, date, name });
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                className="max-w-2xl"
                data-testid="page-approval-panel"
                header={
                    <DialogHeader>
                        <DialogTitle className="flex flex-wrap items-center gap-2">
                            <ShieldCheck className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('docs.approvals.title')}</span>
                            <ApprovalStatusBadge
                                status={page.approval_status}
                                editedAfterApproval={page.edited_after_approval}
                            />
                        </DialogTitle>
                        <DialogDescription className="wrap-anywhere">
                            {isUntitled(page.title) ? t('docs.untitled') : page.title}
                        </DialogDescription>
                    </DialogHeader>
                }
            >
                <div className="min-w-0 space-y-6">
                    {/* Verified Wiki Section */}
                    <section className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="space-y-0.5">
                                <h3 className="flex items-center gap-1.5 text-sm font-semibold text-[var(--text-primary)]">
                                    <BadgeCheck className="h-4 w-4 text-[var(--accent-fg)]" />
                                    {t('docs.verification.title')}
                                </h3>
                                {page.verification_status === 'verified' && page.verified_until ? (
                                    <p className="text-xs text-[var(--status-done-fg)]">
                                        {t('docs.verification.verifiedBanner', { date: fmtDate(page.verified_until) })}
                                        {page.verified_by?.name
                                            ? ` · ${t('docs.verification.verifiedBy', { name: page.verified_by.name })}`
                                            : ''}
                                    </p>
                                ) : page.verification_status === 'needs_review' ? (
                                    <p className="text-xs text-[var(--warning-fg)]">
                                        {t('docs.verification.needsReviewBanner')}
                                    </p>
                                ) : (
                                    <p className="text-xs text-[var(--text-muted)]">
                                        {t('docs.verification.unverifiedBadge')}
                                    </p>
                                )}
                            </div>
                            <VerificationStatusBadge status={page.verification_status} />
                        </div>

                        {canManage && !isGuest && (
                            <div className="flex flex-wrap items-center gap-2 pt-1">
                                <Label className="text-xs">{t('docs.verification.durationLabel')}</Label>
                                <Select value={verifyDays} onValueChange={setVerifyDays}>
                                    <SelectTrigger className="h-8 w-32 text-xs" data-testid="verify-duration-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="30">{t('docs.verification.days30')}</SelectItem>
                                        <SelectItem value="90">{t('docs.verification.days90')}</SelectItem>
                                        <SelectItem value="180">{t('docs.verification.days180')}</SelectItem>
                                    </SelectContent>
                                </Select>
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={verifying}
                                    onClick={() => void handleVerify()}
                                    data-testid="verify-page-btn"
                                >
                                    <BadgeCheck className="h-3.5 w-3.5" />
                                    {page.verification_status === 'verified'
                                        ? t('docs.verification.reverifyButton')
                                        : t('docs.verification.verifyButton')}
                                </Button>
                                {page.verification_status && page.verification_status !== 'unverified' && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        disabled={verifying}
                                        onClick={() => void handleUnverify()}
                                        data-testid="unverify-page-btn"
                                    >
                                        {t('docs.verification.unverifyButton')}
                                    </Button>
                                )}
                            </div>
                        )}
                    </section>

                    {/* Active Review Section */}
                    {!isGuest && !loaded && <p className="text-xs text-[var(--text-muted)]">{t('common.loading')}</p>}
                    {loaded && activeApproval && (
                        <section
                            className="min-w-0 space-y-3 rounded-lg border border-[var(--border-default)] p-4"
                            data-testid="approval-current"
                        >
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <h3 className="flex flex-wrap items-center gap-2 text-sm font-semibold text-[var(--text-primary)]">
                                    {t('docs.approvals.activeReviewTitle')}
                                    <ApprovalOutcomeBadge
                                        outcome={activeApproval.outcome}
                                        invalidated={activeApproval.invalidated_at !== null}
                                    />
                                </h3>
                                <ApprovalDueDate
                                    dueAt={activeApproval.due_at}
                                    open={pending}
                                    busy={busy}
                                    onChange={
                                        activeApproval.can_change_approvers
                                            ? (dueAt) =>
                                                  void change(
                                                      'PATCH',
                                                      '/approvers',
                                                      { due_at: dueAt, approval_id: activeApproval.id },
                                                      t('approvalReview.dueChangedToast'),
                                                  )
                                            : undefined
                                    }
                                />
                            </div>

                            <p className="text-xs text-[var(--text-secondary)]" data-testid="approval-sent-line">
                                {sentLine()}
                            </p>
                            {pending && activeApproval.publish && (
                                <p className="text-xs text-[var(--text-secondary)]" data-testid="approval-will-publish">
                                    {t('docs.publish.publishesWhenApproved')}
                                </p>
                            )}
                            {activeApproval.submitted_version_id && (
                                <div className="flex flex-wrap gap-2">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        className="max-sm:h-11"
                                        onClick={() => setVersionView('submitted')}
                                        data-testid="approval-view-submitted"
                                    >
                                        <History className="h-3.5 w-3.5" />
                                        {t('docs.approvals.viewSubmitted')}
                                    </Button>
                                    {activeApproval.has_newer_changes && (
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            className="max-sm:h-11"
                                            onClick={() => setVersionView('changes')}
                                            data-testid="approval-compare"
                                        >
                                            <GitCompare className="h-3.5 w-3.5" />
                                            {t('docs.approvals.compareCurrent')}
                                        </Button>
                                    )}
                                </div>
                            )}

                            {pending && activeApproval.has_newer_changes && (
                                <div
                                    className="space-y-2 rounded-md border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] px-3 py-2 text-xs text-[var(--warning-fg)]"
                                    data-testid="approval-newer-changes"
                                >
                                    <p className="flex items-start gap-1.5">
                                        <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                                        {t('docs.approvals.newerChanges', {
                                            number: activeApproval.submitted_version_number ?? '',
                                        })}
                                    </p>
                                    {canSubmit && activeApproval.can_cancel && (
                                        <Button
                                            type="button"
                                            size="sm"
                                            className="max-sm:h-11"
                                            disabled={busy || !approvers.preview}
                                            onClick={startResubmit}
                                            data-testid="approval-resubmit"
                                        >
                                            {t('docs.approvals.resubmit')}
                                        </Button>
                                    )}
                                </div>
                            )}

                            {activeApproval.note && (
                                <p className="rounded bg-[var(--bg-surface)] px-2.5 py-2 text-xs wrap-anywhere text-[var(--text-secondary)]">
                                    {activeApproval.note}
                                </p>
                            )}

                            <ApprovalSteps
                                steps={activeApproval.steps}
                                closed={!pending}
                                changes={
                                    activeApproval.can_change_approvers
                                        ? {
                                              searchUrl: `${reviewersUrl}?approval_id=${activeApproval.id}`,
                                              busy,
                                              onAdd: (step, userId) =>
                                                  void change(
                                                      'PATCH',
                                                      '/approvers',
                                                      {
                                                          add: [userId],
                                                          stage_order: step.stage_order,
                                                          approval_id: activeApproval.id,
                                                      },
                                                      t('docs.approvals.reviewersUpdatedToast'),
                                                  ),
                                              onRemove: (step, userId) =>
                                                  void change(
                                                      'PATCH',
                                                      '/approvers',
                                                      {
                                                          remove: [userId],
                                                          stage_order: step.stage_order,
                                                          approval_id: activeApproval.id,
                                                      },
                                                      t('docs.approvals.reviewersUpdatedToast'),
                                                  ),
                                          }
                                        : undefined
                                }
                            />

                            <ApprovalDecisionForm
                                key={activeApproval.id}
                                canDecide={activeApproval.can_decide}
                                canOverride={activeApproval.can_override}
                                answered={
                                    myAnswer === 'approved' || myAnswer === 'changes_requested' ? myAnswer : undefined
                                }
                                handOver={{
                                    steps: activeApproval.steps,
                                    from: activeApproval.hand_over_steps,
                                    searchUrl: `${reviewersUrl}?approval_id=${activeApproval.id}`,
                                    requesterId: activeApproval.requested_by_id,
                                    onHandOver: (stepNumber, userId, comment) =>
                                        change(
                                            'POST',
                                            '/hand-over',
                                            {
                                                approval_id: activeApproval.id,
                                                stage_order: stepNumber,
                                                user_id: userId,
                                                comment,
                                            },
                                            t('approvalReview.handedOverToast'),
                                        ),
                                }}
                                busy={busy}
                                onDecide={handleDecision}
                            />

                            {activeApproval.can_cancel && (
                                <div className="flex justify-start border-t border-[var(--border-subtle)] pt-3">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="text-[var(--danger-fg)] max-sm:h-11"
                                        disabled={busy}
                                        onClick={() => setConfirming('cancel')}
                                        data-testid="approval-cancel"
                                    >
                                        <X className="h-3.5 w-3.5" />
                                        {t('approvalReview.cancelRequest')}
                                    </Button>
                                </div>
                            )}
                        </section>
                    )}

                    {/* Request New Approval Section */}
                    {loaded && canSubmit && !isGuest && (
                        <>
                            <Separator />
                            <form
                                ref={formRef}
                                tabIndex={-1}
                                onSubmit={(e) => void handleRequestApproval(e)}
                                className="space-y-3 outline-none"
                            >
                                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                                    {t('docs.approvals.requestSectionTitle')}
                                </h3>
                                {pending && (
                                    <p className="text-xs text-[var(--text-muted)]">
                                        {t('docs.approvals.replacesOpen')}
                                    </p>
                                )}

                                {!approvers.preview ? (
                                    <PreviewStatus error={approvers.error} onRetry={() => void approvers.reload()} />
                                ) : approvers.preview.configured ? (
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
                                            disabled={busy}
                                        />
                                    </div>
                                ) : (
                                    <div className="space-y-1.5">
                                        <Label>{t('docs.approvals.reviewersLabel')}</Label>
                                        <div className="flex flex-wrap items-center gap-1.5">
                                            {selectedReviewers.map((u) => (
                                                <PersonChip
                                                    key={u.id}
                                                    name={u.name}
                                                    onRemove={() =>
                                                        setSelectedReviewers((prev) =>
                                                            prev.filter((item) => item.id !== u.id),
                                                        )
                                                    }
                                                />
                                            ))}
                                            <ReviewerPicker
                                                searchUrl={reviewersUrl}
                                                excludeIds={selectedReviewers.map((u) => u.id)}
                                                onSelect={(user) => setSelectedReviewers((prev) => [...prev, user])}
                                                label={t('docs.approvals.pickReviewers')}
                                                testId="approval-pick-reviewers"
                                            />
                                        </div>
                                    </div>
                                )}

                                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                                    <div className="space-y-1">
                                        <Label htmlFor="approval-due-at">{t('docs.approvals.dueDateLabel')}</Label>
                                        <Input
                                            id="approval-due-at"
                                            type="date"
                                            min={today()}
                                            value={dueAt}
                                            onChange={(e) => setDueAt(e.target.value)}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="approval-note">{t('docs.approvals.noteLabel')}</Label>
                                        <Input
                                            id="approval-note"
                                            value={note}
                                            maxLength={500}
                                            placeholder={t('docs.approvals.notePlaceholder')}
                                            onChange={(e) => setNote(e.target.value)}
                                        />
                                    </div>
                                </div>

                                {publish && (
                                    <p className="text-xs text-[var(--text-muted)]">
                                        {t('docs.publish.publishesWhenApproved')}
                                    </p>
                                )}
                                <div className="flex justify-end">
                                    <Button
                                        type="submit"
                                        className="max-sm:h-11"
                                        disabled={
                                            busy || !approvers.ready || (!flowDecides && selectedReviewers.length === 0)
                                        }
                                        data-testid="approval-request-submit"
                                    >
                                        {publish
                                            ? t('docs.publish.sendForApproval')
                                            : t('docs.approvals.submitRequest')}
                                    </Button>
                                </div>
                            </form>
                        </>
                    )}

                    {loaded && history.length > 0 && (
                        <section className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
                            <h4 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('docs.approvals.historyTitle')}
                            </h4>
                            <ul className="space-y-1.5 text-xs">
                                {history.map((item) => (
                                    <li key={item.id} className="rounded bg-[var(--bg-surface)] px-2.5 py-1.5">
                                        <details>
                                            <summary className="flex cursor-pointer flex-wrap items-center gap-2 py-1 focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none">
                                                <ApprovalOutcomeBadge
                                                    outcome={item.outcome}
                                                    invalidated={item.invalidated_at !== null}
                                                />
                                                {item.submitted_version_number !== null && (
                                                    <span className="text-[var(--text-secondary)]">
                                                        {t('docs.approvals.versionShort', {
                                                            number: item.submitted_version_number,
                                                        })}
                                                    </span>
                                                )}
                                                <span className="ml-auto text-[var(--text-muted)]">
                                                    {fmtDate(item.created_at)}
                                                </span>
                                            </summary>
                                            <div className="pt-1.5 pb-1">
                                                <ApprovalHistory events={item.events} steps={item.steps} />
                                            </div>
                                        </details>
                                    </li>
                                ))}
                            </ul>
                        </section>
                    )}
                </div>

                {activeApproval?.submitted_version_id && (
                    <SubmittedVersionDialog
                        key={activeApproval.submitted_version_id}
                        pageId={page.id}
                        versionId={activeApproval.submitted_version_id}
                        versionNumber={activeApproval.submitted_version_number}
                        view={versionView}
                        onViewChange={setVersionView}
                        hasNewerChanges={activeApproval.has_newer_changes}
                    />
                )}
                <ConfirmDialog
                    open={confirming === 'cancel'}
                    onOpenChange={(next) => !next && setConfirming(null)}
                    title={t('approvalReview.cancelTitle')}
                    description={t('approvalReview.cancelDesc')}
                    confirmLabel={t('approvalReview.cancelRequest')}
                    cancelLabel={t('approvalReview.keepRequest')}
                    destructive
                    onConfirm={() =>
                        void change(
                            'DELETE',
                            '',
                            { approval_id: activeApproval?.id },
                            t('docs.approvals.cancelledToast'),
                        )
                    }
                />
                <ConfirmDialog
                    open={confirming === 'resubmit'}
                    onOpenChange={(next) => !next && setConfirming(null)}
                    title={t('docs.approvals.resubmitTitle')}
                    description={t('docs.approvals.resubmitDesc')}
                    confirmLabel={t('docs.approvals.resubmit')}
                    cancelLabel={t('common.cancel')}
                    onConfirm={handleResubmit}
                />
            </DialogContent>
        </Dialog>
    );
}
