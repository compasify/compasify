import { Forward, MoreHorizontal } from 'lucide-react';
import { useId, useState } from 'react';
import { stepHeading } from '@/components/approvals/labels';
import { PersonChip } from '@/components/approvals/PersonChip';
import { ReviewerPicker } from '@/components/approvals/ReviewerPicker';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { ApprovalStepDto, ReviewerOption } from '@/types/approvals';

export interface HandOver {
    /** All steps of the request. */
    steps: ApprovalStepDto[];
    /** The steps, by number, whose unanswered review this person may pass on. */
    from: number[];
    /** Lists eligible reviewers. */
    searchUrl: string;
    /** Whoever sent the request cannot take over a review of it. */
    requesterId: number | null;
    /** Resolves to whether the review changed hands. */
    onHandOver: (stepNumber: number, userId: number, comment: string | null) => Promise<boolean>;
}

/** Passes this person's own review to someone else. */
export function HandOverReview({
    handOver: { steps, from, searchUrl, requesterId, onHandOver },
    busy,
    inMenu,
}: {
    handOver: HandOver;
    busy: boolean;
    /** Tucked into a menu beside the answer buttons, or a button of its own. */
    inMenu: boolean;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [chosenStep, setChosenStep] = useState<number | null>(null);
    const [person, setPerson] = useState<ReviewerOption | null>(null);
    const [comment, setComment] = useState('');
    const fieldId = useId();

    const offered = steps.filter((step) => from.includes(step.stage_order));
    const step = offered.find((entry) => entry.stage_order === chosenStep) ?? offered[0];
    if (!step) return null;

    const start = () => {
        setChosenStep(null);
        setPerson(null);
        setComment('');
        setOpen(true);
    };
    const taken = step.reviewers
        .filter((row) => row.decision !== 'removed' && row.decision !== 'handed_over')
        .map((row) => row.user_id);
    const submit = async () => {
        if (person && (await onHandOver(step.stage_order, person.id, comment.trim() || null))) setOpen(false);
    };

    return (
        <>
            {inMenu ? (
                <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            className="max-sm:h-11"
                            disabled={busy}
                            aria-label={t('common.moreOptions')}
                            data-testid="approval-more"
                        >
                            <MoreHorizontal className="h-4 w-4" />
                        </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="start">
                        <DropdownMenuItem onSelect={start} data-testid="approval-hand-over">
                            <Forward className="h-3.5 w-3.5" />
                            {t('approvalReview.handOver')}
                        </DropdownMenuItem>
                    </DropdownMenuContent>
                </DropdownMenu>
            ) : (
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    className="max-sm:h-11"
                    disabled={busy}
                    onClick={start}
                    data-testid="approval-hand-over"
                >
                    <Forward className="h-3.5 w-3.5" />
                    {t('approvalReview.handOver')}
                </Button>
            )}

            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent
                    className="max-w-md"
                    data-testid="approval-hand-over-dialog"
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('approvalReview.handOverTitle')}</DialogTitle>
                            <DialogDescription>{t('approvalReview.handOverDesc')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <div className="space-y-3">
                        {offered.length === 1 && steps.length > 1 && (
                            <p className="text-sm text-[var(--text-secondary)]" data-testid="approval-hand-over-step">
                                {t('approvalReview.handOverStep')}:{' '}
                                <span className="font-medium text-[var(--text-primary)]">
                                    {stepHeading(step.name, step.stage_order, steps.length, t)}
                                </span>
                            </p>
                        )}
                        {offered.length > 1 && (
                            <div className="space-y-1">
                                <Label htmlFor={`${fieldId}-step`}>{t('approvalReview.handOverStep')}</Label>
                                <Select
                                    value={String(step.stage_order)}
                                    onValueChange={(value) => {
                                        setChosenStep(Number(value));
                                        setPerson(null);
                                    }}
                                >
                                    <SelectTrigger id={`${fieldId}-step`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {offered.map((entry) => (
                                            <SelectItem key={entry.id} value={String(entry.stage_order)}>
                                                {stepHeading(entry.name, entry.stage_order, steps.length, t)}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}
                        <div className="space-y-1.5">
                            <p className="text-sm font-medium text-[var(--text-primary)]">
                                {t('approvalReview.handOverTo')}
                            </p>
                            {person ? (
                                <PersonChip name={person.name} onRemove={() => setPerson(null)} />
                            ) : (
                                <ReviewerPicker
                                    searchUrl={searchUrl}
                                    excludeIds={requesterId === null ? taken : [...taken, requesterId]}
                                    onSelect={setPerson}
                                    label={t('approvalReview.handOverPick')}
                                    testId="approval-hand-over-pick"
                                />
                            )}
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor={`${fieldId}-comment`}>{t('approvalReview.handOverNote')}</Label>
                            <Textarea
                                id={`${fieldId}-comment`}
                                value={comment}
                                rows={2}
                                maxLength={2000}
                                onChange={(e) => setComment(e.target.value)}
                            />
                        </div>
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button
                                type="button"
                                variant="ghost"
                                className="max-sm:h-11"
                                onClick={() => setOpen(false)}
                            >
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="button"
                                className="max-sm:h-11"
                                disabled={busy || !person}
                                onClick={() => void submit()}
                                data-testid="approval-hand-over-confirm"
                            >
                                {t('approvalReview.handOverConfirm')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </>
    );
}
