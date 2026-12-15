import { Head, router, useForm } from '@inertiajs/react';
import { Bell, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import type { GroupDto, NotificationSchemeDto, Organization, ProjectRole } from '@/types/org';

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

    const createForm = useForm({
        name: '',
        description: '',
    });

    const [ruleInputs, setRuleInputs] = useState<
        Record<number, { event_type: string; recipient_type: string; recipient_id: string; channel: string }>
    >({});

    const getRuleDraft = (schemeId: number) =>
        ruleInputs[schemeId] ?? {
            event_type: 'issue_created',
            recipient_type: 'watchers',
            recipient_id: '',
            channel: 'both',
        };

    const setRuleDraft = (
        schemeId: number,
        patch: Partial<{ event_type: string; recipient_type: string; recipient_id: string; channel: string }>,
    ) => {
        setRuleInputs((prev) => ({
            ...prev,
            [schemeId]: { ...getRuleDraft(schemeId), ...patch },
        }));
    };

    const submitCreate = (e: React.FormEvent) => {
        e.preventDefault();
        createForm.post('/organizations/notification-schemes', {
            onSuccess: () => createForm.reset(),
        });
    };

    const addRule = (schemeId: number) => {
        const draft = getRuleDraft(schemeId);
        router.patch(
            `/organizations/notification-schemes/${schemeId}`,
            {
                add_rule: {
                    event_type: draft.event_type,
                    recipient_type: draft.recipient_type,
                    recipient_id:
                        (draft.recipient_type === 'group' || draft.recipient_type === 'project_role') &&
                        draft.recipient_id
                            ? Number(draft.recipient_id)
                            : null,
                    channel: draft.channel,
                },
            },
            { preserveScroll: true },
        );
    };

    const removeRule = (schemeId: number, ruleId: number) => {
        router.patch(
            `/organizations/notification-schemes/${schemeId}`,
            { remove_rule_id: ruleId },
            { preserveScroll: true },
        );
    };

    return (
        <OrgAdminLayout>
            <Head title={t('notificationSchemes.title')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('notificationSchemes.title')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">
                        {organization.name} · {t('notificationSchemes.subtitle')}
                    </p>
                </div>

                {canAdminister && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('notificationSchemes.createScheme')}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={submitCreate} className="flex flex-wrap items-end gap-3">
                                <div className="min-w-[240px] flex-1 space-y-1">
                                    <Label htmlFor="ns-name">{t('common.name')}</Label>
                                    <Input
                                        id="ns-name"
                                        value={createForm.data.name}
                                        onChange={(e) => createForm.setData('name', e.target.value)}
                                        placeholder={t('notificationSchemes.schemeNamePlaceholder')}
                                        required
                                    />
                                </div>
                                <Button type="submit" disabled={createForm.processing}>
                                    <Plus className="h-4 w-4" />
                                    <span>{t('common.create')}</span>
                                </Button>
                            </form>
                        </CardContent>
                    </Card>
                )}

                <div className="space-y-4">
                    {schemes.map((scheme) => {
                        const draft = getRuleDraft(scheme.id);
                        return (
                            <Card key={scheme.id}>
                                <CardHeader className="flex flex-row items-center justify-between">
                                    <div>
                                        <CardTitle className="flex items-center gap-2 text-base">
                                            <Bell className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{scheme.name}</span>
                                            {scheme.is_default && (
                                                <Badge variant="primary">{t('ui.defaultLabel')}</Badge>
                                            )}
                                        </CardTitle>
                                        {scheme.description && <CardDescription>{scheme.description}</CardDescription>}
                                    </div>
                                    {canAdminister && !scheme.is_default && (
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            onClick={() =>
                                                router.delete(`/organizations/notification-schemes/${scheme.id}`)
                                            }
                                        >
                                            <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
                                        </Button>
                                    )}
                                </CardHeader>
                                <CardContent className="space-y-4">
                                    {canAdminister && (
                                        <div className="grid gap-2 sm:grid-cols-4">
                                            <Select
                                                value={draft.event_type}
                                                onValueChange={(v) => setRuleDraft(scheme.id, { event_type: v })}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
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

                                            <Select
                                                value={draft.recipient_type}
                                                onValueChange={(v) =>
                                                    setRuleDraft(scheme.id, {
                                                        recipient_type: v,
                                                        recipient_id:
                                                            v === 'group'
                                                                ? String(groups[0]?.id ?? '')
                                                                : v === 'project_role'
                                                                  ? String(roles[0]?.id ?? '')
                                                                  : '',
                                                    })
                                                }
                                            >
                                                <SelectTrigger className="h-8 text-xs">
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

                                            {draft.recipient_type === 'group' ||
                                            draft.recipient_type === 'project_role' ? (
                                                <Select
                                                    value={draft.recipient_id}
                                                    onValueChange={(v) => setRuleDraft(scheme.id, { recipient_id: v })}
                                                >
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {draft.recipient_type === 'group'
                                                            ? groups.map((g) => (
                                                                  <SelectItem key={g.id} value={String(g.id)}>
                                                                      {g.name}
                                                                  </SelectItem>
                                                              ))
                                                            : roles.map((r) => (
                                                                  <SelectItem key={r.id} value={String(r.id)}>
                                                                      {r.name}
                                                                  </SelectItem>
                                                              ))}
                                                    </SelectContent>
                                                </Select>
                                            ) : (
                                                <Select
                                                    value={draft.channel}
                                                    onValueChange={(v) => setRuleDraft(scheme.id, { channel: v })}
                                                >
                                                    <SelectTrigger className="h-8 text-xs">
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
                                            )}

                                            <Button
                                                type="button"
                                                size="sm"
                                                onClick={() => addRule(scheme.id)}
                                                className="h-8 text-xs"
                                            >
                                                {t('notificationSchemes.addRule')}
                                            </Button>
                                        </div>
                                    )}

                                    {scheme.rules.length === 0 ? (
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('notificationSchemes.noRules')}
                                        </p>
                                    ) : (
                                        <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)]">
                                            {scheme.rules.map((rule) => (
                                                <div
                                                    key={rule.id}
                                                    className="flex items-center justify-between px-3 py-2 text-xs"
                                                >
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <Badge variant="outline">
                                                            {t(
                                                                `notificationSchemes.events.${rule.event_type as (typeof EVENTS)[number]}`,
                                                            )}
                                                        </Badge>
                                                        <span className="font-medium">
                                                            {t(
                                                                `notificationSchemes.recipients.${rule.recipient_type as (typeof RECIPIENTS)[number]}`,
                                                            )}
                                                        </span>
                                                        <Badge variant="primary" className="text-[10px]">
                                                            {t(`notificationSchemes.channels.${rule.channel}`)}
                                                        </Badge>
                                                    </div>
                                                    {canAdminister && (
                                                        <button
                                                            type="button"
                                                            onClick={() => removeRule(scheme.id, rule.id)}
                                                            className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                                        >
                                                            <Trash2 className="h-3.5 w-3.5" />
                                                        </button>
                                                    )}
                                                </div>
                                            ))}
                                        </div>
                                    )}
                                </CardContent>
                            </Card>
                        );
                    })}
                </div>
            </div>
        </OrgAdminLayout>
    );
}
