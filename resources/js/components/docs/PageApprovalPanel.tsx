import {
    AlertTriangle,
    BadgeCheck,
    Calendar,
    CheckCircle2,
    Clock,
    ShieldCheck,
    UserPlus,
    X,
    XCircle,
} from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Separator } from '@/components/ui/separator';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { docsRequest, isUntitled } from '@/lib/docsApi';
import type {
    PageApprovalDto,
    PageApprovalStatus,
    PageApprovalsResponse,
    PageDto,
    PageVerificationStatus,
} from '@/types/docs';
import type { MentionSearchResponse, MentionUserItem } from '@/types/issue';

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
    canEdit,
    canManage,
    canAdminSpace = false,
    isGuest = false,
    defaultVerifyDays = 90,
    initialApproval = null,
    onPageGovernanceUpdated,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    page: PageDto;
    currentUserId: number | null;
    canEdit: boolean;
    canManage: boolean;
    canAdminSpace?: boolean;
    isGuest?: boolean;
    defaultVerifyDays?: number;
    initialApproval?: PageApprovalDto | null;
    onPageGovernanceUpdated: (patch: Partial<PageDto>, approval?: PageApprovalDto | null) => void;
}) {
    const { t, locale } = useTranslation();
    const [loading, setLoading] = useState(false);
    const [activeApproval, setActiveApproval] = useState<PageApprovalDto | null>(initialApproval);
    const [history, setHistory] = useState<PageApprovalDto[]>([]);

    // Request approval form
    const [pickerOpen, setPickerOpen] = useState(false);
    const [userQuery, setUserQuery] = useState('');
    const [userResults, setUserResults] = useState<MentionUserItem[]>([]);
    const [selectedReviewers, setSelectedReviewers] = useState<MentionUserItem[]>([]);
    const [dueAt, setDueAt] = useState('');
    const [note, setNote] = useState('');
    const [submittingRequest, setSubmittingRequest] = useState(false);

    // Decision form
    const [decisionComment, setDecisionComment] = useState('');
    const [deciding, setDeciding] = useState(false);

    // Verification form
    const [verifyDays, setVerifyDays] = useState<string>(String(defaultVerifyDays || 90));
    const [verifying, setVerifying] = useState(false);

    useEffect(() => {
        setActiveApproval(initialApproval);
    }, [initialApproval]);

    const loadApprovals = useCallback(async () => {
        setLoading(true);
        const res = await docsRequest<PageApprovalsResponse>('GET', `/docs/${page.id}/approvals`);
        setLoading(false);
        if (res.ok && res.data) {
            setActiveApproval(res.data.active);
            setHistory(res.data.history ?? []);
        }
    }, [page.id]);

    useEffect(() => {
        if (open) {
            void loadApprovals();
        }
    }, [open, loadApprovals]);

    useEffect(() => {
        if (!pickerOpen || isGuest) return;
        const controller = new AbortController();
        const timer = setTimeout(async () => {
            try {
                const res = await fetch(`/mentions/search?q=${encodeURIComponent(userQuery)}`, {
                    headers: { Accept: 'application/json' },
                    signal: controller.signal,
                });
                if (res.ok) setUserResults(((await res.json()) as MentionSearchResponse).users);
            } catch {
                // aborted
            }
        }, 150);
        return () => {
            clearTimeout(timer);
            controller.abort();
        };
    }, [pickerOpen, userQuery, isGuest]);

    const handleRequestApproval = async (e: React.FormEvent) => {
        e.preventDefault();
        if (selectedReviewers.length === 0) {
            toast.error(t('docs.approvals.selectAtLeastOne'));
            return;
        }
        if (submittingRequest) return;
        setSubmittingRequest(true);
        const res = await docsRequest<{ approval?: PageApprovalDto } & PageApprovalsResponse>(
            'POST',
            `/docs/${page.id}/approvals`,
            {
                reviewer_ids: selectedReviewers.map((u) => u.id),
                due_at: dueAt ? new Date(dueAt).toISOString() : null,
                note: note.trim() || null,
            },
        );
        setSubmittingRequest(false);
        if (res.ok && res.data) {
            const nextActive = res.data.active ?? res.data.approval ?? null;
            setActiveApproval(nextActive);
            setSelectedReviewers([]);
            setDueAt('');
            setNote('');
            onPageGovernanceUpdated({ approval_status: 'in_review', edited_after_approval: false }, nextActive);
            toast.success(t('docs.approvals.requestedToast'));
            void loadApprovals();
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleDecision = async (decision: 'approved' | 'changes_requested') => {
        if (deciding) return;
        setDeciding(true);
        const res = await docsRequest<{ approval?: PageApprovalDto; approval_status?: PageApprovalStatus }>(
            'POST',
            `/docs/${page.id}/approvals/decide`,
            {
                decision,
                comment: decisionComment.trim() || null,
            },
        );
        setDeciding(false);
        if (res.ok && res.data) {
            setDecisionComment('');
            const nextStatus = res.data.approval_status ?? res.data.approval?.status ?? decision;
            onPageGovernanceUpdated(
                {
                    approval_status: nextStatus,
                    edited_after_approval: nextStatus === 'approved' ? false : page.edited_after_approval,
                },
                res.data.approval ?? activeApproval,
            );
            toast.success(
                decision === 'approved'
                    ? t('docs.approvals.decidedApprovedToast')
                    : t('docs.approvals.decidedChangesToast'),
            );
            void loadApprovals();
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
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

    const isAssignedReviewer = Boolean(
        activeApproval && currentUserId !== null && activeApproval.reviewers.some((r) => r.user_id === currentUserId),
    );
    const canDecide = Boolean(
        activeApproval && activeApproval.status === 'in_review' && (isAssignedReviewer || canAdminSpace),
    );

    const fmtDate = (iso: string) =>
        new Date(iso).toLocaleDateString(locale === 'vi' ? 'vi-VN' : 'en-US', { dateStyle: 'medium' });

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-h-[86dvh] max-w-2xl overflow-y-auto" data-testid="page-approval-panel">
                <DialogHeader>
                    <DialogTitle className="flex flex-wrap items-center gap-2">
                        <ShieldCheck className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('docs.approvals.title')}</span>
                        <ApprovalStatusBadge
                            status={page.approval_status}
                            editedAfterApproval={page.edited_after_approval}
                        />
                    </DialogTitle>
                    <DialogDescription>{isUntitled(page.title) ? t('docs.untitled') : page.title}</DialogDescription>
                </DialogHeader>

                <div className="space-y-6">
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
                    {loading ? (
                        <p className="text-xs text-[var(--text-muted)]">{t('common.loading')}</p>
                    ) : (
                        activeApproval && (
                            <section className="space-y-3 rounded-lg border border-[var(--border-default)] p-4">
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                                        {t('docs.approvals.activeReviewTitle')}
                                    </h3>
                                    {activeApproval.due_at && (
                                        <span className="inline-flex items-center gap-1 text-xs text-[var(--text-secondary)]">
                                            <Calendar className="h-3.5 w-3.5" />
                                            {t('docs.approvals.dueOn', { date: fmtDate(activeApproval.due_at) })}
                                        </span>
                                    )}
                                </div>
                                {activeApproval.note && (
                                    <p className="rounded bg-[var(--bg-surface)] px-2.5 py-2 text-xs text-[var(--text-secondary)]">
                                        {activeApproval.note}
                                    </p>
                                )}
                                <ul className="divide-y divide-[var(--border-subtle)]">
                                    {activeApproval.reviewers.map((rev) => (
                                        <li key={rev.id} className="flex flex-wrap items-center gap-2 py-2 text-xs">
                                            <Avatar className="h-6 w-6">
                                                {rev.user.avatar_url && (
                                                    <AvatarImage src={rev.user.avatar_url} alt={rev.user.name} />
                                                )}
                                                <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-semibold text-white">
                                                    {rev.user.name.slice(0, 2).toUpperCase()}
                                                </AvatarFallback>
                                            </Avatar>
                                            <div className="min-w-0 flex-1">
                                                <p className="truncate font-medium text-[var(--text-primary)]">
                                                    {rev.user.name}
                                                </p>
                                                {rev.comment && (
                                                    <p className="text-[11px] text-[var(--text-secondary)]">
                                                        {rev.comment}
                                                    </p>
                                                )}
                                            </div>
                                            {rev.decision === 'approved' ? (
                                                <Badge variant="success" className="text-[10px]">
                                                    <CheckCircle2 className="h-3 w-3" />
                                                    {t('docs.approvals.decisionApproved')}
                                                </Badge>
                                            ) : rev.decision === 'changes_requested' ? (
                                                <Badge variant="warning" className="text-[10px]">
                                                    <XCircle className="h-3 w-3" />
                                                    {t('docs.approvals.decisionChangesRequested')}
                                                </Badge>
                                            ) : (
                                                <Badge variant="outline" className="text-[10px]">
                                                    <Clock className="h-3 w-3" />
                                                    {t('docs.approvals.decisionPending')}
                                                </Badge>
                                            )}
                                        </li>
                                    ))}
                                </ul>

                                {canDecide && (
                                    <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
                                        <Textarea
                                            value={decisionComment}
                                            rows={2}
                                            placeholder={t('docs.approvals.commentPlaceholder')}
                                            onChange={(e) => setDecisionComment(e.target.value)}
                                            data-testid="approval-decision-comment"
                                        />
                                        <div className="flex flex-wrap justify-end gap-2">
                                            <Button
                                                type="button"
                                                variant="outline"
                                                size="sm"
                                                disabled={deciding}
                                                onClick={() => void handleDecision('changes_requested')}
                                                data-testid="approval-request-changes-btn"
                                            >
                                                <XCircle className="h-3.5 w-3.5 text-[var(--warning-fg)]" />
                                                {t('docs.approvals.requestChangesButton')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                disabled={deciding}
                                                onClick={() => void handleDecision('approved')}
                                                data-testid="approval-approve-btn"
                                            >
                                                <CheckCircle2 className="h-3.5 w-3.5" />
                                                {t('docs.approvals.approveButton')}
                                            </Button>
                                        </div>
                                    </div>
                                )}
                            </section>
                        )
                    )}

                    {/* Request New Approval Section */}
                    {canEdit && !isGuest && (
                        <>
                            <Separator />
                            <form onSubmit={(e) => void handleRequestApproval(e)} className="space-y-3">
                                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                                    {t('docs.approvals.requestSectionTitle')}
                                </h3>

                                <div className="space-y-1.5">
                                    <Label>{t('docs.approvals.reviewersLabel')}</Label>
                                    <div className="flex flex-wrap items-center gap-1.5">
                                        {selectedReviewers.map((u) => (
                                            <span
                                                key={u.id}
                                                className="inline-flex items-center gap-1 rounded-full border border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 py-0.5 text-xs text-[var(--text-primary)]"
                                            >
                                                {u.name}
                                                <button
                                                    type="button"
                                                    onClick={() =>
                                                        setSelectedReviewers((prev) =>
                                                            prev.filter((item) => item.id !== u.id),
                                                        )
                                                    }
                                                    className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                    aria-label={t('common.remove')}
                                                >
                                                    <X className="h-3 w-3" />
                                                </button>
                                            </span>
                                        ))}
                                        <Popover open={pickerOpen} onOpenChange={setPickerOpen}>
                                            <PopoverTrigger asChild>
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    data-testid="approval-pick-reviewers"
                                                >
                                                    <UserPlus className="h-3.5 w-3.5" />
                                                    {t('docs.approvals.pickReviewers')}
                                                </Button>
                                            </PopoverTrigger>
                                            <PopoverContent align="start" className="w-64 p-0">
                                                <Command shouldFilter={false}>
                                                    <CommandInput
                                                        value={userQuery}
                                                        onValueChange={setUserQuery}
                                                        placeholder={t('common.search')}
                                                    />
                                                    <CommandList>
                                                        <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                                                        <CommandGroup>
                                                            {userResults
                                                                .filter(
                                                                    (u) =>
                                                                        !selectedReviewers.some((s) => s.id === u.id),
                                                                )
                                                                .map((u) => (
                                                                    <CommandItem
                                                                        key={u.id}
                                                                        value={`${u.name} ${u.email}`}
                                                                        onSelect={() => {
                                                                            setSelectedReviewers((prev) => [
                                                                                ...prev,
                                                                                u,
                                                                            ]);
                                                                            setPickerOpen(false);
                                                                        }}
                                                                    >
                                                                        <span className="min-w-0 flex-1">
                                                                            <span className="block truncate">
                                                                                {u.name}
                                                                            </span>
                                                                            <span className="block truncate text-[11px] text-[var(--text-muted)]">
                                                                                {u.email}
                                                                            </span>
                                                                        </span>
                                                                    </CommandItem>
                                                                ))}
                                                        </CommandGroup>
                                                    </CommandList>
                                                </Command>
                                            </PopoverContent>
                                        </Popover>
                                    </div>
                                </div>

                                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                                    <div className="space-y-1">
                                        <Label htmlFor="approval-due-at">{t('docs.approvals.dueDateLabel')}</Label>
                                        <Input
                                            id="approval-due-at"
                                            type="date"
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

                                <div className="flex justify-end">
                                    <Button
                                        type="submit"
                                        disabled={submittingRequest || selectedReviewers.length === 0}
                                        data-testid="approval-request-submit"
                                    >
                                        {t('docs.approvals.submitRequest')}
                                    </Button>
                                </div>
                            </form>
                        </>
                    )}

                    {history.length > 1 && (
                        <section className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
                            <h4 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('docs.approvals.historyTitle')}
                            </h4>
                            <ul className="space-y-1.5 text-xs">
                                {history.slice(1).map((item) => (
                                    <li
                                        key={item.id}
                                        className="flex items-center justify-between gap-2 rounded bg-[var(--bg-surface)] px-2.5 py-1.5"
                                    >
                                        <ApprovalStatusBadge
                                            status={item.status}
                                            editedAfterApproval={item.edited_after_approval}
                                        />
                                        <span className="text-[var(--text-muted)]">{fmtDate(item.created_at)}</span>
                                    </li>
                                ))}
                            </ul>
                        </section>
                    )}
                </div>
            </DialogContent>
        </Dialog>
    );
}
