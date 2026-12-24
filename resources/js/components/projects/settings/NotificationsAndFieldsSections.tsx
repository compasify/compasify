import { Link, router } from '@inertiajs/react';
import { ExternalLink, ListChecks, Lock, Mail, MessageSquare, Plus, Search, X } from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import {
    SettingsBody,
    SettingsCard,
    SettingsColumns,
    SettingsEmpty,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
    SettingsTable,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { type TranslationKey, useTranslation } from '@/i18n';
import type {
    GroupDto,
    NotificationSchemeDto,
    Project,
    ProjectCustomFieldDto,
    ProjectEmailAuditLogDto,
    ProjectRole,
} from '@/types/org';

const NOTIFICATION_EVENTS: { value: string; labelKey: TranslationKey }[] = [
    { value: 'issue_created', labelKey: 'projects.notifications.events.issue_created' },
    { value: 'issue_updated', labelKey: 'projects.notifications.events.issue_updated' },
    { value: 'issue_assigned', labelKey: 'projects.notifications.events.issue_assigned' },
    { value: 'issue_transitioned', labelKey: 'projects.notifications.events.issue_transitioned' },
    { value: 'issue_commented', labelKey: 'projects.notifications.events.issue_commented' },
    { value: 'issue_deleted', labelKey: 'projects.notifications.events.issue_deleted' },
    { value: 'worklog_logged', labelKey: 'projects.notifications.events.worklog_logged' },
    { value: 'issue_mentioned', labelKey: 'projects.notifications.events.issue_mentioned' },
];

const RECIPIENT_TYPES: { value: string; labelKey: TranslationKey }[] = [
    { value: 'watchers', labelKey: 'projects.notifications.recipients.watchers' },
    { value: 'assignee', labelKey: 'projects.notifications.recipients.assignee' },
    { value: 'reporter', labelKey: 'projects.notifications.recipients.reporter' },
    { value: 'project_lead', labelKey: 'projects.notifications.recipients.project_lead' },
    { value: 'project_role', labelKey: 'projects.notifications.recipients.project_role' },
    { value: 'group', labelKey: 'projects.notifications.recipients.group' },
    { value: 'mentioned', labelKey: 'projects.notifications.recipients.mentioned' },
];

const CHANNEL_KEYS: Record<string, TranslationKey> = {
    both: 'projects.notifications.channelBoth',
    email: 'projects.notifications.channelEmail',
    in_app: 'projects.notifications.channelInApp',
};

const EVENT_COLUMNS = 'lg:grid lg:grid-cols-[minmax(14rem,1fr)_minmax(0,2fr)] lg:gap-4';

export function NotificationsSettingsSection({
    project,
    notificationSchemes,
    roles,
    groups,
    projectInboundEmail,
    canManageSchemes,
    onGoToApps,
}: {
    project: Project;
    notificationSchemes: NotificationSchemeDto[];
    roles: ProjectRole[];
    groups: GroupDto[];
    projectInboundEmail?: string | null;
    canManageSchemes: boolean;
    onGoToApps: () => void;
}) {
    const { t } = useTranslation();
    const [addOpen, setAddOpen] = useState(false);
    const [eventType, setEventType] = useState('issue_created');
    const [recipientType, setRecipientType] = useState('watchers');
    const [recipientId, setRecipientId] = useState('');
    const [channel, setChannel] = useState<'both' | 'email' | 'in_app'>('both');
    const [ruleToRemove, setRuleToRemove] = useState<{ id: number; name: string } | null>(null);

    const activeScheme = useMemo(
        () =>
            notificationSchemes.find((s) => s.id === project.notification_scheme_id) ??
            notificationSchemes.find((s) => s.is_default) ??
            notificationSchemes[0] ??
            null,
        [notificationSchemes, project.notification_scheme_id],
    );

    const changeScheme = (schemeId: string) => {
        router.patch(
            `/projects/${project.id}/settings`,
            { notification_scheme_id: schemeId === 'none' ? null : Number(schemeId) },
            { preserveScroll: true },
        );
    };

    const submitAddRule = (e: React.FormEvent) => {
        e.preventDefault();
        if (!activeScheme) return;
        router.patch(
            `/organizations/notification-schemes/${activeScheme.id}`,
            {
                add_rule: {
                    event_type: eventType,
                    recipient_type: recipientType,
                    recipient_id:
                        (recipientType === 'project_role' || recipientType === 'group') && recipientId
                            ? Number(recipientId)
                            : null,
                    channel,
                },
            },
            {
                preserveScroll: true,
                onSuccess: () => setAddOpen(false),
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
            },
        );
    };

    const removeRule = (ruleId: number) => {
        if (!activeScheme) return;
        router.patch(
            `/organizations/notification-schemes/${activeScheme.id}`,
            { remove_rule_id: ruleId },
            { preserveScroll: true },
        );
    };

    const formatRecipient = (type: string, id: number | null) => {
        if (type === 'project_role' && id) {
            const role = roles.find((r) => r.id === id);
            return role
                ? `${t('projects.notifications.recipients.project_role')}: ${role.name}`
                : `${t('projects.notifications.recipients.project_role')} #${id}`;
        }
        if (type === 'group' && id) {
            const grp = groups.find((g) => g.id === id);
            return grp
                ? `${t('projects.notifications.recipients.group')}: ${grp.name}`
                : `${t('projects.notifications.recipients.group')} #${id}`;
        }
        if (type === 'current_assignee') return t('notificationSchemes.recipients.current_assignee');
        const known = RECIPIENT_TYPES.find((r) => r.value === type);
        return known ? t(known.labelKey) : type;
    };

    return (
        <div className="space-y-6" data-testid="project-notifications-section">
            <SettingsCard
                title={t('projects.notifications.eventsTitle')}
                description={t('projects.notifications.eventsSubtitle')}
                action={
                    <>
                        <Select
                            disabled={!canManageSchemes}
                            value={project.notification_scheme_id ? String(project.notification_scheme_id) : 'none'}
                            onValueChange={changeScheme}
                        >
                            <SelectTrigger className="w-52" aria-label={t('projects.notificationSchemeLabel')}>
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="none">{t('common.none')}</SelectItem>
                                {notificationSchemes.map((ns) => (
                                    <SelectItem key={ns.id} value={String(ns.id)}>
                                        {ns.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                        {canManageSchemes && activeScheme && (
                            <Button
                                type="button"
                                size="sm"
                                onClick={() => setAddOpen(true)}
                                data-testid="add-notification-rule-btn"
                            >
                                <Plus className="size-3.5" />
                                {t('projects.notifications.addNotification')}
                            </Button>
                        )}
                    </>
                }
            >
                {!canManageSchemes && (
                    <SettingsBody>
                        <SettingsNote icon={Lock}>{t('projects.notifications.orgSchemeReadonlyHint')}</SettingsNote>
                    </SettingsBody>
                )}
                {!activeScheme ? (
                    <SettingsEmpty>{t('projects.notifications.noSchemeAssigned')}</SettingsEmpty>
                ) : (
                    <>
                        <SettingsColumns className={EVENT_COLUMNS}>
                            <span>{t('projects.notifications.eventCol')}</span>
                            <span>{t('projects.notifications.recipientsCol')}</span>
                        </SettingsColumns>
                        <SettingsRows>
                            {NOTIFICATION_EVENTS.map((ev) => {
                                const rules = (activeScheme.rules ?? []).filter((r) => r.event_type === ev.value);
                                return (
                                    <li key={ev.value} className={`space-y-2 px-5 py-3 lg:space-y-0 ${EVENT_COLUMNS}`}>
                                        <span className="block text-sm font-medium text-[var(--text-primary)]">
                                            {t(ev.labelKey)}
                                        </span>
                                        {rules.length === 0 ? (
                                            <span className="block text-xs text-[var(--text-muted)]">
                                                {t('projects.notifications.noRecipients')}
                                            </span>
                                        ) : (
                                            <ul className="flex min-w-0 flex-wrap gap-1.5">
                                                {rules.map((rule) => {
                                                    const name = formatRecipient(
                                                        rule.recipient_type,
                                                        rule.recipient_id,
                                                    );
                                                    return (
                                                        <li
                                                            key={rule.id}
                                                            className="inline-flex max-w-full items-center gap-1.5 rounded-md bg-[var(--bg-subtle)] px-2 py-1 text-xs"
                                                        >
                                                            <span className="min-w-0 font-medium text-[var(--text-primary)] wrap-anywhere">
                                                                {name}
                                                            </span>
                                                            <span className="text-[var(--text-muted)]">
                                                                {CHANNEL_KEYS[rule.channel]
                                                                    ? t(CHANNEL_KEYS[rule.channel])
                                                                    : rule.channel}
                                                            </span>
                                                            {canManageSchemes && (
                                                                <button
                                                                    type="button"
                                                                    aria-label={`${t('common.delete')}: ${name}`}
                                                                    onClick={() =>
                                                                        setRuleToRemove({
                                                                            id: rule.id,
                                                                            name: `${t(ev.labelKey)} — ${name}`,
                                                                        })
                                                                    }
                                                                    className="-my-1 -mr-1 flex size-6 shrink-0 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:text-[var(--danger-fg)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none max-sm:size-9"
                                                                >
                                                                    <X className="size-3.5" />
                                                                </button>
                                                            )}
                                                        </li>
                                                    );
                                                })}
                                            </ul>
                                        )}
                                    </li>
                                );
                            })}
                        </SettingsRows>
                    </>
                )}
            </SettingsCard>

            <SettingsCard>
                <SettingsRows className="border-t-0">
                    <SettingsRow
                        icon={Mail}
                        title={t('projects.notifications.emailCardTitle')}
                        description={
                            projectInboundEmail
                                ? t('projects.notifications.emailAddressActive', { email: projectInboundEmail })
                                : t('projects.notifications.emailAddressDefault')
                        }
                        actions={
                            <Button variant="outline" size="sm" asChild>
                                <Link href="/notifications/preferences">
                                    {t('projects.notifications.personalPrefsLink')}
                                    <ExternalLink className="size-3.5" />
                                </Link>
                            </Button>
                        }
                    />
                    <SettingsRow
                        icon={MessageSquare}
                        title={t('projects.notifications.chatCardTitle')}
                        description={t('projects.notifications.chatCardDesc')}
                        actions={
                            <Button type="button" variant="outline" size="sm" onClick={onGoToApps}>
                                {t('projects.notifications.chatCardAction')}
                            </Button>
                        }
                    />
                </SettingsRows>
            </SettingsCard>

            <Dialog open={addOpen} onOpenChange={setAddOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('projects.notifications.addNotification')}</DialogTitle>
                            <DialogDescription>{t('projects.notifications.addModalDesc')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={submitAddRule} className="space-y-4">
                        <SettingsField id="nr-event" label={t('projects.notifications.eventCol')}>
                            <Select value={eventType} onValueChange={setEventType}>
                                <SelectTrigger id="nr-event">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {NOTIFICATION_EVENTS.map((ev) => (
                                        <SelectItem key={ev.value} value={ev.value}>
                                            {t(ev.labelKey)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </SettingsField>

                        <SettingsField id="nr-recipient" label={t('projects.notifications.recipientsCol')}>
                            <Select
                                value={recipientType}
                                onValueChange={(val) => {
                                    setRecipientType(val);
                                    if (val === 'project_role') setRecipientId(roles[0] ? String(roles[0].id) : '');
                                    else if (val === 'group') setRecipientId(groups[0] ? String(groups[0].id) : '');
                                    else setRecipientId('');
                                }}
                            >
                                <SelectTrigger id="nr-recipient">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {RECIPIENT_TYPES.map((rt) => (
                                        <SelectItem key={rt.value} value={rt.value}>
                                            {t(rt.labelKey)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </SettingsField>

                        {recipientType === 'project_role' && (
                            <SettingsField id="nr-role" label={t('projects.notifications.recipients.project_role')}>
                                <Select value={recipientId} onValueChange={setRecipientId}>
                                    <SelectTrigger id="nr-role">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {roles.map((r) => (
                                            <SelectItem key={r.id} value={String(r.id)}>
                                                {r.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                        )}

                        {recipientType === 'group' && (
                            <SettingsField id="nr-group" label={t('projects.notifications.recipients.group')}>
                                <Select value={recipientId} onValueChange={setRecipientId}>
                                    <SelectTrigger id="nr-group">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {groups.map((g) => (
                                            <SelectItem key={g.id} value={String(g.id)}>
                                                {g.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                        )}

                        <SettingsField id="nr-channel" label={t('projects.notifications.channelLabel')}>
                            <Select value={channel} onValueChange={(v: 'both' | 'email' | 'in_app') => setChannel(v)}>
                                <SelectTrigger id="nr-channel">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="both">{t('projects.notifications.channelBoth')}</SelectItem>
                                    <SelectItem value="email">{t('projects.notifications.channelEmail')}</SelectItem>
                                    <SelectItem value="in_app">{t('projects.notifications.channelInApp')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </SettingsField>

                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setAddOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('common.add')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <ConfirmDialog
                open={ruleToRemove !== null}
                onOpenChange={(open) => !open && setRuleToRemove(null)}
                title={`${t('common.delete')}: ${ruleToRemove?.name ?? ''}`}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => {
                    if (ruleToRemove) removeRule(ruleToRemove.id);
                    setRuleToRemove(null);
                }}
            />
        </div>
    );
}

const EMAIL_STATUS_KEYS: Record<ProjectEmailAuditLogDto['status'], TranslationKey> = {
    sent: 'projects.emailAudit.statusSent',
    actionable: 'projects.emailAudit.statusActionable',
    blocked: 'projects.emailAudit.statusBlocked',
    bounced: 'projects.emailAudit.statusBounced',
    deferred: 'projects.emailAudit.statusDeferred',
    non_actionable: 'projects.emailAudit.statusNonActionable',
};

export function EmailAuditSection({ logs }: { logs: ProjectEmailAuditLogDto[] }) {
    const { t } = useTranslation();
    const [search, setSearch] = useState('');
    const [statusFilter, setStatusFilter] = useState('all');

    const filtered = useMemo(() => {
        const q = search.trim().toLowerCase();
        return logs.filter((log) => {
            if (statusFilter !== 'all' && log.status !== statusFilter) return false;
            if (!q) return true;
            return (
                log.recipient_name.toLowerCase().includes(q) ||
                log.recipient_email.toLowerCase().includes(q) ||
                (log.issue_key?.toLowerCase().includes(q) ?? false) ||
                log.details.toLowerCase().includes(q)
            );
        });
    }, [logs, search, statusFilter]);

    const statusBadgeVariant = (status: ProjectEmailAuditLogDto['status']) => {
        switch (status) {
            case 'sent':
                return 'success' as const;
            case 'actionable':
            case 'bounced':
                return 'danger' as const;
            case 'blocked':
            case 'deferred':
                return 'warning' as const;
            default:
                return 'outline' as const;
        }
    };

    return (
        <SettingsCard
            data-testid="project-email-audit-section"
            title={t('projects.emailAudit.listTitle')}
            count={filtered.length || undefined}
        >
            <SettingsBody className="flex flex-wrap items-center gap-2.5 space-y-0">
                <div className="relative min-w-0 flex-1 basis-56">
                    <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                    <Input
                        value={search}
                        onChange={(e) => setSearch(e.target.value)}
                        placeholder={t('projects.emailAudit.searchPlaceholder')}
                        aria-label={t('projects.emailAudit.searchPlaceholder')}
                        className="pl-9"
                    />
                </div>
                <Select value={statusFilter} onValueChange={setStatusFilter}>
                    <SelectTrigger className="w-full sm:w-52" aria-label={t('projects.emailAudit.statusCol')}>
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="all">{t('projects.emailAudit.allStatuses')}</SelectItem>
                        {Object.entries(EMAIL_STATUS_KEYS).map(([status, key]) => (
                            <SelectItem key={status} value={status}>
                                {t(key)}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
            </SettingsBody>

            {filtered.length === 0 ? (
                <SettingsEmpty>{t('projects.emailAudit.empty')}</SettingsEmpty>
            ) : (
                <SettingsTable>
                    <table>
                        <thead>
                            <tr>
                                <th>{t('projects.emailAudit.recipientCol')}</th>
                                <th>{t('projects.emailAudit.statusCol')}</th>
                                <th>{t('projects.emailAudit.detailsCol')}</th>
                                <th>{t('projects.emailAudit.issueCol')}</th>
                                <th>{t('projects.emailAudit.dateCol')}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {filtered.map((log) => (
                                <tr key={log.id}>
                                    <td className="whitespace-nowrap">
                                        <div className="font-medium text-[var(--text-primary)]">
                                            {log.recipient_name}
                                        </div>
                                        <div className="text-xs text-[var(--text-muted)]">{log.recipient_email}</div>
                                    </td>
                                    <td className="whitespace-nowrap">
                                        <Badge variant={statusBadgeVariant(log.status)}>
                                            {EMAIL_STATUS_KEYS[log.status]
                                                ? t(EMAIL_STATUS_KEYS[log.status])
                                                : log.status}
                                        </Badge>
                                    </td>
                                    <td className="max-w-xs truncate text-[var(--text-secondary)]" title={log.details}>
                                        {log.details}
                                    </td>
                                    <td className="whitespace-nowrap">
                                        {log.issue_key ? (
                                            <Link
                                                href={`/browse/${log.issue_key}`}
                                                className="font-mono text-[var(--accent-fg)] hover:underline"
                                            >
                                                {log.issue_key}
                                            </Link>
                                        ) : (
                                            '—'
                                        )}
                                    </td>
                                    <td className="whitespace-nowrap text-[var(--text-muted)]">
                                        {new Date(log.created_at).toLocaleString()}
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </SettingsTable>
            )}
        </SettingsCard>
    );
}

type FieldCategory = 'text' | 'lists' | 'number' | 'date' | 'people' | 'sorting' | 'other';

interface SystemFieldDef {
    key: string;
    nameKey: TranslationKey;
    typeKey: TranslationKey;
    category: FieldCategory;
}

const SYSTEM_FIELDS: SystemFieldDef[] = [
    {
        key: 'summary',
        nameKey: 'search.admin.fieldSummary',
        typeKey: 'search.admin.fieldTypes.short_text',
        category: 'text',
    },
    {
        key: 'description',
        nameKey: 'issues.description',
        typeKey: 'projects.fields.systemTypes.rich_text',
        category: 'text',
    },
    { key: 'assignee', nameKey: 'issues.assignee', typeKey: 'search.admin.fieldTypes.user_picker', category: 'people' },
    { key: 'reporter', nameKey: 'issues.reporter', typeKey: 'search.admin.fieldTypes.user_picker', category: 'people' },
    {
        key: 'priority',
        nameKey: 'issues.priority',
        typeKey: 'projects.fields.systemTypes.priority',
        category: 'sorting',
    },
    { key: 'labels', nameKey: 'issues.labels', typeKey: 'search.admin.fieldTypes.labels', category: 'lists' },
    {
        key: 'parent',
        nameKey: 'projectUi.parent',
        typeKey: 'projects.fields.systemTypes.hierarchy',
        category: 'sorting',
    },
    { key: 'due_date', nameKey: 'issues.dueDate', typeKey: 'search.admin.fieldTypes.date', category: 'date' },
    { key: 'start_date', nameKey: 'issues.startDate', typeKey: 'search.admin.fieldTypes.date', category: 'date' },
    {
        key: 'story_points',
        nameKey: 'issues.storyPoints',
        typeKey: 'search.admin.fieldTypes.number',
        category: 'number',
    },
    {
        key: 'original_estimate',
        nameKey: 'issues.originalEstimate',
        typeKey: 'projects.fields.systemTypes.duration',
        category: 'number',
    },
    {
        key: 'time_tracking',
        nameKey: 'issues.timeTracking',
        typeKey: 'projects.fields.systemTypes.time_tracking',
        category: 'other',
    },
    {
        key: 'components',
        nameKey: 'issues.components',
        typeKey: 'projects.fields.systemTypes.components',
        category: 'lists',
    },
    {
        key: 'fix_versions',
        nameKey: 'issues.fixVersions',
        typeKey: 'projects.fields.systemTypes.versions',
        category: 'lists',
    },
];

function mapCustomFieldCategory(fieldType: string): FieldCategory {
    const t = fieldType.toLowerCase();
    if (t.includes('date')) return 'date';
    if (t.includes('user') || t.includes('people')) return 'people';
    if (t.includes('number') || t.includes('formula') || t.includes('rollup')) return 'number';
    if (t.includes('select') || t.includes('checkbox') || t.includes('radio') || t.includes('label')) return 'lists';
    if (t.includes('text') || t.includes('url')) return 'text';
    return 'other';
}

export function FieldsSettingsSection({
    project,
    customFields,
    canAdminister,
    canManageSchemes,
    onConfigureLayouts,
}: {
    project: Project;
    customFields: ProjectCustomFieldDto[];
    canAdminister: boolean;
    canManageSchemes: boolean;
    onConfigureLayouts?: () => void;
}) {
    const { t } = useTranslation();
    const [search, setSearch] = useState('');
    const [category, setCategory] = useState<'all' | FieldCategory>('all');
    const [togglingId, setTogglingId] = useState<number | null>(null);

    const toggleCustomField = (cf: ProjectCustomFieldDto, enabled: boolean) => {
        if (!canAdminister || togglingId === cf.id) return;
        setTogglingId(cf.id);
        router.patch(
            `/projects/${project.id}/fields/${cf.id}`,
            { enabled },
            {
                preserveScroll: true,
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
                onFinish: () => setTogglingId(null),
            },
        );
    };

    const q = search.trim().toLowerCase();

    const systemDescription = (key: string) => t(`projects.fields.systemDescriptions.${key}` as TranslationKey);

    const customTypeLabel = (type: string) => {
        const key = `search.admin.fieldTypes.${type}`;
        const label = t(key as TranslationKey);
        return label === key ? type.replace(/_/g, ' ') : label;
    };

    const visibleSystemFields = SYSTEM_FIELDS.filter((f) => {
        if (category !== 'all' && f.category !== category) return false;
        if (!q) return true;
        return t(f.nameKey).toLowerCase().includes(q) || systemDescription(f.key).toLowerCase().includes(q);
    });

    const visibleCustomFields = customFields.filter((cf) => {
        if (category !== 'all' && mapCustomFieldCategory(cf.field_type) !== category) return false;
        if (!q) return true;
        return (
            cf.name.toLowerCase().includes(q) ||
            cf.field_key.toLowerCase().includes(q) ||
            (cf.description?.toLowerCase().includes(q) ?? false)
        );
    });

    const visibleCount = visibleCustomFields.length + visibleSystemFields.length;

    return (
        <SettingsCard
            data-testid="project-fields-section"
            title={t('search.admin.allCustomFields')}
            count={visibleCount}
            action={
                <>
                    {canAdminister && onConfigureLayouts && (
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={onConfigureLayouts}
                            data-testid="fields-configure-layouts-btn"
                        >
                            <ListChecks className="size-3.5" />
                            {t('projects.fields.configureWorkTypeLayouts')}
                        </Button>
                    )}
                    {canManageSchemes && (
                        <Button variant="outline" size="sm" asChild>
                            <Link href="/admin/custom-fields">
                                {t('projects.fields.manageGlobalLink')}
                                <ExternalLink className="size-3.5" />
                            </Link>
                        </Button>
                    )}
                </>
            }
        >
            <SettingsBody className="flex flex-wrap items-center gap-2.5 space-y-0">
                <div className="relative min-w-0 flex-1 basis-56">
                    <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                    <Input
                        value={search}
                        onChange={(e) => setSearch(e.target.value)}
                        placeholder={t('projects.fields.searchPlaceholder')}
                        aria-label={t('projects.fields.searchPlaceholder')}
                        className="pl-9"
                    />
                </div>
                <Select value={category} onValueChange={(v) => setCategory(v as 'all' | FieldCategory)}>
                    <SelectTrigger className="w-full sm:w-44" aria-label={t('projects.fields.typeCol')}>
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="all">{t('projects.fields.catAll')}</SelectItem>
                        <SelectItem value="text">{t('projects.fields.catText')}</SelectItem>
                        <SelectItem value="lists">{t('projects.fields.catLists')}</SelectItem>
                        <SelectItem value="number">{t('projects.fields.catNumber')}</SelectItem>
                        <SelectItem value="date">{t('projects.fields.catDate')}</SelectItem>
                        <SelectItem value="people">{t('projects.fields.catPeople')}</SelectItem>
                        <SelectItem value="sorting">{t('projects.fields.catSorting')}</SelectItem>
                        <SelectItem value="other">{t('projects.fields.catOther')}</SelectItem>
                    </SelectContent>
                </Select>
            </SettingsBody>

            {visibleCount === 0 ? (
                <SettingsEmpty>{t('common.noResults')}</SettingsEmpty>
            ) : (
                <SettingsTable>
                    <table>
                        <thead>
                            <tr>
                                <th>{t('projects.fields.nameCol')}</th>
                                <th>{t('projects.fields.typeCol')}</th>
                                <th>{t('projects.fields.scopeCol')}</th>
                                <th className="text-right">{t('projects.fields.activeCol')}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {visibleCustomFields.map((cf) => (
                                <tr key={`cf-${cf.id}`} data-testid={`project-custom-field-row-${cf.id}`}>
                                    <td className="w-full min-w-56">
                                        <div className="flex flex-wrap items-baseline gap-x-2">
                                            <span className="font-medium text-[var(--text-primary)]">{cf.name}</span>
                                            <span className="font-mono text-xs text-[var(--text-muted)]">
                                                {cf.field_key}
                                            </span>
                                        </div>
                                        {cf.description && (
                                            <p className="mt-0.5 text-xs text-[var(--text-muted)]">{cf.description}</p>
                                        )}
                                    </td>
                                    <td className="whitespace-nowrap text-[var(--text-secondary)]">
                                        {customTypeLabel(cf.field_type)}
                                    </td>
                                    <td className="whitespace-nowrap text-[var(--text-secondary)]">
                                        {cf.is_global
                                            ? t('projects.fields.scopeAllSpaces')
                                            : t('projects.fields.scopeProject')}
                                    </td>
                                    <td className="text-right">
                                        <Switch
                                            checked={cf.enabled_in_project}
                                            disabled={!canAdminister || togglingId === cf.id}
                                            onCheckedChange={(val) => toggleCustomField(cf, val)}
                                            data-testid={`project-field-toggle-${cf.id}`}
                                            aria-label={cf.name}
                                            className="align-middle disabled:pointer-events-none disabled:opacity-50"
                                        />
                                    </td>
                                </tr>
                            ))}

                            {visibleSystemFields.map((sf) => (
                                <tr key={`sys-${sf.key}`}>
                                    <td className="w-full min-w-56">
                                        <div className="flex flex-wrap items-center gap-2 font-medium text-[var(--text-primary)]">
                                            {t(sf.nameKey)}
                                            <Badge>{t('projects.fields.systemBadge')}</Badge>
                                        </div>
                                        <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                                            {systemDescription(sf.key)}
                                        </p>
                                    </td>
                                    <td className="whitespace-nowrap text-[var(--text-secondary)]">{t(sf.typeKey)}</td>
                                    <td className="whitespace-nowrap text-[var(--text-secondary)]">
                                        {t('projects.fields.scopeAllSpaces')}
                                    </td>
                                    <td title={t('projects.fields.alwaysOn')}>
                                        <Lock
                                            aria-label={t('projects.fields.alwaysOn')}
                                            className="mr-2.5 ml-auto size-3.5 text-[var(--text-muted)]"
                                        />
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </SettingsTable>
            )}
        </SettingsCard>
    );
}
