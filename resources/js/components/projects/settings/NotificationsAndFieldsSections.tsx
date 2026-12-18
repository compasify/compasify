import { Link, router } from '@inertiajs/react';
import {
    Bell,
    ExternalLink,
    ListChecks,
    Lock,
    Mail,
    MailWarning,
    MessageSquare,
    Plus,
    Search,
    Trash2,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import type {
    GroupDto,
    NotificationSchemeDto,
    Project,
    ProjectCustomFieldDto,
    ProjectEmailAuditLogDto,
    ProjectRole,
} from '@/types/org';

const NOTIFICATION_EVENTS = [
    { value: 'issue_created', labelKey: 'projects.notifications.events.issue_created' },
    { value: 'issue_updated', labelKey: 'projects.notifications.events.issue_updated' },
    { value: 'issue_assigned', labelKey: 'projects.notifications.events.issue_assigned' },
    { value: 'issue_transitioned', labelKey: 'projects.notifications.events.issue_transitioned' },
    { value: 'issue_commented', labelKey: 'projects.notifications.events.issue_commented' },
    { value: 'issue_deleted', labelKey: 'projects.notifications.events.issue_deleted' },
    { value: 'worklog_logged', labelKey: 'projects.notifications.events.worklog_logged' },
    { value: 'issue_mentioned', labelKey: 'projects.notifications.events.issue_mentioned' },
];

const RECIPIENT_TYPES = [
    { value: 'watchers', labelKey: 'projects.notifications.recipients.watchers' },
    { value: 'assignee', labelKey: 'projects.notifications.recipients.assignee' },
    { value: 'reporter', labelKey: 'projects.notifications.recipients.reporter' },
    { value: 'project_lead', labelKey: 'projects.notifications.recipients.project_lead' },
    { value: 'project_role', labelKey: 'projects.notifications.recipients.project_role' },
    { value: 'group', labelKey: 'projects.notifications.recipients.group' },
    { value: 'mentioned', labelKey: 'projects.notifications.recipients.mentioned' },
];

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
            return role ? `${t('projects.notifications.recipients.project_role')}: ${role.name}` : `Role #${id}`;
        }
        if (type === 'group' && id) {
            const grp = groups.find((g) => g.id === id);
            return grp ? `${t('projects.notifications.recipients.group')}: ${grp.name}` : `Group #${id}`;
        }
        const known = RECIPIENT_TYPES.find((r) => r.value === type);
        return known ? t(known.labelKey as never) : type;
    };

    return (
        <div className="space-y-6" data-testid="project-notifications-section">
            {/* Email & Personal Preferences Banner */}
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
                    <div className="space-y-1">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Mail className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.notifications.emailCardTitle')}</span>
                        </CardTitle>
                        <CardDescription>
                            {projectInboundEmail
                                ? t('projects.notifications.emailAddressActive', { email: projectInboundEmail })
                                : t('projects.notifications.emailAddressDefault')}
                        </CardDescription>
                    </div>
                    <Button variant="outline" size="sm" asChild>
                        <Link href="/notifications/preferences" className="gap-1.5">
                            <span>{t('projects.notifications.personalPrefsLink')}</span>
                            <ExternalLink className="size-3.5" />
                        </Link>
                    </Button>
                </CardHeader>
            </Card>

            {/* Active Notification Scheme & Rules Table */}
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-start justify-between gap-4">
                    <div className="space-y-1">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Bell className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.notifications.eventsTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('projects.notifications.eventsSubtitle')}</CardDescription>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        <Select
                            disabled={!canManageSchemes}
                            value={project.notification_scheme_id ? String(project.notification_scheme_id) : 'none'}
                            onValueChange={changeScheme}
                        >
                            <SelectTrigger className="h-8 w-52 text-xs">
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
                                className="h-8 gap-1.5 text-xs"
                                onClick={() => setAddOpen(true)}
                                data-testid="add-notification-rule-btn"
                            >
                                <Plus className="size-3.5" />
                                <span>{t('projects.notifications.addNotification')}</span>
                            </Button>
                        )}
                    </div>
                </CardHeader>
                <CardContent className="space-y-4">
                    {!canManageSchemes && (
                        <div className="flex items-start gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-xs text-[var(--text-secondary)]">
                            <Lock className="mt-0.5 size-3.5 shrink-0 text-[var(--text-muted)]" />
                            <span>{t('projects.notifications.orgSchemeReadonlyHint')}</span>
                        </div>
                    )}

                    {!activeScheme ? (
                        <p className="rounded-lg border border-dashed border-[var(--border-default)] py-8 text-center text-sm text-[var(--text-muted)]">
                            {t('projects.notifications.noSchemeAssigned')}
                        </p>
                    ) : (
                        <div className="overflow-x-auto rounded-lg border border-[var(--border-subtle)]">
                            <table className="w-full text-left text-xs">
                                <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('projects.notifications.eventCol')}</th>
                                        <th className="px-4 py-2.5">{t('projects.notifications.recipientsCol')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {NOTIFICATION_EVENTS.map((ev) => {
                                        const rules = (activeScheme.rules ?? []).filter(
                                            (r) => r.event_type === ev.value,
                                        );
                                        return (
                                            <tr key={ev.value} className="hover:bg-[var(--bg-hover)]/40">
                                                <td className="w-1/3 px-4 py-3 font-medium text-[var(--text-primary)]">
                                                    {t(ev.labelKey as never)}
                                                </td>
                                                <td className="px-4 py-3">
                                                    {rules.length === 0 ? (
                                                        <span className="text-[var(--text-muted)]">
                                                            {t('projects.notifications.noRecipients')}
                                                        </span>
                                                    ) : (
                                                        <div className="flex flex-wrap gap-1.5">
                                                            {rules.map((rule) => (
                                                                <Badge
                                                                    key={rule.id}
                                                                    variant="outline"
                                                                    className="gap-1.5 py-1 text-[11px]"
                                                                >
                                                                    <span>
                                                                        {formatRecipient(
                                                                            rule.recipient_type,
                                                                            rule.recipient_id,
                                                                        )}
                                                                    </span>
                                                                    <span className="rounded bg-[var(--bg-subtle)] px-1 text-[10px] text-[var(--text-muted)]">
                                                                        {rule.channel}
                                                                    </span>
                                                                    {canManageSchemes && (
                                                                        <button
                                                                            type="button"
                                                                            aria-label={t('common.delete')}
                                                                            onClick={() => removeRule(rule.id)}
                                                                            className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                                        >
                                                                            <Trash2 className="size-3" />
                                                                        </button>
                                                                    )}
                                                                </Badge>
                                                            ))}
                                                        </div>
                                                    )}
                                                </td>
                                            </tr>
                                        );
                                    })}
                                </tbody>
                            </table>
                        </div>
                    )}
                </CardContent>
            </Card>

            {/* Connect to ChatOps / Slack Card */}
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
                    <div className="space-y-1">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <MessageSquare className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.notifications.chatCardTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('projects.notifications.chatCardDesc')}</CardDescription>
                    </div>
                    <Button type="button" variant="outline" size="sm" onClick={onGoToApps}>
                        {t('projects.notifications.chatCardAction')}
                    </Button>
                </CardHeader>
            </Card>

            <Dialog open={addOpen} onOpenChange={setAddOpen}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>{t('projects.notifications.addNotification')}</DialogTitle>
                        <DialogDescription>{t('projects.notifications.addModalDesc')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitAddRule} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('projects.notifications.eventCol')}</Label>
                            <Select value={eventType} onValueChange={setEventType}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {NOTIFICATION_EVENTS.map((ev) => (
                                        <SelectItem key={ev.value} value={ev.value}>
                                            {t(ev.labelKey as never)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('projects.notifications.recipientsCol')}</Label>
                            <Select
                                value={recipientType}
                                onValueChange={(val) => {
                                    setRecipientType(val);
                                    if (val === 'project_role') setRecipientId(roles[0] ? String(roles[0].id) : '');
                                    else if (val === 'group') setRecipientId(groups[0] ? String(groups[0].id) : '');
                                    else setRecipientId('');
                                }}
                            >
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {RECIPIENT_TYPES.map((rt) => (
                                        <SelectItem key={rt.value} value={rt.value}>
                                            {t(rt.labelKey as never)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>

                        {recipientType === 'project_role' && (
                            <div className="space-y-1.5">
                                <Label className="text-xs">{t('projects.notifications.recipients.project_role')}</Label>
                                <Select value={recipientId} onValueChange={setRecipientId}>
                                    <SelectTrigger>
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
                            </div>
                        )}

                        {recipientType === 'group' && (
                            <div className="space-y-1.5">
                                <Label className="text-xs">{t('projects.notifications.recipients.group')}</Label>
                                <Select value={recipientId} onValueChange={setRecipientId}>
                                    <SelectTrigger>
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
                            </div>
                        )}

                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('projects.notifications.channelLabel')}</Label>
                            <Select value={channel} onValueChange={(v: 'both' | 'email' | 'in_app') => setChannel(v)}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="both">{t('projects.notifications.channelBoth')}</SelectItem>
                                    <SelectItem value="email">{t('projects.notifications.channelEmail')}</SelectItem>
                                    <SelectItem value="in_app">{t('projects.notifications.channelInApp')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setAddOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('common.add')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );
}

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
        <div className="space-y-5" data-testid="project-email-audit-section">
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <MailWarning className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('projects.emailAudit.title')}</span>
                    </CardTitle>
                    <CardDescription>{t('projects.emailAudit.subtitle')}</CardDescription>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex flex-wrap items-center gap-2.5">
                        <div className="relative min-w-[220px] flex-1">
                            <Search className="pointer-events-none absolute top-2.5 left-2.5 size-3.5 text-[var(--text-muted)]" />
                            <Input
                                value={search}
                                onChange={(e) => setSearch(e.target.value)}
                                placeholder={t('projects.emailAudit.searchPlaceholder')}
                                className="h-8 pl-8 text-xs"
                            />
                        </div>
                        <Select value={statusFilter} onValueChange={setStatusFilter}>
                            <SelectTrigger className="h-8 w-44 text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="all">{t('projects.emailAudit.allStatuses')}</SelectItem>
                                <SelectItem value="sent">{t('projects.emailAudit.statusSent')}</SelectItem>
                                <SelectItem value="actionable">{t('projects.emailAudit.statusActionable')}</SelectItem>
                                <SelectItem value="blocked">{t('projects.emailAudit.statusBlocked')}</SelectItem>
                                <SelectItem value="bounced">{t('projects.emailAudit.statusBounced')}</SelectItem>
                                <SelectItem value="deferred">{t('projects.emailAudit.statusDeferred')}</SelectItem>
                                <SelectItem value="non_actionable">
                                    {t('projects.emailAudit.statusNonActionable')}
                                </SelectItem>
                            </SelectContent>
                        </Select>
                    </div>

                    {filtered.length === 0 ? (
                        <p className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] py-10 text-center text-sm text-[var(--text-muted)]">
                            {t('projects.emailAudit.empty')}
                        </p>
                    ) : (
                        <div className="overflow-x-auto rounded-lg border border-[var(--border-subtle)]">
                            <table className="w-full text-left text-xs">
                                <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-3.5 py-2.5">{t('projects.emailAudit.recipientCol')}</th>
                                        <th className="px-3.5 py-2.5">{t('projects.emailAudit.statusCol')}</th>
                                        <th className="px-3.5 py-2.5">{t('projects.emailAudit.detailsCol')}</th>
                                        <th className="px-3.5 py-2.5">{t('projects.emailAudit.issueCol')}</th>
                                        <th className="px-3.5 py-2.5">{t('projects.emailAudit.dateCol')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {filtered.map((log) => (
                                        <tr key={log.id} className="hover:bg-[var(--bg-hover)]/40">
                                            <td className="px-3.5 py-2.5">
                                                <div className="font-medium text-[var(--text-primary)]">
                                                    {log.recipient_name}
                                                </div>
                                                <div className="text-[11px] text-[var(--text-muted)]">
                                                    {log.recipient_email}
                                                </div>
                                            </td>
                                            <td className="px-3.5 py-2.5">
                                                <Badge variant={statusBadgeVariant(log.status)} className="capitalize">
                                                    {log.status.replace('_', ' ')}
                                                </Badge>
                                            </td>
                                            <td className="max-w-xs truncate px-3.5 py-2.5 text-[var(--text-secondary)]">
                                                {log.details}
                                            </td>
                                            <td className="px-3.5 py-2.5 font-mono">
                                                {log.issue_key ? (
                                                    <Link
                                                        href={`/browse/${log.issue_key}`}
                                                        className="text-[var(--accent-fg)] hover:underline"
                                                    >
                                                        {log.issue_key}
                                                    </Link>
                                                ) : (
                                                    '—'
                                                )}
                                            </td>
                                            <td className="whitespace-nowrap px-3.5 py-2.5 text-[var(--text-muted)]">
                                                {new Date(log.created_at).toLocaleString()}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    )}
                </CardContent>
            </Card>
        </div>
    );
}

interface SystemFieldDef {
    key: string;
    name: string;
    type: string;
    category: 'text' | 'lists' | 'number' | 'date' | 'people' | 'sorting' | 'other';
    description: string;
}

const SYSTEM_FIELDS: SystemFieldDef[] = [
    {
        key: 'summary',
        name: 'Summary',
        type: 'Text',
        category: 'text',
        description: 'Brief one-line summary of the work item.',
    },
    {
        key: 'description',
        name: 'Description',
        type: 'Rich text',
        category: 'text',
        description: 'Detailed context, acceptance criteria, and specs.',
    },
    {
        key: 'assignee',
        name: 'Assignee',
        type: 'People',
        category: 'people',
        description: 'Person currently responsible for this work item.',
    },
    {
        key: 'reporter',
        name: 'Reporter',
        type: 'People',
        category: 'people',
        description: 'Person who created or raised the work item.',
    },
    {
        key: 'priority',
        name: 'Priority',
        type: 'Priority',
        category: 'sorting',
        description: 'Relative urgency and importance of the work item.',
    },
    {
        key: 'labels',
        name: 'Labels',
        type: 'Labels',
        category: 'lists',
        description: 'Tags to categorize and filter work across views.',
    },
    {
        key: 'parent',
        name: 'Parent',
        type: 'Hierarchy',
        category: 'sorting',
        description: 'Parent Epic or Story linking work hierarchy.',
    },
    {
        key: 'due_date',
        name: 'Due date',
        type: 'Date',
        category: 'date',
        description: 'Target date when work should be completed.',
    },
    {
        key: 'start_date',
        name: 'Start date',
        type: 'Date',
        category: 'date',
        description: 'Planned start date on Timeline and Calendar.',
    },
    {
        key: 'story_points',
        name: 'Story points',
        type: 'Number',
        category: 'number',
        description: 'Relative effort estimate for planning and velocity.',
    },
    {
        key: 'original_estimate',
        name: 'Original estimate',
        type: 'Duration',
        category: 'number',
        description: 'Initial time estimate for work tracking.',
    },
    {
        key: 'time_tracking',
        name: 'Time tracking',
        type: 'Time tracking',
        category: 'other',
        description: 'Logged work time vs remaining estimate.',
    },
    {
        key: 'components',
        name: 'Components',
        type: 'Components',
        category: 'lists',
        description: 'Sub-areas or modules owned by sub-teams.',
    },
    {
        key: 'fix_versions',
        name: 'Fix versions',
        type: 'Versions',
        category: 'lists',
        description: 'Target release versions for delivery tracking.',
    },
];

function mapCustomFieldCategory(fieldType: string): SystemFieldDef['category'] {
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
    const [category, setCategory] = useState<'all' | SystemFieldDef['category']>('all');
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

    const visibleSystemFields = SYSTEM_FIELDS.filter((f) => {
        if (category !== 'all' && f.category !== category) return false;
        if (!q) return true;
        return f.name.toLowerCase().includes(q) || f.description.toLowerCase().includes(q);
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

    return (
        <div className="space-y-6" data-testid="project-fields-section">
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
                    <div className="space-y-1">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <ListChecks className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.fields.title')}</span>
                        </CardTitle>
                        <CardDescription>{t('projects.fields.subtitle')}</CardDescription>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        {canAdminister && onConfigureLayouts && (
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={onConfigureLayouts}
                                data-testid="fields-configure-layouts-btn"
                                className="gap-1.5"
                            >
                                <ListChecks className="size-3.5" />
                                <span>{t('projects.fields.configureWorkTypeLayouts')}</span>
                            </Button>
                        )}
                        {canManageSchemes && (
                            <Button variant="outline" size="sm" asChild>
                                <Link href="/admin/custom-fields" className="gap-1.5">
                                    <Plus className="size-3.5" />
                                    <span>{t('projects.fields.manageGlobalLink')}</span>
                                    <ExternalLink className="size-3.5" />
                                </Link>
                            </Button>
                        )}
                    </div>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex flex-wrap items-center gap-2.5">
                        <div className="relative min-w-[220px] flex-1">
                            <Search className="pointer-events-none absolute top-2.5 left-2.5 size-3.5 text-[var(--text-muted)]" />
                            <Input
                                value={search}
                                onChange={(e) => setSearch(e.target.value)}
                                placeholder={t('projects.fields.searchPlaceholder')}
                                className="h-8 pl-8 text-xs"
                            />
                        </div>
                        <Select
                            value={category}
                            onValueChange={(v) => setCategory(v as 'all' | SystemFieldDef['category'])}
                        >
                            <SelectTrigger className="h-8 w-44 text-xs">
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
                    </div>

                    <div className="overflow-x-auto rounded-lg border border-[var(--border-subtle)]">
                        <table className="w-full text-left text-xs">
                            <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                <tr>
                                    <th className="px-4 py-2.5">{t('projects.fields.nameCol')}</th>
                                    <th className="px-4 py-2.5">{t('projects.fields.typeCol')}</th>
                                    <th className="px-4 py-2.5">{t('projects.fields.scopeCol')}</th>
                                    <th className="px-4 py-2.5">{t('projects.fields.descCol')}</th>
                                    <th className="px-4 py-2.5 text-right">{t('projects.fields.activeCol')}</th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-[var(--border-subtle)]">
                                {visibleCustomFields.map((cf) => (
                                    <tr
                                        key={`cf-${cf.id}`}
                                        data-testid={`project-custom-field-row-${cf.id}`}
                                        className="hover:bg-[var(--bg-hover)]/40"
                                    >
                                        <td className="px-4 py-3">
                                            <div className="font-medium text-[var(--text-primary)]">{cf.name}</div>
                                            <div className="font-mono text-[10px] text-[var(--text-muted)]">
                                                {cf.field_key}
                                            </div>
                                        </td>
                                        <td className="px-4 py-3 capitalize text-[var(--text-secondary)]">
                                            {cf.field_type.replace(/_/g, ' ')}
                                        </td>
                                        <td className="px-4 py-3">
                                            <Badge
                                                variant={cf.is_global ? 'outline' : 'primary'}
                                                className="text-[10px]"
                                            >
                                                {cf.is_global
                                                    ? t('projects.fields.scopeAllSpaces')
                                                    : t('projects.fields.scopeProject')}
                                            </Badge>
                                        </td>
                                        <td className="max-w-xs truncate px-4 py-3 text-[var(--text-muted)]">
                                            {cf.description || '—'}
                                        </td>
                                        <td className="px-4 py-3 text-right">
                                            <Switch
                                                checked={cf.enabled_in_project}
                                                disabled={!canAdminister || togglingId === cf.id}
                                                onCheckedChange={(val) => toggleCustomField(cf, val)}
                                                data-testid={`project-field-toggle-${cf.id}`}
                                                aria-label={cf.name}
                                            />
                                        </td>
                                    </tr>
                                ))}

                                {visibleSystemFields.map((sf) => (
                                    <tr key={`sys-${sf.key}`} className="hover:bg-[var(--bg-hover)]/40">
                                        <td className="px-4 py-3">
                                            <div className="flex items-center gap-1.5 font-medium text-[var(--text-primary)]">
                                                <span>{sf.name}</span>
                                                <Badge variant="outline" className="text-[10px]">
                                                    {t('projects.fields.systemBadge')}
                                                </Badge>
                                            </div>
                                        </td>
                                        <td className="px-4 py-3 text-[var(--text-secondary)]">{sf.type}</td>
                                        <td className="px-4 py-3">
                                            <Badge variant="outline" className="text-[10px]">
                                                {t('projects.fields.scopeAllSpaces')}
                                            </Badge>
                                        </td>
                                        <td className="max-w-xs truncate px-4 py-3 text-[var(--text-muted)]">
                                            {sf.description}
                                        </td>
                                        <td className="px-4 py-3 text-right">
                                            <Lock className="ml-auto size-3.5 text-[var(--text-muted)]" />
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                </CardContent>
            </Card>
        </div>
    );
}
