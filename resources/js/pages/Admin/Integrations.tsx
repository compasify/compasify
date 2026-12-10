import { Head, router, useForm } from '@inertiajs/react';
import { Check, Copy, GitBranch, Plus, Trash2 } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { DevIntegrationDto, DevProvider } from '@/types/m4';
import type { Organization } from '@/types/org';

export default function AdminIntegrations({
    integrations,
}: {
    organization: Organization;
    integrations: DevIntegrationDto[];
}) {
    const { t } = useTranslation();
    const [copiedId, setCopiedId] = useState<number | null>(null);
    const [showForm, setShowForm] = useState(integrations.length === 0);

    const form = useForm<{
        provider: DevProvider;
        name: string;
        webhook_secret: string;
        api_token: string;
        repo_filter: string;
        smart_transitions_enabled: boolean;
        is_active: boolean;
    }>({
        provider: 'github',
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
                form.reset('name', 'webhook_secret', 'api_token', 'repo_filter');
                setShowForm(false);
            },
        });
    };

    const toggleSmartTransitions = (item: DevIntegrationDto) => {
        router.patch(
            `/admin/integrations/${item.id}`,
            { smart_transitions_enabled: !item.smart_transitions_enabled },
            { preserveScroll: true },
        );
    };

    const toggleActive = (item: DevIntegrationDto) => {
        router.patch(`/admin/integrations/${item.id}`, { is_active: !item.is_active }, { preserveScroll: true });
    };

    const remove = (item: DevIntegrationDto) => {
        if (window.confirm(`Delete integration "${item.name}"?`)) {
            router.delete(`/admin/integrations/${item.id}`, { preserveScroll: true });
        }
    };

    const copyUrl = async (item: DevIntegrationDto) => {
        try {
            await navigator.clipboard.writeText(item.webhook_url);
            setCopiedId(item.id);
            setTimeout(() => setCopiedId((prev) => (prev === item.id ? null : prev)), 2000);
        } catch {
            // Clipboard may be unavailable in insecure contexts
        }
    };

    return (
        <AppShell>
            <Head title={t('m4.integrations.title')} />
            <div className="mx-auto max-w-5xl space-y-6 p-6" data-testid="admin-integrations-page">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-xl font-bold text-[var(--text-primary)]">
                            <GitBranch className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('m4.integrations.title')}</span>
                        </h1>
                        <p className="mt-1 text-sm text-[var(--text-muted)]">{t('m4.integrations.subtitle')}</p>
                    </div>
                    <Button
                        type="button"
                        onClick={() => setShowForm((v) => !v)}
                        data-testid="toggle-add-integration-btn"
                    >
                        <Plus className="mr-1.5 h-4 w-4" />
                        {t('m4.integrations.create')}
                    </Button>
                </div>

                {showForm && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('m4.integrations.create')}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={submit} className="grid grid-cols-1 gap-4 md:grid-cols-2">
                                <div>
                                    <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        {t('m4.integrations.provider')}
                                    </label>
                                    <select
                                        value={form.data.provider}
                                        onChange={(e) => form.setData('provider', e.target.value as DevProvider)}
                                        className="h-9 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 text-sm text-[var(--text-primary)]"
                                    >
                                        <option value="github">GitHub</option>
                                        <option value="gitlab">GitLab</option>
                                    </select>
                                </div>
                                <div>
                                    <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        Name
                                    </label>
                                    <Input
                                        value={form.data.name}
                                        onChange={(e) => form.setData('name', e.target.value)}
                                        placeholder="Core Engineering GitHub"
                                        required
                                    />
                                    {form.errors.name && (
                                        <p className="mt-1 text-xs text-rose-500">{form.errors.name}</p>
                                    )}
                                </div>
                                <div>
                                    <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        {t('m4.integrations.webhookSecret')}
                                    </label>
                                    <Input
                                        type="password"
                                        value={form.data.webhook_secret}
                                        onChange={(e) => form.setData('webhook_secret', e.target.value)}
                                        placeholder="HMAC / Token secret"
                                        required
                                    />
                                    {form.errors.webhook_secret && (
                                        <p className="mt-1 text-xs text-rose-500">{form.errors.webhook_secret}</p>
                                    )}
                                </div>
                                <div>
                                    <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        {t('m4.integrations.repoFilter')}
                                    </label>
                                    <Input
                                        value={form.data.repo_filter}
                                        onChange={(e) => form.setData('repo_filter', e.target.value)}
                                        placeholder="acme/*"
                                    />
                                </div>
                                <div>
                                    <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        API Token (optional)
                                    </label>
                                    <Input
                                        type="password"
                                        value={form.data.api_token}
                                        onChange={(e) => form.setData('api_token', e.target.value)}
                                        placeholder="Optional PAT for link enrichment"
                                    />
                                </div>
                                <div className="flex items-end gap-6 pb-1">
                                    <label className="flex items-center gap-2 text-sm text-[var(--text-primary)]">
                                        <Switch
                                            checked={form.data.smart_transitions_enabled}
                                            onCheckedChange={(checked) =>
                                                form.setData('smart_transitions_enabled', checked)
                                            }
                                        />
                                        <span>{t('m4.integrations.smartTransitions')}</span>
                                    </label>
                                </div>
                                <div className="md:col-span-2 flex justify-end gap-2">
                                    <Button type="button" variant="ghost" onClick={() => setShowForm(false)}>
                                        Cancel
                                    </Button>
                                    <Button type="submit" disabled={form.processing}>
                                        Save Integration
                                    </Button>
                                </div>
                            </form>
                        </CardContent>
                    </Card>
                )}

                <div className="space-y-3">
                    {integrations.length === 0 ? (
                        <Card>
                            <CardContent className="py-10 text-center text-sm text-[var(--text-muted)]">
                                No GitHub or GitLab integrations configured yet.
                            </CardContent>
                        </Card>
                    ) : (
                        integrations.map((item) => (
                            <Card key={item.id} data-testid={`integration-card-${item.id}`}>
                                <CardContent className="flex flex-col gap-3 p-4 sm:flex-row sm:items-center sm:justify-between">
                                    <div className="min-w-0 space-y-1.5">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <Badge variant="outline" className="uppercase">
                                                {item.provider}
                                            </Badge>
                                            <span className="font-semibold text-[var(--text-primary)]">
                                                {item.name}
                                            </span>
                                            {item.repo_filter && (
                                                <Badge variant="outline" className="font-mono text-xs">
                                                    {item.repo_filter}
                                                </Badge>
                                            )}
                                            <Badge variant={item.is_active ? 'success' : 'default'}>
                                                {item.is_active ? 'Active' : 'Paused'}
                                            </Badge>
                                        </div>
                                        <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--text-muted)]">
                                            <span className="font-medium">{t('m4.integrations.webhookUrl')}:</span>
                                            <code className="rounded bg-[var(--bg-subtle)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-primary)]">
                                                {item.webhook_url}
                                            </code>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="h-6 px-2"
                                                onClick={() => void copyUrl(item)}
                                            >
                                                {copiedId === item.id ? (
                                                    <Check className="h-3.5 w-3.5 text-emerald-500" />
                                                ) : (
                                                    <Copy className="h-3.5 w-3.5" />
                                                )}
                                            </Button>
                                        </div>
                                    </div>
                                    <div className="flex flex-wrap items-center gap-4">
                                        <label className="flex items-center gap-2 text-xs text-[var(--text-muted)]">
                                            <Switch
                                                checked={item.smart_transitions_enabled}
                                                onCheckedChange={() => toggleSmartTransitions(item)}
                                            />
                                            <span>{t('m4.integrations.smartTransitions')}</span>
                                        </label>
                                        <label className="flex items-center gap-2 text-xs text-[var(--text-muted)]">
                                            <Switch
                                                checked={item.is_active}
                                                onCheckedChange={() => toggleActive(item)}
                                            />
                                            <span>Active</span>
                                        </label>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            className="text-rose-500 hover:text-rose-600"
                                            onClick={() => remove(item)}
                                        >
                                            <Trash2 className="h-4 w-4" />
                                        </Button>
                                    </div>
                                </CardContent>
                            </Card>
                        ))
                    )}
                </div>
            </div>
        </AppShell>
    );
}
