import { Head, router, useForm } from '@inertiajs/react';
import { ChevronDown, ChevronRight, Plus, Trash2, Webhook } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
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
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { type TranslationKey, useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import type { WebhookDto } from '@/types/automation';
import type { Organization, Project } from '@/types/org';

const DEFAULT_SUPPORTED_EVENTS = [
    'issue.created',
    'issue.updated',
    'issue.deleted',
    'issue.commented',
    'sprint.started',
    'sprint.completed',
    'version.released',
    'release.published',
];

const DEFAULT_DOCS_EVENTS = [
    'page.created',
    'page.updated',
    'page.published',
    'page.commented',
    'page.approval_requested',
    'page.approved',
    'page.verified_expired',
    'page.stale',
];

export default function AdminWebhooks({
    webhooks,
    projects,
    supportedEvents,
    docsWebhookEvents,
}: {
    organization: Organization;
    webhooks: WebhookDto[];
    projects: Project[];
    supportedEvents?: string[];
    docsWebhookEvents?: string[];
}) {
    const { t } = useTranslation();
    const td = (key: string) => t(key as TranslationKey);
    const docsEvents = docsWebhookEvents?.length ? docsWebhookEvents : DEFAULT_DOCS_EVENTS;
    const coreEvents = (supportedEvents?.length ? supportedEvents : DEFAULT_SUPPORTED_EVENTS).filter(
        (ev) => ev !== '*' && !docsEvents.includes(ev),
    );
    const [showForm, setShowForm] = useState(webhooks.length === 0);
    const [expandedId, setExpandedId] = useState<number | null>(null);
    const [deleteTarget, setDeleteTarget] = useState<WebhookDto | null>(null);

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
        project_id: '__all__',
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
                project_id:
                    form.data.project_id && form.data.project_id !== '__all__' ? Number(form.data.project_id) : null,
                events: form.data.events,
                is_active: form.data.is_active,
            },
            {
                preserveScroll: true,
                onSuccess: () => {
                    form.reset('name', 'url', 'secret');
                    form.setData('project_id', '__all__');
                    setShowForm(false);
                },
            },
        );
    };

    const toggleActive = (hook: WebhookDto) => {
        router.patch(`/admin/webhooks/${hook.id}`, { is_active: !hook.is_active }, { preserveScroll: true });
    };

    const confirmRemove = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/webhooks/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
        });
    };

    return (
        <OrgAdminLayout>
            <Head title={t('platform.webhooks.title')} />
            <div className="mx-auto max-w-5xl space-y-6 p-6" data-testid="admin-webhooks-page">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-xl font-bold text-[var(--text-primary)]">
                            <Webhook className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('platform.webhooks.title')}</span>
                        </h1>
                        <p className="mt-1 text-sm text-[var(--text-muted)]">{t('platform.webhooks.subtitle')}</p>
                    </div>
                    <Button type="button" onClick={() => setShowForm((v) => !v)}>
                        <Plus className="mr-1.5 h-4 w-4" />
                        {t('platform.webhooks.create')}
                    </Button>
                </div>

                {showForm && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('platform.webhooks.create')}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={submit} className="space-y-4">
                                <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                                    <div>
                                        <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            {t('platform.webhooks.name')}
                                        </label>
                                        <Input
                                            value={form.data.name}
                                            onChange={(e) => form.setData('name', e.target.value)}
                                            placeholder={t('ui.webhookNameExample')}
                                            required
                                        />
                                    </div>
                                    <div>
                                        <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            {t('platform.webhooks.url')}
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
                                            {t('platform.webhooks.secret')}
                                        </label>
                                        <Input
                                            type="password"
                                            value={form.data.secret}
                                            onChange={(e) => form.setData('secret', e.target.value)}
                                            placeholder="HMAC-SHA256"
                                            required
                                        />
                                    </div>
                                    <div>
                                        <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            {t('ui.webhookScope')}
                                        </label>
                                        <Select
                                            value={form.data.project_id || '__all__'}
                                            onValueChange={(val) => form.setData('project_id', val)}
                                        >
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="__all__">
                                                    {t('search.navigator.allProjects')}
                                                </SelectItem>
                                                {projects.map((p) => (
                                                    <SelectItem key={p.id} value={String(p.id)}>
                                                        {p.key} — {p.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                </div>

                                <div className="space-y-3">
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <div className="text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            {t('platform.webhooks.events')}
                                        </div>
                                        <span className="font-mono text-[11px] text-[var(--text-muted)]">
                                            HMAC-SHA256: X-Compasify-Signature
                                        </span>
                                    </div>
                                    <div className="flex flex-wrap gap-2">
                                        {coreEvents.map((ev) => {
                                            const active = form.data.events.includes(ev);
                                            return (
                                                <button
                                                    key={ev}
                                                    type="button"
                                                    onClick={() => toggleEvent(ev)}
                                                    className={`rounded-md border px-2.5 py-1 font-mono text-xs transition cursor-pointer ${
                                                        active
                                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                            : 'border-[var(--border-default)] text-[var(--text-muted)]'
                                                    }`}
                                                >
                                                    {ev}
                                                </button>
                                            );
                                        })}
                                    </div>
                                    <div className="space-y-1.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3">
                                        <div className="text-xs font-semibold text-[var(--text-primary)]">
                                            {td('docsAutomation.webhookEventsHeading')}
                                        </div>
                                        <div className="flex flex-wrap gap-2">
                                            {docsEvents.map((ev) => {
                                                const active = form.data.events.includes(ev);
                                                return (
                                                    <button
                                                        key={ev}
                                                        type="button"
                                                        onClick={() => toggleEvent(ev)}
                                                        data-testid={`webhook-event-${ev}`}
                                                        className={`rounded-md border px-2.5 py-1 font-mono text-xs transition cursor-pointer ${
                                                            active
                                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                                : 'border-[var(--border-default)] text-[var(--text-muted)]'
                                                        }`}
                                                    >
                                                        {ev}
                                                    </button>
                                                );
                                            })}
                                        </div>
                                    </div>
                                </div>

                                <div className="flex justify-end gap-2">
                                    <Button type="button" variant="ghost" onClick={() => setShowForm(false)}>
                                        {t('common.cancel')}
                                    </Button>
                                    <Button type="submit" disabled={form.processing}>
                                        {t('common.save')}
                                    </Button>
                                </div>
                            </form>
                        </CardContent>
                    </Card>
                )}

                <div className="space-y-3">
                    {webhooks.length === 0 ? (
                        <EmptyState
                            variant="generic"
                            title={t('platform.webhooks.empty')}
                            description={t('platform.webhooks.subtitle')}
                            actionLabel={!showForm ? t('platform.webhooks.create') : undefined}
                            onAction={!showForm ? () => setShowForm(true) : undefined}
                        />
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
                                                        {hook.is_active ? t('common.enabled') : t('common.disabled')}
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
                                                    {t('platform.webhooks.deliveries')} ({hook.deliveries?.length ?? 0})
                                                </Button>
                                                <Switch
                                                    checked={hook.is_active}
                                                    onCheckedChange={() => toggleActive(hook)}
                                                />
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    aria-label={t('common.delete')}
                                                    className="text-[var(--danger-fg)]"
                                                    onClick={() => setDeleteTarget(hook)}
                                                >
                                                    <Trash2 className="h-4 w-4" />
                                                </Button>
                                            </div>
                                        </div>

                                        {isExpanded && (
                                            <div className="border-t border-[var(--border-default)] pt-3 space-y-2">
                                                {(hook.deliveries ?? []).length === 0 ? (
                                                    <p className="text-xs text-[var(--text-muted)]">
                                                        {t('ui.noWebhookDeliveries')}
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
                                                                    #{d.attempt}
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

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('ui.webhookDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('ui.webhookDeleteDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmRemove}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </OrgAdminLayout>
    );
}
