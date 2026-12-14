import { router } from '@inertiajs/react';
import { Plus } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { openIssueCreate } from '@/layouts/AppShell';
import type { IssueTypeDto } from '@/types/issue';

interface Props {
    projectId: number;
    issueTypes: IssueTypeDto[];
    disabled: boolean;
}

export function TableCreateRow({ projectId, issueTypes, disabled }: Props) {
    const { t } = useTranslation();
    const types = issueTypes.filter((type) => !type.is_subtask && type.hierarchy_level > 0);
    const [typeId, setTypeId] = useState<number>();
    const type = types.find((item) => item.id === typeId) ?? types.find((item) => item.slug === 'task') ?? types[0];
    const [summary, setSummary] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    if (!type) return null;

    function create() {
        if (disabled || busy || !summary.trim()) return;
        setBusy(true);
        setError('');
        router.post(
            `/projects/${projectId}/issues`,
            { issue_type_id: type.id, summary: summary.trim(), redirect_back: true },
            {
                preserveScroll: true,
                onSuccess: () => setSummary(''),
                onError: (errors) => {
                    setError(Object.values(errors).join(' '));
                    if (errors.custom_fields) {
                        openIssueCreate({
                            projectId,
                            issue_type_id: type.id,
                            summary: summary.trim(),
                            redirect_back: true,
                        });
                    }
                },
                onFinish: () => setBusy(false),
            },
        );
    }

    return (
        <form
            className="flex flex-wrap items-center gap-2 border-t border-[var(--border-default)] px-3 py-1.5 text-xs"
            onSubmit={(event) => {
                event.preventDefault();
                create();
            }}
        >
            <Plus className="size-4 text-[var(--text-muted)]" />
            <select
                aria-label={t('globalCreate.issueTypeLabel')}
                className="h-7 max-w-36 truncate bg-transparent"
                disabled={busy || disabled}
                value={type.id}
                onChange={(event) => setTypeId(Number(event.target.value))}
            >
                {types.map((item) => (
                    <option key={item.id} value={item.id}>
                        {item.name}
                    </option>
                ))}
            </select>
            <Input
                className="h-7 min-w-40 flex-1 text-xs"
                aria-label={t('globalCreate.summaryLabel')}
                placeholder={t('globalCreate.summaryPlaceholder')}
                value={summary}
                readOnly={busy || disabled}
                onChange={(event) => setSummary(event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === 'Escape' && !busy) {
                        setSummary('');
                        setError('');
                    }
                }}
            />
            <Button type="submit" size="sm" className="h-7 text-xs" disabled={busy || disabled || !summary.trim()}>
                {busy ? t('common.creating') : t('common.create')}
            </Button>
            {error && (
                <span role="alert" className="w-full text-[var(--danger-fg)]">
                    {error}
                </span>
            )}
        </form>
    );
}
