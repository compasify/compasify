import { Head, router, useForm } from '@inertiajs/react';
import { ChevronDown, ChevronRight, Plus, Trash2, Webhook } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { WebhookDto } from '@/types/m4';
import type { Organization, Project } from '@/types/org';

const SUPPORTED_EVENTS = [
    'issue.created',
    'issue.updated',
    'issue.deleted',
    'issue.commented',
    'sprint.started',
    'sprint.completed',
    'version.released',
];

export default function AdminWebhooks({
    webhooks,
    projects,
}: {
    organization: Organization;
    webhooks: WebhookDto[];
    projects: Project[];
}) {
    const { t } = useTranslation();
    const [showForm, setShowForm] = useState(webhooks.length === 0);
    const [expandedId, setExpandedId] = useState<number | null>(null);

    const form = useForm<{
        name: string;
        url: string;
        secret: string;
        project_id: string;
        events: string[];
        is_active: boolean;
    }>({
        name: '',
        url: '',
        secret: '',
        project_id: '',
        events: ['issue.created', 'issue.updated', 'issue.commented'],
        is_active: true,
    });

    const toggleEvent = (eventName: string) => {
        const current = form.data.events;
        if (current.includes(eventName)) {
            form.setData(
                'events',
                current.filter((e) => e !== eventName),
            );
        } else {
            form.setData('events', [...current, eventName]);
        }
    };

    const submit = (e: FormEvent) => {
        e.preventDefault();
        router.post(
            '/admin/webhooks',
            {
                name: form.data.name,
                url: form.data.url,
                secret: form.data.secret,
                project_id: form.data.project_id ? Number(form.data.project_id) : null,
                events: form.data.events,
                is_active: form.data.is_active,
            },
            {
                preserveScroll: true,
                onSuccess: () => {
                    form.reset('name', 'url', 'secret', 'project_id');
                    setShowForm(false);
                },
            },
        );
    };

    const toggleActive = (hook: WebhookDto) => {
        router.patch(`/admin/webhooks/${hook.id}`, { is_active: !hook.is_active }, { preserveScroll: true });
    };

    const remove = (hook: WebhookDto) => {
        if (window.confirm(`Delete webhook "${hook.name}"?`)) {
            router.delete(`/admin/webhooks/${hook.id}`, { preserveScroll: true });
        }
    };

    return (
        <AppShell>
            <Head title={t('m4.webhooks.title')} />
            <div className="mx-auto max-w-5xl space-y-6 p-6" data-testid="admin-webhooks-page">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-xl font-bold text-[var(--text-primary)]">
                            <Webhook className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('m4.webhooks.title')}</span>
                        </h1>
                        <p className="mt-1 text-sm text-[var(--text-muted)]">{t('m4.webhooks.subtitle')}</p>
                    </div>
                    <Button type="button" onClick={() => setShowForm((v) => !v)}>
                        <Plus className="mr-1.5 h-4 w-4" />
                        {t('m4.webhooks.create')}
                    </Button>
                </div>

                {showForm && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('m4.webhooks.create')}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={submit} className="space-y-4">
                                <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                                    <div>
                                        <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            Name
                                        </label>
                                        <Input
                                            value={form.data.name}
                                            onChange={(e) => form.setData('name', e.target.value)}
                                            placeholder="CI / Analytics Receiver"
                                            required
                                        />
                                    </div>
                                    <div>
                                        <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            {t('m4.webhooks.url')}
                                        </label>
                                        <Input
                                            type="url"
                                            value={form.data.url}
                                            onChange={(e) => form.setData('url', e.target.value)}
                                            placeholder="https://hooks.example.com/compasify"
                                            required
                                        />
                                    </div>
                                    <div>
                                        <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            HMAC-SHA256 Secret
                                        </label>
                                        <Input
                                            type="password"
                                            value={form.data.secret}
                                            onChange={(e) => form.setData('secret', e.target.value)}
                                            placeholder="Signing secret"
                                            required
                                        />
                                    </div>
                                    <div>
                                        <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            Scope (optional project)
                                        </label>
                                        <select
                                            value={form.data.project_id}
                                            onChange={(e) => form.setData('project_id', e.target.value)}
                                            className="h-9 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 text-sm text-[var(--text-primary)]"
                                        >
                                            <option value="">All organization projects</option>
                                            {projects.map((p) => (
                                                <option key={p.id} value={String(p.id)}>
                                                    {p.key} — {p.name}
                                                </option>
                                            ))}
                                        </select>
                                    </div>
                                </div>

                                <div>
                                    <div className="mb-2 text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        {t('m4.webhooks.events')}
                                    </div>
                                    <div className="flex flex-wrap gap-2">
                                        {SUPPORTED_EVENTS.map((ev) => {
                                            const active = form.data.events.includes(ev);
                                            return (
                                                <button
                                                    key={ev}
                                                    type="button"
                                                    onClick={() => toggleEvent(ev)}
                                                    className={`rounded-md border px-2.5 py-1 font-mono text-xs transition ${
                                                        active
                                                            ? 'border-[var(--accent-bg)] bg-[var(--accent-bg)]/10 text-[var(--accent-fg)]'
                                                            : 'border-[var(--border-default)] text-[var(--text-muted)]'
                                                    }`}
                                                >
                                                    {ev}
                                                </button>
                                            );
                                        })}
                                    </div>
                                </div>

                                <div className="flex justify-end gap-2">
                                    <Button type="button" variant="ghost" onClick={() => setShowForm(false)}>
                                        Cancel
                                    </Button>
                                    <Button type="submit" disabled={form.processing}>
                                        Save Webhook
                                    </Button>
                                </div>
                            </form>
                        </CardContent>
                    </Card>
                )}

                <div className="space-y-3">
                    {webhooks.length === 0 ? (
                        <Card>
                            <CardContent className="py-10 text-center text-sm text-[var(--text-muted)]">
                                No outbound webhooks configured yet.
                            </CardContent>
                        </Card>
                    ) : (
                        webhooks.map((hook) => {
                            const isExpanded = expandedId === hook.id;
                            return (
                                <Card key={hook.id} data-testid={`webhook-card-${hook.id}`}>
                                    <CardContent className="p-4 space-y-3">
                                        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                                            <div className="min-w-0 space-y-1">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <span className="font-semibold text-[var(--text-primary)]">
                                                        {hook.name}
                                                    </span>
                                                    <Badge variant={hook.is_active ? 'success' : 'default'}>
                                                        {hook.is_active ? 'Active' : 'Paused'}
                                                    </Badge>
                                                </div>
                                                <div className="truncate font-mono text-xs text-[var(--text-muted)]">
                                                    {hook.url}
                                                </div>
                                                <div className="flex flex-wrap gap-1.5 pt-1">
                                                    {(hook.events ?? []).map((ev) => (
                                                        <Badge
                                                            key={ev}
                                                            variant="outline"
                                                            className="font-mono text-[10px]"
                                                        >
                                                            {ev}
                                                        </Badge>
                                                    ))}
                                                </div>
                                            </div>
                                            <div className="flex items-center gap-3">
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    onClick={() => setExpandedId(isExpanded ? null : hook.id)}
                                                >
                                                    {isExpanded ? (
                                                        <ChevronDown className="mr-1 h-4 w-4" />
                                                    ) : (
                                                        <ChevronRight className="mr-1 h-4 w-4" />
                                                    )}
                                                    {t('m4.webhooks.deliveries')} ({hook.deliveries?.length ?? 0})
                                                </Button>
                                                <Switch
                                                    checked={hook.is_active}
                                                    onCheckedChange={() => toggleActive(hook)}
                                                />
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="text-rose-500 hover:text-rose-600"
                                                    onClick={() => remove(hook)}
                                                >
                                                    <Trash2 className="h-4 w-4" />
                                                </Button>
                                            </div>
                                        </div>

                                        {isExpanded && (
                                            <div className="border-t border-[var(--border-default)] pt-3 space-y-2">
                                                {(hook.deliveries ?? []).length === 0 ? (
                                                    <p className="text-xs text-[var(--text-muted)]">
                                                        No webhook deliveries recorded yet.
                                                    </p>
                                                ) : (
                                                    hook.deliveries.map((d) => (
                                                        <div
                                                            key={d.id}
                                                            className="flex flex-wrap items-center justify-between gap-2 rounded bg-[var(--bg-subtle)] px-3 py-2 text-xs"
                                                        >
                                                            <div className="flex items-center gap-2">
                                                                <Badge
                                                                    variant={
                                                                        d.response_status && d.response_status < 300
                                                                            ? 'success'
                                                                            : 'danger'
                                                                    }
                                                                >
                                                                    {d.response_status ?? 'ERR'}
                                                                </Badge>
                                                                <span className="font-mono text-[var(--text-primary)]">
                                                                    {d.event_name}
                                                                </span>
                                                                <span className="text-[var(--text-muted)]">
                                                                    Attempt {d.attempt}
                                                                </span>
                                                            </div>
                                                            <div className="text-[var(--text-muted)]">
                                                                {d.error_message
                                                                    ? d.error_message
                                                                    : new Date(d.delivered_at).toLocaleString()}
                                                            </div>
                                                        </div>
                                                    ))
                                                )}
                                            </div>
                                        )}
                                    </CardContent>
                                </Card>
                            );
                        })
                    )}
                </div>
            </div>
        </AppShell>
    );
}
