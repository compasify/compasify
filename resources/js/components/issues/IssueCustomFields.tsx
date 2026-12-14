import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { UserSummary } from '@/types/auth';
import type { CustomFieldDto } from '@/types/search';
import { CustomFieldInput } from './CustomFieldRenderer';

export function IssueCustomFields({
    issueId,
    fields,
    values,
    users,
    canEdit,
    onSaved,
}: {
    issueId: number;
    fields: CustomFieldDto[];
    values?: Record<string, unknown> | null;
    users: UserSummary[];
    canEdit: boolean;
    onSaved: () => void;
}) {
    const { t } = useTranslation();
    const [draft, setDraft] = useState<Record<string, unknown>>({});
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const entries = Object.entries(draft).filter(([key]) => fields.some((field) => key === `cf_${field.id}`));
    if (!fields.length) return null;

    async function save() {
        if (!canEdit || busy || !entries.length) return;
        setBusy(true);
        setError('');
        try {
            const response = await fetch(`/issues/${issueId}`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ custom_fields: Object.fromEntries(entries) }),
            });
            if (!response.ok || !response.headers.get('content-type')?.includes('application/json')) {
                const body = await response.json().catch(() => null);
                const details = [body?.errors?.custom_fields].flat()[0];
                throw new Error(typeof details === 'string' ? details : t('agile.board.updateFailed'));
            }
            onSaved();
            setDraft({});
        } catch (failure) {
            setError(failure instanceof Error ? failure.message : t('agile.board.updateFailed'));
        } finally {
            setBusy(false);
        }
    }

    return (
        <div className="space-y-2.5 border-t border-[var(--border-subtle)] pt-3">
            <h3 className="text-xs font-medium text-[var(--text-secondary)]">{t('nav.customFields')}</h3>
            {fields.map((field) => {
                const key = `cf_${field.id}`;
                return (
                    <div key={key} className="space-y-1">
                        <span className="text-[11px] text-[var(--text-muted)]">
                            {field.name}
                            {field.is_required && <span className="ml-1 text-rose-500">*</span>}
                        </span>
                        <CustomFieldInput
                            field={field}
                            value={Object.hasOwn(draft, key) ? draft[key] : values?.[key]}
                            users={users}
                            disabled={!canEdit || busy}
                            onChange={(value) => setDraft((current) => ({ ...current, [key]: value }))}
                        />
                    </div>
                );
            })}
            {error && (
                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                    {error}
                </p>
            )}
            {canEdit && !!entries.length && (
                <div className="flex justify-end gap-2">
                    <Button
                        type="button"
                        size="sm"
                        variant="ghost"
                        disabled={busy}
                        onClick={() => {
                            setDraft({});
                            setError('');
                        }}
                    >
                        {t('common.cancel')}
                    </Button>
                    <Button type="button" size="sm" disabled={busy} onClick={() => void save()}>
                        {t(busy ? 'common.saving' : 'common.save')}
                    </Button>
                </div>
            )}
        </div>
    );
}
