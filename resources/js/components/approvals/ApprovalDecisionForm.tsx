import { CheckCircle2, RotateCcw, UserCheck, XCircle } from 'lucide-react';
import { useState } from 'react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { type HandOver, HandOverReview } from '@/components/approvals/HandOverReview';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { ApprovalVerdict } from '@/types/approvals';

/**
 * A reviewer's answer, or an administrator's answer in their place. The two never share buttons,
 * so nobody settles a step for others by mistake.
 */
export function ApprovalDecisionForm({
    canDecide,
    canOverride,
    allowReject = false,
    answered,
    handOver,
    busy,
    onDecide,
}: {
    canDecide: boolean;
    canOverride: boolean;
    allowReject?: boolean;
    /** The reviewer's earlier answer, when it can still be changed. */
    answered?: ApprovalVerdict;
    /** Set when this person has an unanswered review, now or in a later step, to pass on. */
    handOver?: HandOver;
    busy: boolean;
    /** Resolves to whether the answer was recorded. */
    onDecide: (verdict: ApprovalVerdict, comment: string | null, onBehalf: boolean) => Promise<boolean>;
}) {
    const { t } = useTranslation();
    const [comment, setComment] = useState('');
    const [confirming, setConfirming] = useState<ApprovalVerdict | null>(null);

    const canHandOver = handOver !== undefined && handOver.from.length > 0;
    if (!canDecide && !canOverride) {
        if (!canHandOver) return null;
        return (
            <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
                <p className="text-xs text-[var(--text-secondary)]">{t('approvalReview.laterStepHint')}</p>
                <HandOverReview handOver={handOver} busy={busy} inMenu={false} />
            </div>
        );
    }

    const decide = async (verdict: ApprovalVerdict, onBehalf: boolean) => {
        if (await onDecide(verdict, comment.trim() || null, onBehalf)) setComment('');
    };
    const verdicts: ApprovalVerdict[] = allowReject
        ? ['rejected', 'changes_requested', 'approved']
        : ['changes_requested', 'approved'];
    const look = {
        approved: {
            icon: CheckCircle2,
            variant: 'default',
            label: t('approvalReview.approve'),
            onBehalf: t('approvalReview.approveOnBehalf'),
        },
        changes_requested: {
            icon: RotateCcw,
            variant: 'outline',
            label: t('approvalReview.requestChanges'),
            onBehalf: t('approvalReview.requestChangesOnBehalf'),
        },
        rejected: {
            icon: XCircle,
            variant: 'destructive',
            label: t('approvalReview.reject'),
            onBehalf: t('approvalReview.rejectOnBehalf'),
        },
    } as const;

    return (
        <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3" data-testid="approval-decision-form">
            {answered && (
                <p className="text-xs text-[var(--text-secondary)]">
                    {t('approvalReview.youAnswered', {
                        answer:
                            answered === 'approved'
                                ? t('approvalReview.decisionApproved')
                                : t('approvalReview.decisionChanges'),
                    })}
                </p>
            )}
            {!canDecide && (
                <p className="flex items-start gap-1.5 text-xs text-[var(--text-secondary)]">
                    <UserCheck className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    {t('approvalReview.onBehalfHint')}
                </p>
            )}
            <Textarea
                value={comment}
                rows={2}
                maxLength={2000}
                placeholder={t('approvalReview.commentPlaceholder')}
                aria-label={t('approvalReview.commentPlaceholder')}
                onChange={(e) => setComment(e.target.value)}
                data-testid="approval-decision-comment"
            />
            <div className="flex flex-col-reverse gap-2 sm:flex-row sm:flex-wrap sm:justify-end">
                {verdicts.map((verdict) => {
                    const { icon: Icon, variant, label, onBehalf } = look[verdict];
                    return (
                        <Button
                            key={verdict}
                            type="button"
                            size="sm"
                            variant={canDecide ? variant : 'outline'}
                            className="max-sm:h-11"
                            disabled={busy}
                            onClick={() => (canDecide ? void decide(verdict, false) : setConfirming(verdict))}
                            data-testid={`approval-${canDecide ? '' : 'on-behalf-'}${verdict}`}
                        >
                            <Icon className="h-3.5 w-3.5" />
                            {canDecide ? label : onBehalf}
                        </Button>
                    );
                })}
                {canHandOver && (
                    <div className="sm:order-first sm:mr-auto">
                        <HandOverReview handOver={handOver} busy={busy} inMenu />
                    </div>
                )}
            </div>
            {confirming && (
                <ConfirmDialog
                    open
                    onOpenChange={(next) => !next && setConfirming(null)}
                    title={t('approvalReview.onBehalfTitle')}
                    description={t('approvalReview.onBehalfDesc')}
                    confirmLabel={look[confirming].onBehalf}
                    cancelLabel={t('common.cancel')}
                    destructive={confirming === 'rejected'}
                    onConfirm={() => void decide(confirming, true)}
                />
            )}
        </div>
    );
}
