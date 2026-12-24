import { Head, router, useForm } from '@inertiajs/react';
import { ChevronDown, ChevronRight, Plus, Trash2, Webhook } from 'lucide-react';
import { type FormEvent, useId, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import {
    SettingsCard,
    SettingsField,
    SettingsPageHeader,
    SettingsRow,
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
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { type TranslationKey, useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { cn } from '@/lib/utils';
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
    const { t, locale } = useTranslation();
    const id = useId();
    const td = (key: string) => t(key as TranslationKey);
    const docsEvents = docsWebhookEvents?.length ? docsWebhookEvents : DEFAULT_DOCS_EVENTS;
    const coreEvents = (supportedEvents?.length ? supportedEvents : DEFAULT_SUPPORTED_EVENTS).filter(
        (ev) => ev !== '*' && !docsEvents.includes(ev),
    );
    const [showForm, setShowForm] = useState(false);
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
            <div data-testid="admin-webhooks-page">
                <SettingsPageHeader
                    icon={Webhook}
                    title={t('platform.webhooks.title')}
                    subtitle={t('platform.webhooks.subtitle')}
                />

                {webhooks.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('platform.webhooks.empty')}
                        description={t('platform.webhooks.subtitle')}
                        actionLabel={t('platform.webhooks.create')}
                        onAction={() => setShowForm(true)}
                    />
                ) : (
                    <SettingsCard
                        title={t('platform.webhooks.listTitle')}
                        count={webhooks.length}
                        action={
                            <Button type="button" size="sm" onClick={() => setShowForm(true)}>
                                <Plus className="h-4 w-4" />
                                {t('platform.webhooks.create')}
                            </Button>
                        }
                    >
                        <SettingsRows>
                            {webhooks.map((hook) => {
                                const isExpanded = expandedId === hook.id;
                                return (
                                    <SettingsRow
                                        key={hook.id}
                                        data-testid={`webhook-card-${hook.id}`}
                                        icon={Webhook}
                                        inactive={!hook.is_active}
                                        title={hook.name}
                                        description={
                                            <>
                                                <span className="block font-mono break-all">{hook.url}</span>
                                                <span className="mt-1 block font-mono text-[11px]">
                                                    {(hook.events ?? []).join(', ')}
                                                </span>
                                            </>
                                        }
                                        actions={
                                            <>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    aria-expanded={isExpanded}
                                                    onClick={() => setExpandedId(isExpanded ? null : hook.id)}
                                                >
                                                    {isExpanded ? (
                                                        <ChevronDown className="h-4 w-4" />
                                                    ) : (
                                                        <ChevronRight className="h-4 w-4" />
                                                    )}
                                                    {t('platform.webhooks.deliveries')} ({hook.deliveries?.length ?? 0})
                                                </Button>
                                                <Switch
                                                    checked={hook.is_active}
                                                    onCheckedChange={() => toggleActive(hook)}
                                                    aria-label={`${t('common.enabled')}: ${hook.name}`}
                                                />
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    title={t('common.delete')}
                                                    aria-label={`${t('common.delete')}: ${hook.name}`}
                                                    className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                    onClick={() => setDeleteTarget(hook)}
                                                >
                                                    <Trash2 className="h-4 w-4" />
                                                </Button>
                                            </>
                                        }
                                    >
                                        {isExpanded && (
                                            <div className="mt-3 text-xs sm:pl-12">
                                                {(hook.deliveries ?? []).length === 0 ? (
                                                    <p className="text-[var(--text-muted)]">
                                                        {t('ui.noWebhookDeliveries')}
                                                    </p>
                                                ) : (
                                                    <ul className="divide-y divide-[var(--border-subtle)] border-t border-[var(--border-subtle)]">
                                                        {hook.deliveries.map((d) => (
                                                            <li
                                                                key={d.id}
                                                                className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 py-2"
                                                            >
                                                                <div className="flex min-w-0 items-center gap-2">
                                                                    <Badge
                                                                        variant={
                                                                            d.response_status && d.response_status < 300
                                                                                ? 'success'
                                                                                : 'danger'
                                                                        }
                                                                    >
                                                                        {d.response_status ??
                                                                            t('ui.automationRunStatus.failed')}
                                                                    </Badge>
                                                                    <span className="font-mono break-all text-[var(--text-primary)]">
                                                                        {d.event_name}
                                                                    </span>
                                                                    <span className="text-[var(--text-muted)]">
                                                                        #{d.attempt}
                                                                    </span>
                                                                </div>
                                                                <span className="text-[var(--text-muted)] wrap-anywhere">
                                                                    {d.error_message
                                                                        ? d.error_message
                                                                        : new Date(d.delivered_at).toLocaleString(
                                                                              locale,
                                                                          )}
                                                                </span>
                                                            </li>
                                                        ))}
                                                    </ul>
                                                )}
                                            </div>
                                        )}
                                    </SettingsRow>
                                );
                            })}
                        </SettingsRows>
                    </SettingsCard>
                )}
            </div>

            <Dialog open={showForm} onOpenChange={setShowForm}>
                <DialogContent
                    className="max-w-2xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('platform.webhooks.create')}</DialogTitle>
                            <DialogDescription>{t('platform.webhooks.subtitle')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={submit} className="space-y-4">
                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField id={`${id}-name`} label={t('platform.webhooks.name')}>
                                <Input
                                    id={`${id}-name`}
                                    value={form.data.name}
                                    onChange={(e) => form.setData('name', e.target.value)}
                                    placeholder={t('ui.webhookNameExample')}
                                    required
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-scope`} label={t('ui.webhookScope')}>
                                <Select
                                    value={form.data.project_id || '__all__'}
                                    onValueChange={(val) => form.setData('project_id', val)}
                                >
                                    <SelectTrigger id={`${id}-scope`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="__all__">{t('search.navigator.allProjects')}</SelectItem>
                                        {projects.map((p) => (
                                            <SelectItem key={p.id} value={String(p.id)}>
                                                {p.key} — {p.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                        </div>
                        <SettingsField id={`${id}-url`} label={t('platform.webhooks.url')}>
                            <Input
                                id={`${id}-url`}
                                type="url"
                                value={form.data.url}
                                onChange={(e) => form.setData('url', e.target.value)}
                                placeholder="https://hooks.example.com/compasify"
                                className="font-mono"
                                required
                            />
                        </SettingsField>
                        <SettingsField
                            id={`${id}-secret`}
                            label={t('platform.webhooks.secret')}
                            hint={<span className="font-mono">HMAC-SHA256: X-Compasify-Signature</span>}
                        >
                            <Input
                                id={`${id}-secret`}
                                type="password"
                                autoComplete="new-password"
                                value={form.data.secret}
                                onChange={(e) => form.setData('secret', e.target.value)}
                                placeholder="HMAC-SHA256"
                                required
                            />
                        </SettingsField>
                        <EventPicker
                            label={t('platform.webhooks.events')}
                            events={coreEvents}
                            selected={form.data.events}
                            onToggle={toggleEvent}
                        />
                        <EventPicker
                            label={td('docsAutomation.webhookEventsHeading')}
                            events={docsEvents}
                            selected={form.data.events}
                            onToggle={toggleEvent}
                            testIdPrefix="webhook-event-"
                        />
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setShowForm(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={form.processing}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('ui.webhookDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {deleteTarget && (
                                <span className="mb-1 block font-medium wrap-anywhere text-[var(--text-primary)]">
                                    {deleteTarget.name}
                                </span>
                            )}
                            {t('ui.webhookDeleteDesc')}
                        </AlertDialogDescription>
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

function EventPicker({
    label,
    events,
    selected,
    onToggle,
    testIdPrefix,
}: {
    label: string;
    events: string[];
    selected: string[];
    onToggle: (eventName: string) => void;
    testIdPrefix?: string;
}) {
    return (
        <fieldset className="min-w-0">
            <legend className="mb-2 text-xs font-semibold text-[var(--text-secondary)]">{label}</legend>
            <div className="flex flex-wrap gap-2">
                {events.map((ev) => {
                    const active = selected.includes(ev);
                    return (
                        <button
                            key={ev}
                            type="button"
                            aria-pressed={active}
                            onClick={() => onToggle(ev)}
                            data-testid={testIdPrefix ? `${testIdPrefix}${ev}` : undefined}
                            className={cn(
                                'min-h-9 cursor-pointer rounded-md border px-2.5 py-1 font-mono text-xs transition-colors focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none sm:min-h-7',
                                active
                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'border-[var(--border-default)] text-[var(--text-muted)] hover:bg-[var(--bg-hover)]',
                            )}
                        >
                            {ev}
                        </button>
                    );
                })}
            </div>
        </fieldset>
    );
}
