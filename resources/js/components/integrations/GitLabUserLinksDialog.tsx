import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { GitLabInstanceDto } from '@/types/enterprise-integrations';
import { Plus, Trash2 } from 'lucide-react';
import { SettingsNote } from '@/components/settings/SettingsPrimitives';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';

type LinkRow = { key: number; member_email: string; gitlab_username: string; commit_email: string };
type LinkDto = { member_email: string; gitlab_username: string | null; commit_email: string | null };

let nextKey = 0;
const toRow = (link?: LinkDto): LinkRow => ({
    key: nextKey++,
    member_email: link?.member_email ?? '',
    gitlab_username: link?.gitlab_username ?? '',
    commit_email: link?.commit_email ?? '',
});

export function GitLabUserLinksDialog({ instance, onClose }: { instance: GitLabInstanceDto; onClose: () => void }) {
    const { t } = useTranslation();
    const url = `/admin/gitlab-instances/${instance.id}/user-links`;
    const [rows, setRows] = useState<LinkRow[] | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);

    useEffect(() => {
        const controller = new AbortController();
        fetch(url, { headers: { Accept: 'application/json' }, signal: controller.signal })
            .then(async (res) => {
                if (!res.ok) throw new Error(String(res.status));
                const data = (await res.json()) as { links: LinkDto[] };
                setRows(data.links.map(toRow));
            })
            .catch(() => {
                if (!controller.signal.aborted) setError(t('enterpriseIntegrations.gitlab.userLinksFailed'));
            });
        return () => controller.abort();
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [url]);

    const change = (key: number, patch: Partial<LinkRow>) =>
        setRows((current) => current?.map((row) => (row.key === key ? { ...row, ...patch } : row)) ?? null);

    const save = async (event: React.FormEvent) => {
        event.preventDefault();
        if (!rows) return;
        setSaving(true);
        setError(null);
        try {
            const res = await fetch(url, {
                method: 'PUT',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    links: rows.map(({ member_email, gitlab_username, commit_email }) => ({
                        member_email,
                        gitlab_username,
                        commit_email,
                    })),
                }),
            });
            if (!res.ok) {
                const data = (await res.json().catch(() => null)) as { message?: string } | null;
                setError(
                    res.status === 422 && data?.message
                        ? data.message
                        : t('enterpriseIntegrations.gitlab.userLinksFailed'),
                );
                return;
            }
            toast.success(t('enterpriseIntegrations.gitlab.userLinksSaved'));
            onClose();
        } catch {
            setError(t('enterpriseIntegrations.gitlab.userLinksFailed'));
        } finally {
            setSaving(false);
        }
    };

    const fields = [
        ['member_email', 'userLinksMember', 'email', true],
        ['gitlab_username', 'userLinksUsername', 'text', false],
        ['commit_email', 'userLinksCommitEmail', 'email', false],
    ] as const;

    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent
                className="max-w-2xl"
                header={
                    <DialogHeader>
                        <DialogTitle>
                            {t('enterpriseIntegrations.gitlab.userLinks')} · {instance.name}
                        </DialogTitle>
                    </DialogHeader>
                }
            >
                <form onSubmit={(event) => void save(event)} className="space-y-4">
                    <p className="text-xs text-[var(--text-muted)]">
                        {t('enterpriseIntegrations.gitlab.userLinksDesc')}
                    </p>
                    {error && (
                        <SettingsNote role="alert" tone="danger">
                            {error}
                        </SettingsNote>
                    )}
                    {rows?.length === 0 && (
                        <p className="text-xs text-[var(--text-muted)]">
                            {t('enterpriseIntegrations.gitlab.userLinksEmpty')}
                        </p>
                    )}
                    {rows?.map((row) => (
                        <div
                            key={row.key}
                            className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-2 border-t border-[var(--border-subtle)] pt-3 sm:grid-cols-[1fr_1fr_1fr_auto] sm:border-t-0 sm:pt-0"
                        >
                            {fields.map(([field, label, type, required]) => (
                                <Input
                                    key={field}
                                    type={type}
                                    required={required}
                                    value={row[field]}
                                    className="max-sm:col-start-1"
                                    aria-label={t(`enterpriseIntegrations.gitlab.${label}`)}
                                    placeholder={t(`enterpriseIntegrations.gitlab.${label}`)}
                                    onChange={(event) => change(row.key, { [field]: event.target.value })}
                                />
                            ))}
                            <Button
                                type="button"
                                size="icon"
                                variant="ghost"
                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] max-sm:col-start-2 max-sm:row-start-1 max-sm:size-11"
                                aria-label={t('common.delete')}
                                onClick={() => setRows(rows.filter((other) => other.key !== row.key))}
                            >
                                <Trash2 className="size-3.5" />
                            </Button>
                        </div>
                    ))}
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <Button
                            className="max-sm:h-11"
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={!rows}
                            onClick={() => setRows([...(rows ?? []), toRow()])}
                        >
                            <Plus className="mr-1 size-3.5" />
                            {t('enterpriseIntegrations.gitlab.userLinksAdd')}
                        </Button>
                        <Button type="submit" disabled={!rows || saving}>
                            {t('common.save')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
