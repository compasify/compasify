import { Link, router } from '@inertiajs/react';
import { Activity, AlertTriangle, Check, Copy, ExternalLink, Pencil, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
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
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import type { AlertIncidentDto, CiAlertReceiverDto, CiAlertReceiverKind } from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';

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

    const [formOpen, setFormOpen] = useState(false);
    const [editing, setEditing] = useState<CiAlertReceiverDto | null>(null);
    const [saving, setSaving] = useState(false);

    const [projectId, setProjectId] = useState(projects[0]?.id ? String(projects[0].id) : '');
    const [kind, setKind] = useState<CiAlertReceiverKind>('alert');
    const [provider, setProvider] = useState('sentry');
    const [name, setName] = useState('');
    const [secret, setSecret] = useState('');
    const [isActive, setIsActive] = useState(true);

    const [copiedId, setCopiedId] = useState<number | null>(null);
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

    const copyEndpoint = async (rec: CiAlertReceiverDto) => {
        try {
            await navigator.clipboard.writeText(rec.webhook_url);
            setCopiedId(rec.id);
            setTimeout(() => setCopiedId((p) => (p === rec.id ? null : p)), 2000);
        } catch {
            // Clipboard unavailable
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

    const providerOptions = kind === 'ci' ? CI_PROVIDERS : ALERT_PROVIDERS;

    return (
        <div className="space-y-6" data-testid="hub-ci-alerts-panel">
            <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h2 className="text-base font-semibold text-[var(--text-primary)]">
                            {t('enterpriseIntegrations.ciAlerts.title')}
                        </h2>
                        <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                            {t('enterpriseIntegrations.ciAlerts.subtitle')}
                        </p>
                    </div>
                    <Button
                        type="button"
                        onClick={openCreate}
                        disabled={projects.length === 0}
                        data-testid="add-ci-alert-receiver-btn"
                    >
                        <Plus className="mr-1.5 h-4 w-4" />
                        {t('enterpriseIntegrations.ciAlerts.addReceiver')}
                    </Button>
                </div>

                {receivers.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('enterpriseIntegrations.ciAlerts.title')}
                        description={t('enterpriseIntegrations.ciAlerts.empty')}
                        actionLabel={projects.length > 0 ? t('enterpriseIntegrations.ciAlerts.addReceiver') : undefined}
                        onAction={projects.length > 0 ? openCreate : undefined}
                    />
                ) : (
                    <div className="space-y-3">
                        {receivers.map((rec) => (
                            <Card key={rec.id} data-testid={`ci-alert-receiver-card-${rec.id}`}>
                                <CardContent className="flex flex-col gap-3 p-4 sm:flex-row sm:items-center sm:justify-between">
                                    <div className="min-w-0 space-y-1.5">
                                        <div className="flex flex-wrap items-center gap-2">
                                            {rec.kind === 'ci' ? (
                                                <Activity className="h-4 w-4 text-[var(--accent-fg)]" />
                                            ) : (
                                                <AlertTriangle className="h-4 w-4 text-[var(--warning-fg)]" />
                                            )}
                                            <span className="font-semibold text-[var(--text-primary)]">{rec.name}</span>
                                            <Badge variant="outline" className="text-[10px] uppercase">
                                                {rec.kind} · {rec.provider}
                                            </Badge>
                                            {rec.project_key && (
                                                <Badge variant="primary" className="font-mono text-[10px]">
                                                    {rec.project_key}
                                                </Badge>
                                            )}
                                            <Badge
                                                variant={rec.is_active ? 'success' : 'default'}
                                                className="text-[10px]"
                                            >
                                                {rec.is_active ? t('common.enabled') : t('common.disabled')}
                                            </Badge>
                                        </div>
                                        <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--text-muted)]">
                                            <span className="font-medium">
                                                {t('enterpriseIntegrations.ciAlerts.endpointUrl')}:
                                            </span>
                                            <code className="rounded bg-[var(--bg-subtle)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-primary)]">
                                                {rec.webhook_url}
                                            </code>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="h-6 px-2"
                                                onClick={() => void copyEndpoint(rec)}
                                            >
                                                {copiedId === rec.id ? (
                                                    <Check className="h-3.5 w-3.5 text-[var(--success-fg)]" />
                                                ) : (
                                                    <Copy className="h-3.5 w-3.5" />
                                                )}
                                            </Button>
                                        </div>
                                    </div>
                                    <div className="flex items-center gap-2">
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            aria-label={t('common.edit')}
                                            onClick={() => openEdit(rec)}
                                        >
                                            <Pencil className="h-3.5 w-3.5" />
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            className="text-[var(--danger-fg)]"
                                            aria-label={t('common.delete')}
                                            onClick={() => setDeleteTarget(rec)}
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                )}
            </div>

            {incidents.length > 0 && (
                <Card>
                    <CardHeader className="pb-2">
                        <CardTitle className="flex items-center gap-2 text-sm">
                            <AlertTriangle className="h-4 w-4 text-[var(--warning-fg)]" />
                            <span>
                                {t('enterpriseIntegrations.ciAlerts.incidentsTitle')} ({incidents.length})
                            </span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="divide-y divide-[var(--border-subtle)] text-xs">
                        {incidents.map((inc) => (
                            <div
                                key={inc.id}
                                className="flex flex-wrap items-center justify-between gap-2 py-2.5"
                                data-testid={`alert-incident-row-${inc.id}`}
                            >
                                <div className="min-w-0 space-y-0.5">
                                    <div className="flex flex-wrap items-center gap-2">
                                        <Badge
                                            variant={inc.status === 'resolved' ? 'success' : 'danger'}
                                            className="text-[10px] uppercase"
                                        >
                                            {inc.status}
                                        </Badge>
                                        <Badge variant="outline" className="text-[10px] uppercase">
                                            {inc.provider} · {inc.severity}
                                        </Badge>
                                        <span className="font-semibold text-[var(--text-primary)]">{inc.title}</span>
                                    </div>
                                    <p className="text-[11px] text-[var(--text-muted)]">
                                        {t('enterpriseIntegrations.ciAlerts.occurrences', {
                                            count: inc.occurrence_count,
                                        })}{' '}
                                        · {new Date(inc.last_seen_at).toLocaleString()}
                                    </p>
                                </div>
                                <div className="flex items-center gap-2">
                                    {inc.issue_key && (
                                        <Link
                                            href={`/browse/${inc.issue_key}`}
                                            className="rounded bg-[var(--accent-subtle)] px-2 py-0.5 font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                                        >
                                            {inc.issue_key}
                                        </Link>
                                    )}
                                    {inc.external_url && (
                                        <a
                                            href={inc.external_url}
                                            target="_blank"
                                            rel="noreferrer"
                                            className="text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                        >
                                            <ExternalLink className="h-3.5 w-3.5" />
                                        </a>
                                    )}
                                </div>
                            </div>
                        ))}
                    </CardContent>
                </Card>
            )}

            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>
                            {editing
                                ? t('enterpriseIntegrations.ciAlerts.editReceiver')
                                : t('enterpriseIntegrations.ciAlerts.addReceiver')}
                        </DialogTitle>
                        <DialogDescription>{t('enterpriseIntegrations.ciAlerts.subtitle')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitForm} className="space-y-4">
                        {formError && (
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {formError}
                            </div>
                        )}
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.ciAlerts.projectLabel')}</Label>
                            <Select value={projectId} onValueChange={setProjectId}>
                                <SelectTrigger>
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
                        </div>
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.ciAlerts.kind')}</Label>
                                <Select
                                    value={kind}
                                    onValueChange={(v) => {
                                        const nextKind = v as CiAlertReceiverKind;
                                        setKind(nextKind);
                                        setProvider(nextKind === 'ci' ? 'jenkins' : 'sentry');
                                    }}
                                >
                                    <SelectTrigger>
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
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.ciAlerts.provider')}</Label>
                                <Select value={provider} onValueChange={setProvider}>
                                    <SelectTrigger>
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
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.ciAlerts.name')}</Label>
                            <Input
                                value={name}
                                onChange={(e) => setName(e.target.value)}
                                placeholder="Production Sentry Alerts"
                                required
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.ciAlerts.secret')}</Label>
                            <Input
                                type="password"
                                value={secret}
                                onChange={(e) => setSecret(e.target.value)}
                                placeholder={
                                    editing?.has_secret
                                        ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                        : '••••••••'
                                }
                            />
                        </div>
                        <label className="flex items-center gap-2 text-xs text-[var(--text-primary)]">
                            <Switch checked={isActive} onCheckedChange={setIsActive} />
                            <span>{t('common.enabled')}</span>
                        </label>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setFormOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={saving} data-testid="save-ci-alert-receiver-btn">
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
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
