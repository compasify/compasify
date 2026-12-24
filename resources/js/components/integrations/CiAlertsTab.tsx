import { Link, router } from '@inertiajs/react';
import { useId, useState } from 'react';
import { toast } from 'sonner';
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
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { AlertIncidentDto, CiAlertReceiverDto, CiAlertReceiverKind } from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';
import { Activity, AlertTriangle, ExternalLink, Plus } from 'lucide-react';
import {
    SettingsCard,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import {
    AddressLine,
    ConnectionControls,
    ConnectionDetails,
    FormActions,
    FormSwitch,
} from '@/components/integrations/ConnectionParts';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { EmptyState } from '@/components/empty/EmptyState';

const CI_PROVIDERS = [
    { value: 'jenkins', label: 'Jenkins' },
    { value: 'github_actions', label: 'GitHub Actions' },
    { value: 'gitlab_ci', label: 'GitLab CI' },
    { value: 'generic', label: 'Generic CI' },
];

const ALERT_PROVIDERS = [
    { value: 'sentry', label: 'Sentry' },
    { value: 'prometheus', label: 'Prometheus Alertmanager' },
    { value: 'grafana', label: 'Grafana Alerts' },
    { value: 'generic', label: 'Generic Alert' },
];

const PROVIDERS = [...CI_PROVIDERS, ...ALERT_PROVIDERS];

const providerLabel = (provider: string) => PROVIDERS.find((known) => known.value === provider)?.label ?? provider;

export function CiAlertsTab({
    receivers,
    incidents = [],
    projects,
}: {
    receivers: CiAlertReceiverDto[];
    incidents?: AlertIncidentDto[];
    projects: Project[];
}) {
    const { t } = useTranslation();
    const id = useId();

    const [formOpen, setFormOpen] = useState(false);
    const [editing, setEditing] = useState<CiAlertReceiverDto | null>(null);
    const [saving, setSaving] = useState(false);

    const [projectId, setProjectId] = useState(projects[0]?.id ? String(projects[0].id) : '');
    const [kind, setKind] = useState<CiAlertReceiverKind>('alert');
    const [provider, setProvider] = useState('sentry');
    const [name, setName] = useState('');
    const [secret, setSecret] = useState('');
    const [isActive, setIsActive] = useState(true);

    const [deleteTarget, setDeleteTarget] = useState<CiAlertReceiverDto | null>(null);
    const [formError, setFormError] = useState<string | null>(null);

    const openCreate = () => {
        setEditing(null);
        setFormError(null);
        setProjectId(projects[0]?.id ? String(projects[0].id) : '');
        setKind('alert');
        setProvider('sentry');
        setName('');
        setSecret('');
        setIsActive(true);
        setFormOpen(true);
    };

    const openEdit = (rec: CiAlertReceiverDto) => {
        setEditing(rec);
        setFormError(null);
        setProjectId(String(rec.project_id));
        setKind((rec.kind === 'ci' ? 'ci' : 'alert') as CiAlertReceiverKind);
        setProvider(rec.provider);
        setName(rec.name);
        setSecret('');
        setIsActive(Boolean(rec.is_active));
        setFormOpen(true);
    };

    const submitForm = (e: React.FormEvent) => {
        e.preventDefault();
        if (!projectId) return;

        const payload: Record<string, unknown> = {
            project_id: Number(projectId),
            kind,
            provider,
            name: name.trim(),
            is_active: isActive,
        };
        if (secret !== '') payload.secret = secret;

        setSaving(true);
        setFormError(null);
        const onError = (errors: Record<string, string | undefined>) => {
            const first = Object.values(errors)[0];
            const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
            setFormError(msg);
            toast.error(msg);
        };
        if (editing) {
            router.patch(`/admin/ci-alert-receivers/${editing.id}`, payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setSecret('');
                    setFormOpen(false);
                },
                onError,
            });
        } else {
            router.post('/admin/ci-alert-receivers', payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setSecret('');
                    setFormOpen(false);
                },
                onError,
            });
        }
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/ci-alert-receivers/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
            onError: (errors) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
            },
        });
    };

    const severityLabel = (raw: string) => {
        const known = (['critical', 'high', 'medium', 'low'] as const).find((level) => level === raw.toLowerCase());
        return known ? t(`integrations.connections.severities.${known}`) : raw;
    };

    const providerOptions = kind === 'ci' ? CI_PROVIDERS : ALERT_PROVIDERS;

    return (
        <div className="space-y-6" data-testid="hub-ci-alerts-panel">
            {receivers.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('enterpriseIntegrations.ciAlerts.empty')}
                    description={
                        projects.length > 0
                            ? t('integrations.connections.receiversHint')
                            : t('integrations.connections.projectRequired')
                    }
                    actionLabel={projects.length > 0 ? t('enterpriseIntegrations.ciAlerts.addReceiver') : undefined}
                    onAction={projects.length > 0 ? openCreate : undefined}
                />
            ) : (
                <SettingsCard
                    title={t('integrations.connections.receivers')}
                    count={receivers.length}
                    action={
                        <Button
                            className="max-sm:h-11"
                            type="button"
                            size="sm"
                            onClick={openCreate}
                            disabled={projects.length === 0}
                            data-testid="add-ci-alert-receiver-btn"
                        >
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('enterpriseIntegrations.ciAlerts.addReceiver')}
                        </Button>
                    }
                >
                    <SettingsRows>
                        {receivers.map((rec) => (
                            <SettingsRow
                                key={rec.id}
                                data-testid={`ci-alert-receiver-card-${rec.id}`}
                                icon={rec.kind === 'ci' ? Activity : AlertTriangle}
                                title={rec.name}
                                meta={
                                    <span className="flex flex-wrap gap-x-2 text-xs font-normal text-[var(--text-muted)]">
                                        <span>
                                            {rec.kind === 'ci'
                                                ? t('integrations.connections.kindCi')
                                                : t('integrations.connections.kindAlert')}
                                            {' · '}
                                            {providerLabel(rec.provider)}
                                        </span>
                                        {rec.project_key && <span className="font-mono">{rec.project_key}</span>}
                                    </span>
                                }
                                inactive={!rec.is_active}
                                actions={
                                    <ConnectionControls
                                        name={rec.name}
                                        active={Boolean(rec.is_active)}
                                        onEdit={() => openEdit(rec)}
                                        onDelete={() => setDeleteTarget(rec)}
                                    />
                                }
                            >
                                <ConnectionDetails>
                                    <AddressLine
                                        label={t('enterpriseIntegrations.ciAlerts.endpointUrl')}
                                        name={rec.name}
                                        value={rec.webhook_url}
                                    />
                                </ConnectionDetails>
                            </SettingsRow>
                        ))}
                    </SettingsRows>
                </SettingsCard>
            )}

            {incidents.length > 0 && (
                <SettingsCard title={t('enterpriseIntegrations.ciAlerts.incidentsTitle')} count={incidents.length}>
                    <SettingsRows>
                        {incidents.map((inc) => (
                            <SettingsRow
                                key={inc.id}
                                data-testid={`alert-incident-row-${inc.id}`}
                                title={inc.title}
                                meta={
                                    <Badge variant={inc.status === 'resolved' ? 'success' : 'danger'}>
                                        {inc.status === 'resolved'
                                            ? t('enterpriseIntegrations.ciAlerts.statusResolved')
                                            : t('enterpriseIntegrations.ciAlerts.statusFiring')}
                                    </Badge>
                                }
                                description={[
                                    providerLabel(inc.provider),
                                    `${t('enterpriseIntegrations.ciAlerts.severity')}: ${severityLabel(inc.severity)}`,
                                    t('enterpriseIntegrations.ciAlerts.occurrences', { count: inc.occurrence_count }),
                                    new Date(inc.last_seen_at).toLocaleString(),
                                ].join(' · ')}
                                actions={
                                    (inc.issue_key || inc.external_url) && (
                                        <>
                                            {inc.issue_key && (
                                                <Link
                                                    href={`/browse/${inc.issue_key}`}
                                                    className="inline-flex items-center font-mono text-xs font-medium text-[var(--accent-fg)] hover:underline max-sm:min-h-11"
                                                >
                                                    {inc.issue_key}
                                                </Link>
                                            )}
                                            {inc.external_url && (
                                                <Button
                                                    asChild
                                                    size="icon"
                                                    variant="ghost"
                                                    className="text-[var(--text-muted)] max-sm:size-11"
                                                >
                                                    <a
                                                        href={inc.external_url}
                                                        target="_blank"
                                                        rel="noreferrer"
                                                        aria-label={`${providerLabel(inc.provider)}: ${inc.title}`}
                                                    >
                                                        <ExternalLink className="h-4 w-4" />
                                                    </a>
                                                </Button>
                                            )}
                                        </>
                                    )
                                }
                            />
                        ))}
                    </SettingsRows>
                </SettingsCard>
            )}
            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>
                            {editing
                                ? t('enterpriseIntegrations.ciAlerts.editReceiver')
                                : t('enterpriseIntegrations.ciAlerts.addReceiver')}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitForm} className="space-y-4">
                        {formError && (
                            <SettingsNote role="alert" tone="danger">
                                {formError}
                            </SettingsNote>
                        )}
                        <SettingsField
                            id={`${id}-projectLabel`}
                            label={t('enterpriseIntegrations.ciAlerts.projectLabel')}
                        >
                            <Select value={projectId} onValueChange={setProjectId}>
                                <SelectTrigger id={`${id}-projectLabel`}>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {projects.map((p) => (
                                        <SelectItem key={p.id} value={String(p.id)}>
                                            {p.key} — {p.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </SettingsField>
                        <div className="grid gap-3 sm:grid-cols-2">
                            <SettingsField id={`${id}-kind`} label={t('enterpriseIntegrations.ciAlerts.kind')}>
                                <Select
                                    value={kind}
                                    onValueChange={(v) => {
                                        const nextKind = v as CiAlertReceiverKind;
                                        setKind(nextKind);
                                        setProvider(nextKind === 'ci' ? 'jenkins' : 'sentry');
                                    }}
                                >
                                    <SelectTrigger id={`${id}-kind`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="alert">
                                            {t('enterpriseIntegrations.ciAlerts.kindAlert')}
                                        </SelectItem>
                                        <SelectItem value="ci">
                                            {t('enterpriseIntegrations.ciAlerts.kindCi')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                            <SettingsField id={`${id}-provider`} label={t('enterpriseIntegrations.ciAlerts.provider')}>
                                <Select value={provider} onValueChange={setProvider}>
                                    <SelectTrigger id={`${id}-provider`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {providerOptions.map((opt) => (
                                            <SelectItem key={opt.value} value={opt.value}>
                                                {opt.label}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                        </div>
                        <SettingsField id={`${id}-name`} label={t('enterpriseIntegrations.ciAlerts.name')}>
                            <Input
                                id={`${id}-name`}
                                value={name}
                                onChange={(e) => setName(e.target.value)}
                                placeholder="Production Sentry Alerts"
                                required
                            />
                        </SettingsField>
                        <SettingsField id={`${id}-secret`} label={t('enterpriseIntegrations.ciAlerts.secret')}>
                            <Input
                                id={`${id}-secret`}
                                type="password"
                                value={secret}
                                onChange={(e) => setSecret(e.target.value)}
                                placeholder={
                                    editing?.has_secret
                                        ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                        : '••••••••'
                                }
                            />
                        </SettingsField>
                        <FormSwitch label={t('common.enabled')} checked={isActive} onCheckedChange={setIsActive} />
                        <FormActions onCancel={() => setFormOpen(false)}>
                            <Button type="submit" disabled={saving} data-testid="save-ci-alert-receiver-btn">
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </FormActions>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('enterpriseIntegrations.ciAlerts.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('enterpriseIntegrations.ciAlerts.deleteDesc', { name: deleteTarget?.name ?? '' })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmDelete}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}
