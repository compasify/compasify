import { router } from '@inertiajs/react';
import { Check, CheckCircle2, Copy, Mail, Pencil, Play, Plus, RefreshCw, Trash2, XCircle } from 'lucide-react';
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
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type {
    ImapConnectionReportDto,
    MailIngestConfigDto,
    MailIngestMode,
    MailTlsMode,
} from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';

export function MailIngestTab({ configs, projects }: { configs: MailIngestConfigDto[]; projects: Project[] }) {
    const { t } = useTranslation();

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
    const [copiedId, setCopiedId] = useState<number | null>(null);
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

    const copyWebhookUrl = async (cfg: MailIngestConfigDto) => {
        try {
            await navigator.clipboard.writeText(cfg.webhook_url);
            setCopiedId(cfg.id);
            setTimeout(() => setCopiedId((p) => (p === cfg.id ? null : p)), 2000);
        } catch {
            // Clipboard unavailable
        }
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
        <div className="space-y-4" data-testid="hub-mail-panel">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-base font-semibold text-[var(--text-primary)]">
                        {t('enterpriseIntegrations.mail.title')}
                    </h2>
                    <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                        {t('enterpriseIntegrations.mail.subtitle')}
                    </p>
                </div>
                <Button
                    type="button"
                    onClick={openCreate}
                    disabled={projects.length === 0}
                    data-testid="add-mail-ingest-btn"
                >
                    <Plus className="mr-1.5 h-4 w-4" />
                    {t('enterpriseIntegrations.mail.addConfig')}
                </Button>
            </div>

            {configs.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('enterpriseIntegrations.mail.title')}
                    description={t('enterpriseIntegrations.mail.empty')}
                    actionLabel={projects.length > 0 ? t('enterpriseIntegrations.mail.addConfig') : undefined}
                    onAction={projects.length > 0 ? openCreate : undefined}
                />
            ) : (
                <div className="space-y-3">
                    {configs.map((cfg) => {
                        const report = reports[cfg.id];
                        const busy = busyId === cfg.id;
                        return (
                            <Card key={cfg.id} data-testid={`mail-ingest-card-${cfg.id}`}>
                                <CardHeader className="pb-2">
                                    <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                                        <div className="space-y-1">
                                            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
                                                <Mail className="h-4 w-4 text-[var(--accent-fg)]" />
                                                <span>{cfg.name}</span>
                                                <Badge variant="outline" className="text-[10px] uppercase">
                                                    {cfg.mode}
                                                </Badge>
                                                {cfg.project_key && (
                                                    <Badge variant="primary" className="font-mono text-[10px]">
                                                        {cfg.project_key}
                                                    </Badge>
                                                )}
                                                <Badge
                                                    variant={cfg.is_active ? 'success' : 'default'}
                                                    className="text-[10px]"
                                                >
                                                    {cfg.is_active ? t('common.enabled') : t('common.disabled')}
                                                </Badge>
                                            </CardTitle>
                                            <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--text-muted)]">
                                                <span className="font-mono">{cfg.ingest_address}</span>
                                                {cfg.imap_host && (
                                                    <>
                                                        <span>·</span>
                                                        <span className="font-mono">
                                                            {cfg.imap_host}:{cfg.imap_port} ({cfg.imap_tls_mode})
                                                        </span>
                                                    </>
                                                )}
                                            </div>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('enterpriseIntegrations.mail.lastPolled')}:{' '}
                                                {cfg.last_polled_at
                                                    ? new Date(cfg.last_polled_at).toLocaleString()
                                                    : t('enterpriseIntegrations.mail.neverPolled')}
                                                {cfg.last_poll_status ? ` (${cfg.last_poll_status})` : ''}
                                            </p>
                                        </div>

                                        <div className="flex flex-wrap items-center gap-2">
                                            {(cfg.mode === 'imap' || cfg.mode === 'both') && (
                                                <>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        disabled={busy}
                                                        onClick={() => void testImap(cfg)}
                                                        data-testid={`test-mail-btn-${cfg.id}`}
                                                    >
                                                        <Play className="mr-1 h-3.5 w-3.5" />
                                                        {t('enterpriseIntegrations.mail.testConnection')}
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        disabled={busy}
                                                        onClick={() => void pollNow(cfg)}
                                                        data-testid={`poll-mail-btn-${cfg.id}`}
                                                    >
                                                        <RefreshCw className="mr-1 h-3.5 w-3.5" />
                                                        {t('enterpriseIntegrations.mail.pollNow')}
                                                    </Button>
                                                </>
                                            )}
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                aria-label={t('common.edit')}
                                                onClick={() => openEdit(cfg)}
                                            >
                                                <Pencil className="h-3.5 w-3.5" />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="text-[var(--danger-fg)]"
                                                aria-label={t('common.delete')}
                                                onClick={() => setDeleteTarget(cfg)}
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    </div>
                                </CardHeader>

                                <CardContent className="space-y-2 border-t border-[var(--border-subtle)] pt-3 text-xs">
                                    <div className="flex flex-wrap items-center gap-2 text-[var(--text-muted)]">
                                        <span className="font-medium">
                                            {t('enterpriseIntegrations.mail.webhookUrl')}:
                                        </span>
                                        <code className="rounded bg-[var(--bg-subtle)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-primary)]">
                                            {cfg.webhook_url}
                                        </code>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            className="h-6 px-2"
                                            onClick={() => void copyWebhookUrl(cfg)}
                                        >
                                            {copiedId === cfg.id ? (
                                                <Check className="h-3.5 w-3.5 text-[var(--success-fg)]" />
                                            ) : (
                                                <Copy className="h-3.5 w-3.5" />
                                            )}
                                        </Button>
                                    </div>

                                    {cfg.last_poll_error && (
                                        <p className="text-[11px] text-[var(--danger-fg)]">{cfg.last_poll_error}</p>
                                    )}

                                    {report && (
                                        <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-2.5 flex items-center justify-between">
                                            <span className="flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                                                {report.reachable && report.authenticated ? (
                                                    <CheckCircle2 className="h-4 w-4 text-[var(--success-fg)]" />
                                                ) : (
                                                    <XCircle className="h-4 w-4 text-[var(--danger-fg)]" />
                                                )}
                                                <span>{report.message}</span>
                                            </span>
                                            <span className="font-mono text-[var(--text-muted)]">
                                                {report.mailbox ? `${report.mailbox} · ` : ''}
                                                {report.latency_ms}ms
                                            </span>
                                        </div>
                                    )}
                                </CardContent>
                            </Card>
                        );
                    })}
                </div>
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
                            <DialogDescription>{t('enterpriseIntegrations.mail.subtitle')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={submitForm} className="space-y-4">
                        {formError && (
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {formError}
                            </div>
                        )}
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.mail.projectLabel')}</Label>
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
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.mail.mode')}</Label>
                                <Select value={mode} onValueChange={(v) => setMode(v as MailIngestMode)}>
                                    <SelectTrigger>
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
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.mail.name')}</Label>
                                <Input value={name} onChange={(e) => setName(e.target.value)} required />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.mail.ingestAddress')}</Label>
                                <Input
                                    type="email"
                                    value={ingestAddress}
                                    onChange={(e) => setIngestAddress(e.target.value)}
                                    placeholder="support@company.com"
                                    required
                                />
                            </div>

                            {(mode === 'imap' || mode === 'both') && (
                                <>
                                    <div className="space-y-1">
                                        <Label>{t('enterpriseIntegrations.mail.imapHost')}</Label>
                                        <Input
                                            value={imapHost}
                                            onChange={(e) => setImapHost(e.target.value)}
                                            placeholder="imap.company.com"
                                        />
                                    </div>
                                    <div className="grid grid-cols-2 gap-2">
                                        <div className="space-y-1">
                                            <Label>{t('enterpriseIntegrations.mail.imapPort')}</Label>
                                            <Input
                                                type="number"
                                                value={imapPort}
                                                onChange={(e) => setImapPort(e.target.value)}
                                            />
                                        </div>
                                        <div className="space-y-1">
                                            <Label>{t('enterpriseIntegrations.mail.imapTlsMode')}</Label>
                                            <Select
                                                value={imapTlsMode}
                                                onValueChange={(v) => setImapTlsMode(v as MailTlsMode)}
                                            >
                                                <SelectTrigger>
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
                                        </div>
                                    </div>
                                    <div className="space-y-1">
                                        <Label>{t('enterpriseIntegrations.mail.imapUsername')}</Label>
                                        <Input value={imapUsername} onChange={(e) => setImapUsername(e.target.value)} />
                                    </div>
                                    <div className="space-y-1">
                                        <Label>{t('enterpriseIntegrations.mail.imapPassword')}</Label>
                                        <Input
                                            type="password"
                                            value={imapPassword}
                                            onChange={(e) => setImapPassword(e.target.value)}
                                            placeholder={
                                                editing?.has_imap_password
                                                    ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                                    : '••••••••'
                                            }
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label>{t('enterpriseIntegrations.mail.imapMailbox')}</Label>
                                        <Input value={imapMailbox} onChange={(e) => setImapMailbox(e.target.value)} />
                                    </div>
                                    <div className="space-y-1">
                                        <Label>{t('enterpriseIntegrations.mail.pollCron')}</Label>
                                        <Input
                                            value={pollCron}
                                            onChange={(e) => setPollCron(e.target.value)}
                                            className="font-mono text-xs"
                                        />
                                    </div>
                                </>
                            )}

                            <div className="space-y-1 sm:col-span-2">
                                <Label>{t('enterpriseIntegrations.mail.webhookSecret')}</Label>
                                <Input
                                    type="password"
                                    value={webhookSecret}
                                    onChange={(e) => setWebhookSecret(e.target.value)}
                                    placeholder={
                                        editing?.has_webhook_secret
                                            ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                            : 'whsec-...'
                                    }
                                />
                            </div>
                        </div>

                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.confluence.ssrfAllowlist')}</Label>
                            <Textarea
                                rows={2}
                                value={ssrfAllowlistText}
                                onChange={(e) => setSsrfAllowlistText(e.target.value)}
                                className="font-mono text-xs"
                            />
                        </div>

                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.confluence.customCaPem')}</Label>
                            <Textarea
                                rows={2}
                                value={customCaPem}
                                onChange={(e) => setCustomCaPem(e.target.value)}
                                className="font-mono text-xs"
                            />
                        </div>

                        <div className="flex flex-wrap items-center gap-6">
                            <label className="flex items-center gap-2 text-xs text-[var(--text-primary)]">
                                <Switch checked={allowInsecureTls} onCheckedChange={setAllowInsecureTls} />
                                <span>{t('enterpriseIntegrations.confluence.allowInsecureTls')}</span>
                            </label>
                            <label className="flex items-center gap-2 text-xs text-[var(--text-primary)]">
                                <Switch checked={isActive} onCheckedChange={setIsActive} />
                                <span>{t('common.enabled')}</span>
                            </label>
                        </div>

                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setFormOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={saving} data-testid="save-mail-ingest-btn">
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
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
