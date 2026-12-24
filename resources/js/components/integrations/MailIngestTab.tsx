import { router } from '@inertiajs/react';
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
import { buildJsonHeaders } from '@/lib/http';
import type {
    ImapConnectionReportDto,
    MailIngestConfigDto,
    MailIngestMode,
    MailTlsMode,
} from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';
import { Mail, Play, Plus, RefreshCw } from 'lucide-react';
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
    ConnectionReport,
    FormActions,
    FormSwitch,
    FormSwitches,
    stateLabel,
} from '@/components/integrations/ConnectionParts';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { Input } from '@/components/ui/input';
import { EmptyState } from '@/components/empty/EmptyState';

export function MailIngestTab({ configs, projects }: { configs: MailIngestConfigDto[]; projects: Project[] }) {
    const { t } = useTranslation();
    const id = useId();

    const [formOpen, setFormOpen] = useState(false);
    const [editing, setEditing] = useState<MailIngestConfigDto | null>(null);
    const [saving, setSaving] = useState(false);

    const [projectId, setProjectId] = useState(projects[0]?.id ? String(projects[0].id) : '');
    const [name, setName] = useState('Support Mailbox');
    const [ingestAddress, setIngestAddress] = useState('');
    const [mode, setMode] = useState<MailIngestMode>('imap');
    const [imapHost, setImapHost] = useState('');
    const [imapPort, setImapPort] = useState('993');
    const [imapTlsMode, setImapTlsMode] = useState<MailTlsMode>('implicit_tls');
    const [imapUsername, setImapUsername] = useState('');
    const [imapPassword, setImapPassword] = useState('');
    const [imapMailbox, setImapMailbox] = useState('INBOX');
    const [pollCron, setPollCron] = useState('*/5 * * * *');
    const [webhookSecret, setWebhookSecret] = useState('');
    const [ssrfAllowlistText, setSsrfAllowlistText] = useState('');
    const [customCaPem, setCustomCaPem] = useState('');
    const [allowInsecureTls, setAllowInsecureTls] = useState(false);
    const [isActive, setIsActive] = useState(true);

    const [busyId, setBusyId] = useState<number | null>(null);
    const [reports, setReports] = useState<Record<number, ImapConnectionReportDto>>({});
    const [deleteTarget, setDeleteTarget] = useState<MailIngestConfigDto | null>(null);
    const [formError, setFormError] = useState<string | null>(null);

    const openCreate = () => {
        setEditing(null);
        setFormError(null);
        setProjectId(projects[0]?.id ? String(projects[0].id) : '');
        setName('Support Mailbox');
        setIngestAddress('');
        setMode('imap');
        setImapHost('');
        setImapPort('993');
        setImapTlsMode('implicit_tls');
        setImapUsername('');
        setImapPassword('');
        setImapMailbox('INBOX');
        setPollCron('*/5 * * * *');
        setWebhookSecret('');
        setSsrfAllowlistText('');
        setCustomCaPem('');
        setAllowInsecureTls(false);
        setIsActive(true);
        setFormOpen(true);
    };

    const openEdit = (cfg: MailIngestConfigDto) => {
        setEditing(cfg);
        setFormError(null);
        setProjectId(String(cfg.project_id));
        setName(cfg.name);
        setIngestAddress(cfg.ingest_address);
        setMode((cfg.mode === 'webhook' || cfg.mode === 'both' ? cfg.mode : 'imap') as MailIngestMode);
        setImapHost(cfg.imap_host ?? '');
        setImapPort(String(cfg.imap_port || 993));
        setImapTlsMode((cfg.imap_tls_mode as MailTlsMode) || 'implicit_tls');
        setImapUsername(cfg.imap_username ?? '');
        setImapPassword('');
        setImapMailbox(cfg.imap_mailbox || 'INBOX');
        setPollCron(cfg.poll_cron || '*/5 * * * *');
        setWebhookSecret('');
        setSsrfAllowlistText((cfg.ssrf_allowlist ?? []).join('\n'));
        setCustomCaPem(cfg.custom_ca_pem ?? '');
        setAllowInsecureTls(Boolean(cfg.allow_insecure_tls));
        setIsActive(Boolean(cfg.is_active));
        setFormOpen(true);
    };

    const submitForm = (e: React.FormEvent) => {
        e.preventDefault();
        if (!projectId) return;
        const ssrfAllowlist = ssrfAllowlistText
            .split(/\r?\n|,/)
            .map((s) => s.trim())
            .filter(Boolean);

        const payload: Record<string, unknown> = {
            project_id: Number(projectId),
            name: name.trim(),
            ingest_address: ingestAddress.trim(),
            mode,
            imap_host: imapHost.trim() || null,
            imap_port: Number(imapPort) || 993,
            imap_tls_mode: imapTlsMode,
            imap_username: imapUsername.trim() || null,
            imap_mailbox: imapMailbox.trim() || 'INBOX',
            poll_cron: pollCron.trim() || '*/5 * * * *',
            ssrf_allowlist: ssrfAllowlist,
            custom_ca_pem: customCaPem.trim() || null,
            allow_insecure_tls: allowInsecureTls,
            is_active: isActive,
        };
        if (imapPassword !== '') payload.imap_password = imapPassword;
        if (webhookSecret !== '') payload.webhook_secret = webhookSecret;

        setSaving(true);
        setFormError(null);
        const onError = (errors: Record<string, string | undefined>) => {
            const first = Object.values(errors)[0];
            const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
            setFormError(msg);
            toast.error(msg);
        };
        if (editing) {
            router.patch(`/admin/mail-ingest/${editing.id}`, payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setImapPassword('');
                    setWebhookSecret('');
                    setFormOpen(false);
                },
                onError,
            });
        } else {
            router.post('/admin/mail-ingest', payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setImapPassword('');
                    setWebhookSecret('');
                    setFormOpen(false);
                },
                onError,
            });
        }
    };

    const testImap = async (cfg: MailIngestConfigDto) => {
        setBusyId(cfg.id);
        try {
            const res = await fetch(`/admin/mail-ingest/${cfg.id}/test-connection`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            const data = (await res.json().catch(() => null)) as ImapConnectionReportDto | { message?: string } | null;
            if (res.ok && data && 'reachable' in data) {
                setReports((prev) => ({ ...prev, [cfg.id]: data }));
                if (data.reachable && data.authenticated) {
                    toast.success(data.message);
                } else {
                    toast.error(data.message);
                }
            } else {
                toast.error(data && 'message' in data && data.message ? data.message : t('errors.serverErrorTitle'));
            }
        } catch {
            toast.error(t('errors.serverErrorTitle'));
        } finally {
            setBusyId(null);
        }
    };

    const pollNow = async (cfg: MailIngestConfigDto) => {
        setBusyId(cfg.id);
        try {
            const res = await fetch(`/admin/mail-ingest/${cfg.id}/poll`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            const data = (await res.json().catch(() => null)) as {
                ok?: boolean;
                scanned?: number;
                created_issues?: number;
                created_comments?: number;
                message?: string;
            } | null;
            if (res.ok) {
                toast.success(
                    `${t('enterpriseIntegrations.mail.pollSucceeded')} (${data?.created_issues ?? 0} / ${data?.created_comments ?? 0})`,
                );
                router.reload({ only: ['mailIngestConfigs'] });
            } else {
                toast.error(data?.message || t('errors.serverErrorTitle'));
            }
        } catch {
            toast.error(t('errors.serverErrorTitle'));
        } finally {
            setBusyId(null);
        }
    };

    const tlsLabel = (raw: string) => {
        if (raw === 'implicit_tls') return t('enterpriseIntegrations.mail.tlsImplicit');
        if (raw === 'start_tls') return t('enterpriseIntegrations.mail.tlsStartTls');
        return raw === 'plain' ? t('enterpriseIntegrations.mail.tlsPlain') : raw;
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/mail-ingest/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
            onError: (errors) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
            },
        });
    };

    return (
        <div className="space-y-6" data-testid="hub-mail-panel">
            {configs.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('enterpriseIntegrations.mail.empty')}
                    description={
                        projects.length > 0
                            ? t('integrations.connections.mailHint')
                            : t('integrations.connections.projectRequired')
                    }
                    actionLabel={projects.length > 0 ? t('enterpriseIntegrations.mail.addConfig') : undefined}
                    onAction={projects.length > 0 ? openCreate : undefined}
                />
            ) : (
                <SettingsCard
                    title={t('integrations.connections.mail')}
                    count={configs.length}
                    action={
                        <Button
                            className="max-sm:h-11"
                            type="button"
                            size="sm"
                            onClick={openCreate}
                            disabled={projects.length === 0}
                            data-testid="add-mail-ingest-btn"
                        >
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('enterpriseIntegrations.mail.addConfig')}
                        </Button>
                    }
                >
                    <SettingsRows>
                        {configs.map((cfg) => {
                            const report = reports[cfg.id];
                            const busy = busyId === cfg.id;
                            const polls = cfg.mode === 'imap' || cfg.mode === 'both';
                            return (
                                <SettingsRow
                                    key={cfg.id}
                                    data-testid={`mail-ingest-card-${cfg.id}`}
                                    icon={Mail}
                                    title={cfg.name}
                                    meta={
                                        <span className="flex flex-wrap gap-x-2 text-xs font-normal text-[var(--text-muted)]">
                                            <span>
                                                {cfg.mode === 'both'
                                                    ? t('integrations.connections.mailBoth')
                                                    : cfg.mode === 'imap'
                                                      ? 'IMAP'
                                                      : t('integrations.connections.mailWebhook')}
                                            </span>
                                            {cfg.project_key && <span className="font-mono">{cfg.project_key}</span>}
                                        </span>
                                    }
                                    description={
                                        <>
                                            {cfg.ingest_address}
                                            {cfg.imap_host &&
                                                ` · ${cfg.imap_host}:${cfg.imap_port} · ${tlsLabel(cfg.imap_tls_mode)}`}
                                        </>
                                    }
                                    inactive={!cfg.is_active}
                                    actions={
                                        <ConnectionControls
                                            name={cfg.name}
                                            active={Boolean(cfg.is_active)}
                                            busy={busy}
                                            menu={
                                                polls
                                                    ? [
                                                          {
                                                              key: 'test',
                                                              label: t('enterpriseIntegrations.mail.testConnection'),
                                                              icon: Play,
                                                              testId: `test-mail-btn-${cfg.id}`,
                                                              onSelect: () => void testImap(cfg),
                                                          },
                                                      ]
                                                    : []
                                            }
                                            onEdit={() => openEdit(cfg)}
                                            onDelete={() => setDeleteTarget(cfg)}
                                        >
                                            {polls && (
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className="max-sm:h-11"
                                                    disabled={busy}
                                                    onClick={() => void pollNow(cfg)}
                                                    data-testid={`poll-mail-btn-${cfg.id}`}
                                                >
                                                    <RefreshCw className="mr-1.5 h-3.5 w-3.5" />
                                                    {t('enterpriseIntegrations.mail.pollNow')}
                                                </Button>
                                            )}
                                        </ConnectionControls>
                                    }
                                >
                                    <ConnectionDetails>
                                        <p>
                                            {t('enterpriseIntegrations.mail.lastPolled')}:{' '}
                                            {cfg.last_polled_at
                                                ? new Date(cfg.last_polled_at).toLocaleString()
                                                : t('enterpriseIntegrations.mail.neverPolled')}
                                            {cfg.last_poll_status && ` · ${stateLabel(t, cfg.last_poll_status)}`}
                                        </p>
                                        {cfg.last_poll_error && (
                                            <p className="text-[var(--danger-fg)] wrap-anywhere">
                                                {cfg.last_poll_error}
                                            </p>
                                        )}
                                        <AddressLine
                                            label={t('enterpriseIntegrations.mail.webhookUrl')}
                                            name={cfg.name}
                                            value={cfg.webhook_url}
                                        />
                                        {report && (
                                            <ConnectionReport
                                                ok={report.reachable && report.authenticated}
                                                message={report.message}
                                                facts={`${report.mailbox ? `${report.mailbox} · ` : ''}${report.latency_ms} ms`}
                                            />
                                        )}
                                    </ConnectionDetails>
                                </SettingsRow>
                            );
                        })}
                    </SettingsRows>
                </SettingsCard>
            )}
            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent
                    className="max-w-xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editing
                                    ? t('enterpriseIntegrations.mail.editConfig')
                                    : t('enterpriseIntegrations.mail.addConfig')}
                            </DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={submitForm} className="space-y-4">
                        {formError && (
                            <SettingsNote role="alert" tone="danger">
                                {formError}
                            </SettingsNote>
                        )}
                        <div className="grid gap-3 sm:grid-cols-2">
                            <SettingsField
                                id={`${id}-projectLabel`}
                                label={t('enterpriseIntegrations.mail.projectLabel')}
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
                            <SettingsField id={`${id}-mode`} label={t('enterpriseIntegrations.mail.mode')}>
                                <Select value={mode} onValueChange={(v) => setMode(v as MailIngestMode)}>
                                    <SelectTrigger id={`${id}-mode`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="imap">
                                            {t('enterpriseIntegrations.mail.modeImap')}
                                        </SelectItem>
                                        <SelectItem value="webhook">
                                            {t('enterpriseIntegrations.mail.modeWebhook')}
                                        </SelectItem>
                                        <SelectItem value="both">
                                            {t('enterpriseIntegrations.mail.modeBoth')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                            <SettingsField id={`${id}-name`} label={t('enterpriseIntegrations.mail.name')}>
                                <Input
                                    id={`${id}-name`}
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                    required
                                />
                            </SettingsField>
                            <SettingsField
                                id={`${id}-ingestAddress`}
                                label={t('enterpriseIntegrations.mail.ingestAddress')}
                            >
                                <Input
                                    id={`${id}-ingestAddress`}
                                    type="email"
                                    value={ingestAddress}
                                    onChange={(e) => setIngestAddress(e.target.value)}
                                    placeholder="support@company.com"
                                    required
                                />
                            </SettingsField>

                            {(mode === 'imap' || mode === 'both') && (
                                <>
                                    <SettingsField
                                        id={`${id}-imapHost`}
                                        label={t('enterpriseIntegrations.mail.imapHost')}
                                    >
                                        <Input
                                            id={`${id}-imapHost`}
                                            value={imapHost}
                                            onChange={(e) => setImapHost(e.target.value)}
                                            placeholder="imap.company.com"
                                        />
                                    </SettingsField>
                                    <div className="grid grid-cols-2 gap-2">
                                        <SettingsField
                                            id={`${id}-imapPort`}
                                            label={t('enterpriseIntegrations.mail.imapPort')}
                                        >
                                            <Input
                                                id={`${id}-imapPort`}
                                                type="number"
                                                value={imapPort}
                                                onChange={(e) => setImapPort(e.target.value)}
                                            />
                                        </SettingsField>
                                        <SettingsField
                                            id={`${id}-imapTlsMode`}
                                            label={t('enterpriseIntegrations.mail.imapTlsMode')}
                                        >
                                            <Select
                                                value={imapTlsMode}
                                                onValueChange={(v) => setImapTlsMode(v as MailTlsMode)}
                                            >
                                                <SelectTrigger id={`${id}-imapTlsMode`}>
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="implicit_tls">
                                                        {t('enterpriseIntegrations.mail.tlsImplicit')}
                                                    </SelectItem>
                                                    <SelectItem value="start_tls">
                                                        {t('enterpriseIntegrations.mail.tlsStartTls')}
                                                    </SelectItem>
                                                    <SelectItem value="plain">
                                                        {t('enterpriseIntegrations.mail.tlsPlain')}
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </SettingsField>
                                    </div>
                                    <SettingsField
                                        id={`${id}-imapUsername`}
                                        label={t('enterpriseIntegrations.mail.imapUsername')}
                                    >
                                        <Input
                                            id={`${id}-imapUsername`}
                                            value={imapUsername}
                                            onChange={(e) => setImapUsername(e.target.value)}
                                        />
                                    </SettingsField>
                                    <SettingsField
                                        id={`${id}-imapPassword`}
                                        label={t('enterpriseIntegrations.mail.imapPassword')}
                                    >
                                        <Input
                                            id={`${id}-imapPassword`}
                                            type="password"
                                            value={imapPassword}
                                            onChange={(e) => setImapPassword(e.target.value)}
                                            placeholder={
                                                editing?.has_imap_password
                                                    ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                                    : '••••••••'
                                            }
                                        />
                                    </SettingsField>
                                    <SettingsField
                                        id={`${id}-imapMailbox`}
                                        label={t('enterpriseIntegrations.mail.imapMailbox')}
                                    >
                                        <Input
                                            id={`${id}-imapMailbox`}
                                            value={imapMailbox}
                                            onChange={(e) => setImapMailbox(e.target.value)}
                                        />
                                    </SettingsField>
                                    <SettingsField
                                        id={`${id}-pollCron`}
                                        label={t('enterpriseIntegrations.mail.pollCron')}
                                    >
                                        <Input
                                            id={`${id}-pollCron`}
                                            value={pollCron}
                                            onChange={(e) => setPollCron(e.target.value)}
                                            className="font-mono text-xs"
                                        />
                                    </SettingsField>
                                </>
                            )}

                            <SettingsField
                                id={`${id}-webhookSecret`}
                                label={t('enterpriseIntegrations.mail.webhookSecret')}
                                className="sm:col-span-2"
                            >
                                <Input
                                    id={`${id}-webhookSecret`}
                                    type="password"
                                    value={webhookSecret}
                                    onChange={(e) => setWebhookSecret(e.target.value)}
                                    placeholder={
                                        editing?.has_webhook_secret
                                            ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                            : 'whsec-...'
                                    }
                                />
                            </SettingsField>
                        </div>

                        <SettingsField
                            id={`${id}-ssrfAllowlist`}
                            label={t('enterpriseIntegrations.confluence.ssrfAllowlist')}
                        >
                            <Textarea
                                id={`${id}-ssrfAllowlist`}
                                rows={2}
                                value={ssrfAllowlistText}
                                onChange={(e) => setSsrfAllowlistText(e.target.value)}
                                className="font-mono text-xs"
                            />
                        </SettingsField>

                        <SettingsField
                            id={`${id}-customCaPem`}
                            label={t('enterpriseIntegrations.confluence.customCaPem')}
                        >
                            <Textarea
                                id={`${id}-customCaPem`}
                                rows={2}
                                value={customCaPem}
                                onChange={(e) => setCustomCaPem(e.target.value)}
                                className="font-mono text-xs"
                            />
                        </SettingsField>

                        <FormSwitches>
                            <FormSwitch
                                label={t('enterpriseIntegrations.confluence.allowInsecureTls')}
                                checked={allowInsecureTls}
                                onCheckedChange={setAllowInsecureTls}
                            />
                            <FormSwitch label={t('common.enabled')} checked={isActive} onCheckedChange={setIsActive} />
                        </FormSwitches>

                        <FormActions onCancel={() => setFormOpen(false)}>
                            <Button type="submit" disabled={saving} data-testid="save-mail-ingest-btn">
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </FormActions>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('enterpriseIntegrations.mail.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('enterpriseIntegrations.mail.deleteDesc', { name: deleteTarget?.name ?? '' })}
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
