import { CheckCircle2, Clock, X, XCircle } from 'lucide-react';
import { useState } from 'react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { ruleLabel, stepHeading } from '@/components/approvals/labels';
import { ReviewerPicker } from '@/components/approvals/ReviewerPicker';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import type { ApprovalOutcome, ApprovalReviewerDto, ApprovalStepDto } from '@/types/approvals';
import { getInitials } from '@/lib/utils';

/** The most reviewers the server takes in one step. */

export function ApprovalOutcomeBadge({
    outcome,
    invalidated = false,
}: {
    outcome: ApprovalOutcome;
    invalidated?: boolean;
}) {
    const { t } = useTranslation();
    if (outcome === 'approved' && invalidated) {
        return <Badge variant="outline">{t('approvalReview.outcomeInvalidated')}</Badge>;
    }
    const [variant, label] = {
        pending: ['primary', t('approvalReview.outcomePending')],
        approved: ['success', t('approvalReview.outcomeApproved')],
        changes_requested: ['warning', t('approvalReview.outcomeChangesRequested')],
        rejected: ['danger', t('approvalReview.outcomeRejected')],
        cancelled: ['outline', t('approvalReview.outcomeCancelled')],
        superseded: ['outline', t('approvalReview.outcomeSuperseded')],
    }[outcome] as [React.ComponentProps<typeof Badge>['variant'], string];
    return <Badge variant={variant}>{label}</Badge>;
}

const counting = (step: ApprovalStepDto) =>
    step.reviewers.filter((row) => row.decision !== 'removed' && row.decision !== 'handed_over');

const approvedCount = (rows: ApprovalReviewerDto[]) => rows.filter((row) => row.decision === 'approved').length;

function requiredApprovals(step: ApprovalStepDto, reviewers: number): number {
    if (step.rule_mode === 'any') return 1;
    if (step.rule_mode === 'quorum') return Math.max(1, step.quorum_count);
    return reviewers;
}

function ReviewerAnswer({ row, open }: { row: ApprovalReviewerDto; open: boolean }) {
    const { t } = useTranslation();
    if (row.decision === 'approved') {
        return (
            <Badge variant="success">
                <CheckCircle2 className="h-3 w-3" />
                {t('approvalReview.decisionApproved')}
            </Badge>
        );
    }
    if (row.decision === 'changes_requested' || row.decision === 'rejected') {
        return (
            <Badge variant={row.decision === 'rejected' ? 'danger' : 'warning'}>
                <XCircle className="h-3 w-3" />
                {row.decision === 'rejected'
                    ? t('approvalReview.decisionRejected')
                    : t('approvalReview.decisionChanges')}
            </Badge>
        );
    }
    return (
        <Badge variant="outline">
            <Clock className="h-3 w-3" />
            {open ? t('approvalReview.decisionPending') : t('approvalReview.decisionNoAnswer')}
        </Badge>
    );
}

export interface ReviewerChanges {
    searchUrl: string;
    busy: boolean;
    onAdd: (step: ApprovalStepDto, userId: number) => void;
    onRemove: (step: ApprovalStepDto, userId: number) => void;
}

/** The steps of a request: what each one needs, who was asked and what they answered. */
export function ApprovalSteps({
    steps,
    closed,
    changes,
}: {
    steps: ApprovalStepDto[];
    closed: boolean;
    /** Set when this person may add and remove reviewers. */
    changes?: ReviewerChanges;
}) {
    const { t } = useTranslation();
    const [finishing, setFinishing] = useState<{ step: ApprovalStepDto; row: ApprovalReviewerDto } | null>(null);
    const nameOf = (row: ApprovalReviewerDto) => row.user?.name ?? `#${row.user_id}`;

    const remove = (step: ApprovalStepDto, row: ApprovalReviewerDto) => {
        const left = counting(step).filter((other) => other.user_id !== row.user_id);
        // Removing the last reviewer a step waits on settles it at once, so ask first.
        if (step.is_current && approvedCount(left) >= requiredApprovals(step, left.length)) {
            setFinishing({ step, row });
        } else {
            changes?.onRemove(step, row.user_id);
        }
    };

    return (
        <ol className="space-y-2">
            {steps.map((step) => {
                const rows = counting(step);
                const open = !closed && step.status === 'pending';

                return (
                    <li
                        key={step.id}
                        className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs"
                        data-testid="approval-step"
                    >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <p className="min-w-0 font-semibold wrap-anywhere text-[var(--text-primary)]">
                                {stepHeading(step.name, step.stage_order, steps.length, t)}
                            </p>
                            <p className="text-[var(--text-muted)]">
                                {ruleLabel(step.rule_mode, step.quorum_count, t)}
                                {' · '}
                                {t('approvalReview.progress', { approved: approvedCount(rows), total: rows.length })}
                            </p>
                        </div>
                        <ul className="mt-1 divide-y divide-[var(--border-subtle)]">
                            {rows.map((row) => (
                                <li key={row.id} className="flex flex-wrap items-center gap-2 py-1.5">
                                    <Avatar className="h-6 w-6">
                                        {row.user?.avatar_url && (
                                            <AvatarImage src={row.user.avatar_url} alt={nameOf(row)} />
                                        )}
                                        <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-semibold text-white">
                                            {getInitials(nameOf(row))}
                                        </AvatarFallback>
                                    </Avatar>
                                    <div className="min-w-0 flex-1">
                                        <p className="truncate font-medium text-[var(--text-primary)]">{nameOf(row)}</p>
                                        {row.handed_over_from && row.origin !== 'override' && (
                                            <p className="text-[11px] wrap-anywhere text-[var(--text-muted)]">
                                                {t('approvalReview.receivedFrom', { name: row.handed_over_from.name })}
                                            </p>
                                        )}
                                        {row.comment && (
                                            <p className="text-[11px] wrap-anywhere text-[var(--text-secondary)]">
                                                {row.comment}
                                            </p>
                                        )}
                                    </div>
                                    {row.origin === 'override' && (
                                        <Badge variant="warning">{t('approvalReview.onBehalf')}</Badge>
                                    )}
                                    <ReviewerAnswer row={row} open={open} />
                                    {changes && row.can_remove && (
                                        <button
                                            type="button"
                                            disabled={changes.busy}
                                            onClick={() => remove(step, row)}
                                            className="inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-md text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger-fg)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none disabled:opacity-50 max-sm:h-11 max-sm:w-11"
                                            aria-label={t('approvalReview.removeReviewer', { name: nameOf(row) })}
                                        >
                                            <X className="h-3.5 w-3.5" />
                                        </button>
                                    )}
                                </li>
                            ))}
                        </ul>
                        {changes && step.can_add && (
                            <div className="pt-1">
                                <ReviewerPicker
                                    searchUrl={changes.searchUrl}
                                    excludeIds={rows.map((row) => row.user_id)}
                                    onSelect={(user) => changes.onAdd(step, user.id)}
                                    label={t('approvalReview.addReviewer')}
                                    accessibleLabel={
                                        steps.length > 1
                                            ? t('approvalReview.inStep', {
                                                  label: t('approvalReview.addReviewer'),
                                                  number: step.stage_order,
                                              })
                                            : undefined
                                    }
                                    disabled={changes.busy}
                                    testId="approval-add-reviewer"
                                />
                            </div>
                        )}
                    </li>
                );
            })}
            {finishing && (
                <ConfirmDialog
                    open
                    onOpenChange={(next) => !next && setFinishing(null)}
                    title={t('approvalReview.removeFinishesTitle', { name: nameOf(finishing.row) })}
                    description={t('approvalReview.removeFinishesDesc')}
                    confirmLabel={t('approvalReview.removeReviewer', { name: nameOf(finishing.row) })}
                    cancelLabel={t('common.cancel')}
                    onConfirm={() => changes?.onRemove(finishing.step, finishing.row.user_id)}
                />
            )}
        </ol>
    );
}
