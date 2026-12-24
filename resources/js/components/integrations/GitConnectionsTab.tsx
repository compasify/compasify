import { router, useForm } from '@inertiajs/react';
import { Check, Copy, GitBranch, Plus, Trash2 } from 'lucide-react';
import { type FormEvent, useEffect, useId, useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import {
    SettingsCard,
    SettingsColumns,
    SettingsField,
    SettingsIcon,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { DevIntegrationDto, DevProvider } from '@/types/automation';

const PROVIDER_LABELS: Record<DevProvider, string> = { github: 'GitHub', gitlab: 'GitLab' };

const COLUMNS = 'lg:grid lg:grid-cols-[minmax(0,1fr)_9rem_6rem_2rem] lg:items-center lg:gap-4';

/** Connections made from a project repeat the repository in their name, so the repository alone is enough. */
export function connectionTitle(item: Pick<DevIntegrationDto, 'name' | 'repo_filter'>): {
    title: string;
    filter: string | null;
} {
    const filter = item.repo_filter?.trim() || null;
    if (!filter) return { title: item.name, filter: null };
    const repository = filter.replace(/^https?:\/\/[^/]+\//, '');
    return item.name.endsWith(filter) ? { title: repository, filter: null } : { title: item.name, filter: repository };
}

export function GitConnectionsTab({ integrations }: { integrations: DevIntegrationDto[] }) {
    const { t } = useTranslation();
    const [adding, setAdding] = useState(false);
    const [deleteTarget, setDeleteTarget] = useState<DevIntegrationDto | null>(null);

    const confirmRemove = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/integrations/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
        });
    };

    return (
        <>
            {integrations.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('platform.integrations.empty')}
                    description={t('platform.integrations.subtitle')}
                    actionLabel={t('platform.integrations.create')}
                    onAction={() => setAdding(true)}
                />
            ) : (
                <SettingsCard
                    title={t('platform.integrations.connected')}
                    count={integrations.length}
                    description={`${t('platform.integrations.autoStatus')}: ${t('platform.integrations.autoStatusHint')}`}
                    action={
                        <Button
                            type="button"
                            size="sm"
                            onClick={() => setAdding(true)}
                            data-testid="toggle-add-integration-btn"
                        >
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('platform.integrations.create')}
                        </Button>
                    }
                >
                    <SettingsColumns className={COLUMNS}>
                        <span>{t('platform.integrations.repository')}</span>
                        <span>{t('platform.integrations.autoStatus')}</span>
                        <span>{t('platform.integrations.receiving')}</span>
                        <span />
                    </SettingsColumns>
                    <SettingsRows>
                        {integrations.map((item) => (
                            <ConnectionRow key={item.id} item={item} onDelete={() => setDeleteTarget(item)} />
                        ))}
                    </SettingsRows>
                </SettingsCard>
            )}

            <AddConnectionDialog open={adding} onOpenChange={setAdding} />

            <AlertDialog open={deleteTarget !== null} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('ui.integrationDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {deleteTarget && (
                                <span className="mb-1 block font-medium break-all text-[var(--text-primary)]">
                                    {connectionTitle(deleteTarget).title}
                                </span>
                            )}
                            {t('ui.integrationDeleteDesc')}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmRemove}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}

function ConnectionRow({ item, onDelete }: { item: DevIntegrationDto; onDelete: () => void }) {
    const { t } = useTranslation();
    const { title, filter } = connectionTitle(item);

    const update = (change: Partial<Pick<DevIntegrationDto, 'smart_transitions_enabled' | 'is_active'>>) =>
        router.patch(`/admin/integrations/${item.id}`, change, { preserveScroll: true });

    return (
        <li
            className={cn(
                'relative space-y-3 px-5 py-3.5 transition-colors hover:bg-[var(--bg-surface)] lg:space-y-0',
                COLUMNS,
            )}
            data-testid={`integration-card-${item.id}`}
        >
            <div className={cn('flex min-w-0 items-center gap-3 pr-10 lg:pr-0', !item.is_active && 'opacity-60')}>
                <SettingsIcon icon={GitBranch} />
                <div className="min-w-0 flex-1">
                    <div className="flex min-w-0 items-center gap-2">
                        <span
                            className="truncate text-sm font-medium text-[var(--text-primary)]"
                            title={item.repo_filter ?? item.name}
                        >
                            {title}
                        </span>
                        <span className="shrink-0 text-xs text-[var(--text-muted)]">
                            {PROVIDER_LABELS[item.provider]}
                        </span>
                    </div>
                    {filter && (
                        <p className="truncate font-mono text-xs text-[var(--text-secondary)]" title={filter}>
                            {filter}
                        </p>
                    )}
                    <WebhookAddress url={item.webhook_url} name={title} />
                </div>
            </div>

            <label className="flex items-center justify-between gap-3 text-xs text-[var(--text-secondary)] lg:justify-start">
                <span className="lg:sr-only">{t('platform.integrations.autoStatus')}</span>
                <Switch
                    checked={item.smart_transitions_enabled}
                    disabled={!item.is_active}
                    aria-label={`${t('platform.integrations.autoStatus')}: ${title}`}
                    className="disabled:pointer-events-none disabled:opacity-50"
                    onCheckedChange={(checked) => update({ smart_transitions_enabled: checked })}
                />
            </label>

            <label className="flex items-center justify-between gap-3 text-xs text-[var(--text-secondary)] lg:justify-start">
                <span className="lg:sr-only">{t('platform.integrations.receiving')}</span>
                <Switch
                    checked={item.is_active}
                    aria-label={`${t('platform.integrations.receiving')}: ${title}`}
                    onCheckedChange={(checked) => update({ is_active: checked })}
                />
            </label>

            <div className="absolute top-3.5 right-4 lg:static">
                <Button
                    type="button"
                    size="icon"
                    variant="ghost"
                    title={t('common.delete')}
                    aria-label={`${t('common.delete')}: ${title}`}
                    className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                    onClick={onDelete}
                >
                    <Trash2 className="h-4 w-4" />
                </Button>
            </div>
        </li>
    );
}

function WebhookAddress({ url, name }: { url: string; name: string }) {
    const { t } = useTranslation();
    const [copied, setCopied] = useState(false);

    useEffect(() => {
        if (!copied) return;
        const timer = setTimeout(() => setCopied(false), 1500);
        return () => clearTimeout(timer);
    }, [copied]);

    const copy = async () => {
        try {
            await navigator.clipboard.writeText(url);
            setCopied(true);
        } catch {
            toast.error(t('common.copyFailed'));
        }
    };

    return (
        <div className="flex min-w-0 items-center gap-1 text-xs text-[var(--text-muted)]">
            <span className="shrink-0">Webhook</span>
            <code className="truncate font-mono text-[11px] select-all" title={url}>
                {url}
            </code>
            <Button
                type="button"
                size="icon"
                variant="ghost"
                className="h-6 w-6 shrink-0"
                title={copied ? t('common.copied') : t('common.copy')}
                aria-label={`${t('common.copy')} ${t('platform.integrations.webhookUrl')}: ${name}`}
                onClick={() => void copy()}
            >
                {copied ? <Check className="h-3 w-3 text-[var(--success-fg)]" /> : <Copy className="h-3 w-3" />}
            </Button>
        </div>
    );
}

function AddConnectionDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
    const { t } = useTranslation();
    const id = useId();
    const form = useForm<{
        provider: DevProvider;
        name: string;
        webhook_secret: string;
        api_token: string;
        repo_filter: string;
        smart_transitions_enabled: boolean;
        is_active: boolean;
    }>({
        provider: 'gitlab',
        name: '',
        webhook_secret: '',
        api_token: '',
        repo_filter: '',
        smart_transitions_enabled: true,
        is_active: true,
    });

    const submit = (e: FormEvent) => {
        e.preventDefault();
        form.post('/admin/integrations', {
            preserveScroll: true,
            onSuccess: () => {
                form.reset();
                onOpenChange(false);
            },
        });
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('platform.integrations.create')}</DialogTitle>
                        <DialogDescription>{t('platform.integrations.subtitle')}</DialogDescription>
                    </DialogHeader>
                }
            >
                <form onSubmit={submit} className="space-y-4">
                    <div className="grid gap-4 sm:grid-cols-[8rem_minmax(0,1fr)]">
                        <div className="space-y-1.5">
                            <Label htmlFor={`${id}-provider`}>{t('platform.integrations.provider')}</Label>
                            <Select
                                value={form.data.provider}
                                onValueChange={(value) => form.setData('provider', value as DevProvider)}
                            >
                                <SelectTrigger id={`${id}-provider`}>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="gitlab">GitLab</SelectItem>
                                    <SelectItem value="github">GitHub</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <SettingsField
                            id={`${id}-name`}
                            label={t('platform.integrations.name')}
                            error={form.errors.name}
                        >
                            <Input
                                id={`${id}-name`}
                                value={form.data.name}
                                onChange={(e) => form.setData('name', e.target.value)}
                                required
                            />
                        </SettingsField>
                    </div>
                    <SettingsField
                        id={`${id}-repository`}
                        label={t('platform.integrations.repoFilter')}
                        error={form.errors.repo_filter}
                    >
                        <Input
                            id={`${id}-repository`}
                            value={form.data.repo_filter}
                            onChange={(e) => form.setData('repo_filter', e.target.value)}
                            placeholder="acme/*"
                            className="font-mono"
                        />
                    </SettingsField>
                    <SettingsField
                        id={`${id}-secret`}
                        label={t('platform.integrations.webhookSecret')}
                        error={form.errors.webhook_secret}
                    >
                        <Input
                            id={`${id}-secret`}
                            type="password"
                            autoComplete="new-password"
                            value={form.data.webhook_secret}
                            onChange={(e) => form.setData('webhook_secret', e.target.value)}
                            placeholder={t('ui.integrationSecretPlaceholder')}
                            required
                        />
                    </SettingsField>
                    <SettingsField id={`${id}-token`} label={t('ui.apiTokenOptional')} error={form.errors.api_token}>
                        <Input
                            id={`${id}-token`}
                            type="password"
                            autoComplete="new-password"
                            value={form.data.api_token}
                            onChange={(e) => form.setData('api_token', e.target.value)}
                        />
                    </SettingsField>
                    <label className="flex cursor-pointer items-center justify-between gap-4 rounded-md border border-[var(--border-subtle)] px-3 py-2.5">
                        <span className="min-w-0">
                            <span className="block text-sm font-medium text-[var(--text-primary)]">
                                {t('platform.integrations.autoStatus')}
                            </span>
                            <span className="block text-xs text-[var(--text-muted)]">
                                {t('platform.integrations.autoStatusHint')}
                            </span>
                        </span>
                        <Switch
                            checked={form.data.smart_transitions_enabled}
                            onCheckedChange={(checked) => form.setData('smart_transitions_enabled', checked)}
                        />
                    </label>
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={form.processing}>
                            {t('common.save')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
