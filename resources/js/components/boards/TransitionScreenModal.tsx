import { useEffect, useState } from 'react';
import { CustomFieldInput } from '@/components/issues/CustomFieldRenderer';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { AvailableTransitionDto, BoardMetadata } from '@/types/board';
import type { CustomFieldDto } from '@/types/m3';

export interface TransitionSubmitPayload {
    transition_id: number;
    to_status_id: number;
    resolution_id?: number;
    assignee_id?: number;
    priority_id?: number;
    team_id?: number;
    epic_id?: number;
    story_points?: number;
    start_date?: string;
    due_date?: string;
    comment?: string;
    fields: Record<string, unknown>;
}

export function TransitionScreenModal({
    open,
    onOpenChange,
    issueKey,
    transition,
    metadata,
    submitting = false,
    error = null,
    onSubmit,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    issueKey: string;
    transition: AvailableTransitionDto | null;
    metadata: Pick<BoardMetadata, 'resolutions' | 'users' | 'priorities' | 'teams'> & {
        epics: { id: number; key: string; summary: string }[];
        customFields?: CustomFieldDto[];
    };
    submitting?: boolean;
    error?: string | null;
    onSubmit: (payload: TransitionSubmitPayload) => void;
}) {
    const { t } = useTranslation();
    const [values, setValues] = useState<Record<string, unknown>>({});
    const [comment, setComment] = useState('');

    useEffect(() => {
        if (open) {
            const initial: Record<string, string> = {};
            const defaultRes = metadata.resolutions.find((r) => r.is_default) ?? metadata.resolutions[0];
            if (transition?.transition_fields.some((f) => f.field === 'resolution_id') && defaultRes) {
                initial.resolution_id = String(defaultRes.id);
            }
            setValues(initial);
            setComment('');
        }
    }, [open, transition, metadata.resolutions]);

    if (!transition) return null;

    const handleSubmit = (e: React.FormEvent) => {
        e.preventDefault();
        const fields: Record<string, unknown> = {};
        const payload: TransitionSubmitPayload = {
            transition_id: transition.id,
            to_status_id: transition.to_status_id,
            fields,
        };

        for (const tf of transition.transition_fields) {
            const raw = values[tf.field];
            if (raw === undefined || raw === null || raw === '') continue;
            if (tf.field === 'resolution_id') {
                payload.resolution_id = Number(raw);
                fields.resolution_id = Number(raw);
            } else if (tf.field === 'assignee_id') {
                payload.assignee_id = Number(raw);
                fields.assignee_id = Number(raw);
            } else if (tf.field === 'priority_id') {
                payload.priority_id = Number(raw);
                fields.priority_id = Number(raw);
            } else if (tf.field === 'team_id') {
                payload.team_id = Number(raw);
                fields.team_id = Number(raw);
            } else if (tf.field === 'epic_id') {
                payload.epic_id = Number(raw);
                fields.epic_id = Number(raw);
            } else if (tf.field === 'story_points') {
                payload.story_points = Number(raw);
                fields.story_points = Number(raw);
            } else if (tf.field === 'start_date' && typeof raw === 'string') {
                payload.start_date = raw;
                fields.start_date = raw;
            } else if (tf.field === 'due_date' && typeof raw === 'string') {
                payload.due_date = raw;
                fields.due_date = raw;
            } else {
                fields[tf.field] = raw;
            }
        }

        if (comment.trim()) {
            payload.comment = comment.trim();
        }
        onSubmit(payload);
    };

    const setField = (key: string, val: unknown) => setValues((prev) => ({ ...prev, [key]: val }));

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-md" data-testid="transition-screen-modal">
                <DialogHeader>
                    <DialogTitle>
                        {issueKey} · {t('m2.workflows.transitionModalTitle', { name: transition.name })}
                    </DialogTitle>
                </DialogHeader>
                <form onSubmit={handleSubmit} className="space-y-4">
                    {error && (
                        <div className="rounded-md border border-[var(--danger-fg)]/40 bg-[var(--danger-fg)]/10 px-3 py-2 text-xs text-[var(--danger-fg)]">
                            {error}
                        </div>
                    )}

                    {transition.transition_fields.map((tf) => {
                        const rawVal = values[tf.field];
                        const val =
                            typeof rawVal === 'string' ? rawVal : typeof rawVal === 'number' ? String(rawVal) : '';
                        const reqMark = tf.required ? ' *' : '';

                        if (tf.field.startsWith('cf_')) {
                            const cfId = Number(tf.field.slice(3));
                            const cf = metadata.customFields?.find((x) => x.id === cfId);
                            if (cf) {
                                return (
                                    <div key={tf.field} className="space-y-1">
                                        <Label>
                                            {tf.label || cf.name}
                                            {reqMark}
                                        </Label>
                                        <CustomFieldInput
                                            field={cf}
                                            value={rawVal}
                                            users={metadata.users}
                                            onChange={(next) => setField(tf.field, next)}
                                        />
                                    </div>
                                );
                            }
                        }

                        if (tf.field === 'resolution_id') {
                            return (
                                <div key={tf.field} className="space-y-1">
                                    <Label>
                                        {tf.label || t('issues.resolution')}
                                        {reqMark}
                                    </Label>
                                    <Select value={val} onValueChange={(v) => setField('resolution_id', v)}>
                                        <SelectTrigger data-testid="transition-field-resolution_id">
                                            <SelectValue placeholder={t('m5Extra.selectResolution')} />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {metadata.resolutions.map((r) => (
                                                <SelectItem key={r.id} value={String(r.id)}>
                                                    {r.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            );
                        }

                        if (tf.field === 'assignee_id') {
                            return (
                                <div key={tf.field} className="space-y-1">
                                    <Label>
                                        {tf.label || t('issues.assignee')}
                                        {reqMark}
                                    </Label>
                                    <Select value={val} onValueChange={(v) => setField('assignee_id', v)}>
                                        <SelectTrigger data-testid="transition-field-assignee_id">
                                            <SelectValue placeholder={t('m5Extra.selectAssignee')} />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {metadata.users.map((u) => (
                                                <SelectItem key={u.id} value={String(u.id)}>
                                                    {u.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            );
                        }

                        if (tf.field === 'priority_id') {
                            return (
                                <div key={tf.field} className="space-y-1">
                                    <Label>
                                        {tf.label || t('issues.priority')}
                                        {reqMark}
                                    </Label>
                                    <Select value={val} onValueChange={(v) => setField('priority_id', v)}>
                                        <SelectTrigger data-testid="transition-field-priority_id">
                                            <SelectValue placeholder={t('m5Extra.selectPriority')} />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {metadata.priorities.map((p) => (
                                                <SelectItem key={p.id} value={String(p.id)}>
                                                    {p.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            );
                        }

                        if (tf.field === 'team_id') {
                            return (
                                <div key={tf.field} className="space-y-1">
                                    <Label>
                                        {tf.label || t('issues.team')}
                                        {reqMark}
                                    </Label>
                                    <Select value={val} onValueChange={(v) => setField('team_id', v)}>
                                        <SelectTrigger>
                                            <SelectValue placeholder={t('m5Extra.selectTeamPlaceholder')} />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {metadata.teams.map((tm) => (
                                                <SelectItem key={tm.id} value={String(tm.id)}>
                                                    @{tm.handle}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            );
                        }

                        if (tf.field === 'story_points') {
                            return (
                                <div key={tf.field} className="space-y-1">
                                    <Label>
                                        {tf.label || t('issues.storyPoints')}
                                        {reqMark}
                                    </Label>
                                    <Input
                                        type="number"
                                        step="0.5"
                                        min="0"
                                        value={val}
                                        onChange={(e) => setField('story_points', e.target.value)}
                                        required={tf.required}
                                        data-testid="transition-field-story_points"
                                    />
                                </div>
                            );
                        }

                        if (tf.field === 'due_date' || tf.field === 'start_date') {
                            return (
                                <div key={tf.field} className="space-y-1">
                                    <Label>
                                        {tf.label ||
                                            (tf.field === 'due_date' ? t('issues.dueDate') : t('issues.startDate'))}
                                        {reqMark}
                                    </Label>
                                    <Input
                                        type="date"
                                        value={val}
                                        onChange={(e) => setField(tf.field, e.target.value)}
                                        required={tf.required}
                                    />
                                </div>
                            );
                        }

                        return (
                            <div key={tf.field} className="space-y-1">
                                <Label>
                                    {tf.label || tf.field}
                                    {reqMark}
                                </Label>
                                <Input
                                    value={val}
                                    onChange={(e) => setField(tf.field, e.target.value)}
                                    required={tf.required}
                                />
                            </div>
                        );
                    })}

                    <div className="space-y-1">
                        <Label htmlFor="transition-comment">
                            {t('m2.workflows.transitionCommentLabel')}
                            {transition.requires_comment ? ' *' : ''}
                        </Label>
                        <Textarea
                            id="transition-comment"
                            value={comment}
                            onChange={(e) => setComment(e.target.value)}
                            required={transition.requires_comment}
                            rows={3}
                            placeholder={t('issues.commentPlaceholder')}
                            data-testid="transition-comment-input"
                        />
                    </div>

                    <div className="flex justify-end gap-2">
                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={submitting} data-testid="transition-submit-btn">
                            {submitting ? t('common.saving') : t('m2.workflows.transitionSubmit')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
