import { Head, router, useForm } from '@inertiajs/react';
import { Bell, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import {
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsPageHeader,
    SettingsTable,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import type {
    GroupDto,
    NotificationSchemeDto,
    NotificationSchemeRuleDto,
    Organization,
    ProjectRole,
} from '@/types/org';

const EVENTS = [
    'issue_created',
    'issue_updated',
    'issue_assigned',
    'issue_commented',
    'user_mentioned',
    'issue_moved',
    'worklog_logged',
] as const;

const RECIPIENTS = [
    'current_assignee',
    'reporter',
    'watchers',
    'project_lead',
    'mentioned',
    'group',
    'project_role',
] as const;

const CHANNELS = ['both', 'in_app', 'email'] as const;

export default function NotificationSchemesPage({
    organization,
    schemes,
    roles,
    groups,
    canAdminister,
}: {
    organization: Organization;
    schemes: NotificationSchemeDto[];
    roles: ProjectRole[];
    groups: GroupDto[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();
    const [creating, setCreating] = useState(false);
    const [ruleScheme, setRuleScheme] = useState<NotificationSchemeDto | null>(null);
    const [deleteTarget, setDeleteTarget] = useState<NotificationSchemeDto | null>(null);

    const removeRule = (schemeId: number, ruleId: number) => {
        router.patch(
            `/organizations/notification-schemes/${schemeId}`,
            { remove_rule_id: ruleId },
            { preserveScroll: true },
        );
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/organizations/notification-schemes/${deleteTarget.id}`);
        setDeleteTarget(null);
    };

    const recipientTarget = (rule: NotificationSchemeRuleDto) => {
        if (rule.recipient_type === 'group') return groups.find((g) => g.id === rule.recipient_id)?.name;
        if (rule.recipient_type === 'project_role') return roles.find((r) => r.id === rule.recipient_id)?.name;
        return undefined;
    };

    return (
        <OrgAdminLayout>
            <Head title={t('notificationSchemes.title')} />
            <SettingsPageHeader
                icon={Bell}
                title={t('notificationSchemes.title')}
                subtitle={`${organization.name} · ${t('notificationSchemes.subtitle')}`}
                actions={
                    canAdminister && (
                        <Button type="button" size="sm" onClick={() => setCreating(true)}>
                            <Plus className="h-4 w-4" />
                            {t('notificationSchemes.createScheme')}
                        </Button>
                    )
                }
            />

            <div className="space-y-6">
                {schemes.map((scheme) => (
                    <SettingsCard
                        key={scheme.id}
                        title={scheme.name}
                        badges={scheme.is_default && <Badge variant="primary">{t('ui.defaultLabel')}</Badge>}
                        description={scheme.description}
                        action={
                            canAdminister && (
                                <>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        aria-label={`${t('notificationSchemes.addRule')}: ${scheme.name}`}
                                        onClick={() => setRuleScheme(scheme)}
                                    >
                                        <Plus className="h-3.5 w-3.5" />
                                        {t('notificationSchemes.addRule')}
                                    </Button>
                                    {!scheme.is_default && (
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            title={t('ui.deleteScheme')}
                                            aria-label={`${t('ui.deleteScheme')}: ${scheme.name}`}
                                            className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                            onClick={() => setDeleteTarget(scheme)}
                                        >
                                            <Trash2 className="h-4 w-4" />
                                        </Button>
                                    )}
                                </>
                            )
                        }
                    >
                        {scheme.rules.length === 0 ? (
                            <SettingsEmpty>{t('notificationSchemes.noRules')}</SettingsEmpty>
                        ) : (
                            <SettingsTable className="[&_td]:py-2">
                                <table>
                                    <thead>
                                        <tr>
                                            <th className="w-1/3">{t('notificationSchemes.eventLabel')}</th>
                                            <th className="w-1/3">{t('notificationSchemes.recipientLabel')}</th>
                                            <th>{t('notificationSchemes.channelLabel')}</th>
                                            {canAdminister && (
                                                <th className="w-12">
                                                    <span className="sr-only">{t('common.actions')}</span>
                                                </th>
                                            )}
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {scheme.rules.map((rule) => {
                                            const event = t(
                                                `notificationSchemes.events.${rule.event_type as (typeof EVENTS)[number]}`,
                                            );
                                            const recipient = t(
                                                `notificationSchemes.recipients.${rule.recipient_type as (typeof RECIPIENTS)[number]}`,
                                            );
                                            const target = recipientTarget(rule);
                                            return (
                                                <tr key={rule.id}>
                                                    <td className="font-medium text-[var(--text-primary)]">{event}</td>
                                                    <td>
                                                        {recipient}
                                                        {target && (
                                                            <span className="block text-xs text-[var(--text-muted)]">
                                                                {target}
                                                            </span>
                                                        )}
                                                    </td>
                                                    <td className="text-[var(--text-secondary)]">
                                                        {t(`notificationSchemes.channels.${rule.channel}`)}
                                                    </td>
                                                    {canAdminister && (
                                                        <td className="text-right">
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                title={t('common.remove')}
                                                                aria-label={`${t('common.remove')}: ${event}, ${recipient}`}
                                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                                onClick={() => removeRule(scheme.id, rule.id)}
                                                            >
                                                                <Trash2 className="h-4 w-4" />
                                                            </Button>
                                                        </td>
                                                    )}
                                                </tr>
                                            );
                                        })}
                                    </tbody>
                                </table>
                            </SettingsTable>
                        )}
                    </SettingsCard>
                ))}
            </div>

            {canAdminister && <CreateSchemeDialog open={creating} onOpenChange={setCreating} />}
            {ruleScheme && (
                <AddRuleDialog scheme={ruleScheme} groups={groups} roles={roles} onClose={() => setRuleScheme(null)} />
            )}

            <ConfirmDialog
                open={deleteTarget !== null}
                onOpenChange={(open) => !open && setDeleteTarget(null)}
                title={deleteTarget ? `${t('ui.deleteScheme')}: ${deleteTarget.name}` : ''}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={confirmDelete}
            />
        </OrgAdminLayout>
    );
}

function CreateSchemeDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
    const { t } = useTranslation();
    const form = useForm({
        name: '',
        description: '',
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/organizations/notification-schemes', {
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
                        <DialogTitle>{t('notificationSchemes.createScheme')}</DialogTitle>
                    </DialogHeader>
                }
            >
                <form onSubmit={submit} className="space-y-4">
                    <SettingsField id="ns-name" label={t('common.name')} error={form.errors.name}>
                        <Input
                            id="ns-name"
                            value={form.data.name}
                            onChange={(e) => form.setData('name', e.target.value)}
                            placeholder={t('notificationSchemes.schemeNamePlaceholder')}
                            required
                        />
                    </SettingsField>
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={form.processing}>
                            {t('common.create')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

function AddRuleDialog({
    scheme,
    groups,
    roles,
    onClose,
}: {
    scheme: NotificationSchemeDto;
    groups: GroupDto[];
    roles: ProjectRole[];
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const [eventType, setEventType] = useState<string>('issue_created');
    const [recipientType, setRecipientType] = useState<string>('watchers');
    const [recipientId, setRecipientId] = useState('');
    const [channel, setChannel] = useState<string>('both');
    const [saving, setSaving] = useState(false);

    const targets = recipientType === 'group' ? groups : recipientType === 'project_role' ? roles : null;

    const changeRecipientType = (value: string) => {
        setRecipientType(value);
        const first = value === 'group' ? groups[0] : value === 'project_role' ? roles[0] : undefined;
        setRecipientId(String(first?.id ?? ''));
    };

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        setSaving(true);
        router.patch(
            `/organizations/notification-schemes/${scheme.id}`,
            {
                add_rule: {
                    event_type: eventType,
                    recipient_type: recipientType,
                    recipient_id: targets && recipientId ? Number(recipientId) : null,
                    channel,
                },
            },
            { preserveScroll: true, onSuccess: onClose, onFinish: () => setSaving(false) },
        );
    };

    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('notificationSchemes.addRule')}</DialogTitle>
                        <DialogDescription>{scheme.name}</DialogDescription>
                    </DialogHeader>
                }
            >
                <form onSubmit={submit} className="space-y-4">
                    <SettingsField id="rule-event" label={t('notificationSchemes.eventLabel')}>
                        <Select value={eventType} onValueChange={setEventType}>
                            <SelectTrigger id="rule-event">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {EVENTS.map((ev) => (
                                    <SelectItem key={ev} value={ev}>
                                        {t(`notificationSchemes.events.${ev}`)}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </SettingsField>
                    <div className="grid gap-4 sm:grid-cols-2">
                        <SettingsField
                            id="rule-recipient"
                            label={t('notificationSchemes.recipientLabel')}
                            className={targets ? undefined : 'sm:col-span-2'}
                        >
                            <Select value={recipientType} onValueChange={changeRecipientType}>
                                <SelectTrigger id="rule-recipient">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {RECIPIENTS.map((rec) => (
                                        <SelectItem key={rec} value={rec}>
                                            {t(`notificationSchemes.recipients.${rec}`)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </SettingsField>
                        {targets && (
                            <SettingsField
                                id="rule-target"
                                label={t(
                                    recipientType === 'group'
                                        ? 'notificationSchemes.recipients.group'
                                        : 'notificationSchemes.recipients.project_role',
                                )}
                            >
                                <Select value={recipientId} onValueChange={setRecipientId}>
                                    <SelectTrigger id="rule-target">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {targets.map((target) => (
                                            <SelectItem key={target.id} value={String(target.id)}>
                                                {target.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                        )}
                    </div>
                    <SettingsField id="rule-channel" label={t('notificationSchemes.channelLabel')}>
                        <Select value={channel} onValueChange={setChannel}>
                            <SelectTrigger id="rule-channel">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {CHANNELS.map((ch) => (
                                    <SelectItem key={ch} value={ch}>
                                        {t(`notificationSchemes.channels.${ch}`)}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </SettingsField>
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={saving}>
                            {t('notificationSchemes.addRule')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
