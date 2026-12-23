import { AlertTriangle, Calendar, Pencil } from 'lucide-react';
import { useId, useState } from 'react';
import { dayFromDueAt, dueAtFromDay, today } from '@/components/approvals/due';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';

/** When an answer is due. A late request is only labelled as late; it stays open. */
export function ApprovalDueDate({
    dueAt,
    open,
    busy,
    onChange,
}: {
    dueAt: string | null;
    /** Whether the request still waits for an answer. */
    open: boolean;
    busy: boolean;
    /** Set when this person may change the date. */
    onChange?: (dueAt: string | null) => void;
}) {
    const { t, locale } = useTranslation();
    const [editing, setEditing] = useState(false);
    const [day, setDay] = useState('');
    const inputId = useId();
    const editable = open && onChange !== undefined;

    if (!dueAt && !editable) return null;

    const date = dueAt
        ? new Date(dueAt).toLocaleDateString(locale === 'vi' ? 'vi-VN' : 'en-US', { dateStyle: 'medium' })
        : '';
    const overdue = open && dueAt !== null && new Date(dueAt) < new Date();
    const save = (next: string | null) => {
        setEditing(false);
        onChange?.(next);
    };

    return (
        <span className="inline-flex flex-wrap items-center gap-1">
            {dueAt && (
                <Badge variant={overdue ? 'warning' : 'default'} data-testid="approval-due">
                    {overdue ? <AlertTriangle className="h-3 w-3" /> : <Calendar className="h-3 w-3" />}
                    {overdue ? t('approvalInbox.overdue', { date }) : t('approvalInbox.due', { date })}
                </Badge>
            )}
            {editable && (
                <Popover
                    open={editing}
                    onOpenChange={(next) => {
                        if (next) setDay(dayFromDueAt(dueAt));
                        setEditing(next);
                    }}
                >
                    <PopoverTrigger asChild>
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            className="max-sm:h-11"
                            disabled={busy}
                            data-testid="approval-change-due"
                        >
                            {dueAt ? <Pencil className="h-3.5 w-3.5" /> : <Calendar className="h-3.5 w-3.5" />}
                            {dueAt ? t('approvalReview.changeDue') : t('approvalReview.addDue')}
                        </Button>
                    </PopoverTrigger>
                    <PopoverContent align="end" className="w-64 space-y-3 p-3">
                        <div className="space-y-1">
                            <Label htmlFor={inputId}>{t('approvalReview.dueLabel')}</Label>
                            <Input
                                id={inputId}
                                type="date"
                                min={today()}
                                value={day}
                                onChange={(e) => setDay(e.target.value)}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            {dueAt && (
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    className="max-sm:h-11"
                                    onClick={() => save(null)}
                                >
                                    {t('approvalReview.clearDue')}
                                </Button>
                            )}
                            <Button
                                type="button"
                                size="sm"
                                className="max-sm:h-11"
                                disabled={day < today() || day === dayFromDueAt(dueAt)}
                                onClick={() => save(dueAtFromDay(day))}
                                data-testid="approval-save-due"
                            >
                                {t('common.save')}
                            </Button>
                        </div>
                    </PopoverContent>
                </Popover>
            )}
        </span>
    );
}
