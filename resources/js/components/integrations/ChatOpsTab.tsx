import { router } from '@inertiajs/react';
import { MessageSquare, Pencil, Plus, Send, Trash2 } from 'lucide-react';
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
import type { ChatConnectionDto, ChatPlatform } from '@/types/enterprise-integrations';

export function ChatOpsTab({ connections }: { connections: ChatConnectionDto[] }) {
    const { t } = useTranslation();

    const [formOpen, setFormOpen] = useState(false);
    const [editing, setEditing] = useState<ChatConnectionDto | null>(null);
    const [saving, setSaving] = useState(false);

    const [platform, setPlatform] = useState<ChatPlatform>('slack');
    const [name, setName] = useState('');
    const [apiBaseUrl, setApiBaseUrl] = useState('');
    const [webhookUrl, setWebhookUrl] = useState('');
    const [botToken, setBotToken] = useState('');
    const [signingSecret, setSigningSecret] = useState('');
    const [publicKeyHex, setPublicKeyHex] = useState('');
    const [ssrfAllowlistText, setSsrfAllowlistText] = useState('');
    const [customCaPem, setCustomCaPem] = useState('');
    const [allowInsecureTls, setAllowInsecureTls] = useState(false);
    const [isActive, setIsActive] = useState(true);

    const [testTarget, setTestTarget] = useState<ChatConnectionDto | null>(null);
    const [testChannel, setTestChannel] = useState('#general');
    const [testMessage, setTestMessage] = useState('Hello from Compasify ChatOps!');
    const [testing, setTesting] = useState(false);
    const [deleteTarget, setDeleteTarget] = useState<ChatConnectionDto | null>(null);
    const [formError, setFormError] = useState<string | null>(null);

    const openCreate = () => {
        setEditing(null);
        setFormError(null);
        setPlatform('slack');
        setName('');
        setApiBaseUrl('');
        setWebhookUrl('');
        setBotToken('');
        setSigningSecret('');
        setPublicKeyHex('');
        setSsrfAllowlistText('');
        setCustomCaPem('');
        setAllowInsecureTls(false);
        setIsActive(true);
        setFormOpen(true);
    };

    const openEdit = (conn: ChatConnectionDto) => {
        setEditing(conn);
        setFormError(null);
        setPlatform((conn.platform as ChatPlatform) || 'slack');
        setName(conn.name);
        setApiBaseUrl(conn.api_base_url ?? '');
        setWebhookUrl('');
        setBotToken('');
        setSigningSecret('');
        setPublicKeyHex(conn.public_key_hex ?? '');
        setSsrfAllowlistText((conn.ssrf_allowlist ?? []).join('\n'));
        setCustomCaPem(conn.custom_ca_pem ?? '');
        setAllowInsecureTls(Boolean(conn.allow_insecure_tls));
        setIsActive(Boolean(conn.is_active));
        setFormOpen(true);
    };

    const submitForm = (e: React.FormEvent) => {
        e.preventDefault();
        const ssrfAllowlist = ssrfAllowlistText
            .split(/\r?\n|,/)
            .map((s) => s.trim())
            .filter(Boolean);

        const payload: Record<string, unknown> = {
            platform,
            name: name.trim(),
            api_base_url: apiBaseUrl.trim() || null,
            public_key_hex: publicKeyHex.trim() || null,
            ssrf_allowlist: ssrfAllowlist,
            custom_ca_pem: customCaPem.trim() || null,
            allow_insecure_tls: allowInsecureTls,
            is_active: isActive,
        };
        if (webhookUrl !== '') payload.webhook_url = webhookUrl.trim();
        if (botToken !== '') payload.bot_token = botToken.trim();
        if (signingSecret !== '') payload.signing_secret = signingSecret.trim();

        setSaving(true);
        setFormError(null);
        const onError = (errors: Record<string, string | undefined>) => {
            const first = Object.values(errors)[0];
            const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
            setFormError(msg);
            toast.error(msg);
        };
        if (editing) {
            router.patch(`/admin/chat-connections/${editing.id}`, payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setWebhookUrl('');
                    setBotToken('');
                    setSigningSecret('');
                    setFormOpen(false);
                },
                onError,
            });
        } else {
            router.post('/admin/chat-connections', payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setWebhookUrl('');
                    setBotToken('');
                    setSigningSecret('');
                    setFormOpen(false);
                },
                onError,
            });
        }
    };

    const sendTest = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!testTarget) return;
        setTesting(true);
        try {
            const res = await fetch(`/admin/chat-connections/${testTarget.id}/test-message`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    channel: testChannel.trim() || '#general',
                    message: testMessage.trim() || 'Hello from Compasify ChatOps!',
                }),
            });
            const data = (await res.json().catch(() => null)) as { ok?: boolean; message?: string } | null;
            if (res.ok && data?.ok !== false) {
                toast.success(data?.message || t('enterpriseIntegrations.chatops.testMessageSent'));
                setTestTarget(null);
            } else {
                toast.error(data?.message || t('enterpriseIntegrations.chatops.testMessageFailed'));
            }
        } catch {
            toast.error(t('enterpriseIntegrations.chatops.testMessageFailed'));
        } finally {
            setTesting(false);
        }
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/chat-connections/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
            onError: (errors) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
            },
        });
    };

    return (
        <div className="space-y-4" data-testid="hub-chatops-panel">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-base font-semibold text-[var(--text-primary)]">
                        {t('enterpriseIntegrations.chatops.title')}
                    </h2>
                    <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                        {t('enterpriseIntegrations.chatops.subtitle')}
                    </p>
                </div>
                <Button type="button" onClick={openCreate} data-testid="add-chat-connection-btn">
                    <Plus className="mr-1.5 h-4 w-4" />
                    {t('enterpriseIntegrations.chatops.addConnection')}
                </Button>
            </div>

            {connections.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('enterpriseIntegrations.chatops.title')}
                    description={t('enterpriseIntegrations.chatops.empty')}
                    actionLabel={t('enterpriseIntegrations.chatops.addConnection')}
                    onAction={openCreate}
                />
            ) : (
                <div className="space-y-3">
                    {connections.map((conn) => (
                        <Card key={conn.id} data-testid={`chat-connection-card-${conn.id}`}>
                            <CardHeader className="pb-2">
                                <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                                    <div className="space-y-1">
                                        <CardTitle className="flex flex-wrap items-center gap-2 text-base">
                                            <MessageSquare className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{conn.name}</span>
                                            <Badge variant="outline" className="text-[10px]">
                                                {t(
                                                    `enterpriseIntegrations.chatops.platforms.${(conn.platform === 'ms_teams' || conn.platform === 'mattermost' || conn.platform === 'discord' ? conn.platform : 'slack') as ChatPlatform}`,
                                                )}
                                            </Badge>
                                            <Badge
                                                variant={conn.is_active ? 'success' : 'default'}
                                                className="text-[10px]"
                                            >
                                                {conn.is_active ? t('common.enabled') : t('common.disabled')}
                                            </Badge>
                                        </CardTitle>
                                        {conn.api_base_url && (
                                            <p className="font-mono text-xs text-[var(--text-muted)]">
                                                {conn.api_base_url}
                                            </p>
                                        )}
                                    </div>
                                    <div className="flex flex-wrap items-center gap-2">
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => setTestTarget(conn)}
                                            data-testid={`test-chat-btn-${conn.id}`}
                                        >
                                            <Send className="mr-1 h-3.5 w-3.5" />
                                            {t('enterpriseIntegrations.chatops.sendTestMessage')}
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            aria-label={t('common.edit')}
                                            onClick={() => openEdit(conn)}
                                        >
                                            <Pencil className="h-3.5 w-3.5" />
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            className="text-[var(--danger-fg)]"
                                            aria-label={t('common.delete')}
                                            onClick={() => setDeleteTarget(conn)}
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                </div>
                            </CardHeader>
                            <CardContent className="border-t border-[var(--border-subtle)] pt-3 text-[11px] text-[var(--text-muted)] space-y-1">
                                <div>
                                    <span className="font-semibold">
                                        {t('enterpriseIntegrations.chatops.commandsEndpoint')}:
                                    </span>{' '}
                                    <code className="font-mono">
                                        {conn.commands_url ?? `/webhooks/chat/${conn.platform}/${conn.id}/commands`}
                                    </code>
                                </div>
                                <div>
                                    <span className="font-semibold">
                                        {t('enterpriseIntegrations.chatops.interactionsEndpoint')}:
                                    </span>{' '}
                                    <code className="font-mono">
                                        {conn.interactions_url ??
                                            `/webhooks/chat/${conn.platform}/${conn.id}/interactions`}
                                    </code>
                                </div>
                                <div>
                                    <span className="font-semibold">
                                        {t('enterpriseIntegrations.chatops.eventsEndpoint')}:
                                    </span>{' '}
                                    <code className="font-mono">
                                        {conn.events_url ?? `/webhooks/chat/${conn.platform}/${conn.id}/events`}
                                    </code>
                                </div>
                            </CardContent>
                        </Card>
                    ))}
                </div>
            )}

            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent
                    className="max-w-xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editing
                                    ? t('enterpriseIntegrations.chatops.editConnection')
                                    : t('enterpriseIntegrations.chatops.addConnection')}
                            </DialogTitle>
                            <DialogDescription>{t('enterpriseIntegrations.chatops.subtitle')}</DialogDescription>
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
                                <Label>{t('enterpriseIntegrations.chatops.platform')}</Label>
                                <Select value={platform} onValueChange={(v) => setPlatform(v as ChatPlatform)}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="slack">
                                            {t('enterpriseIntegrations.chatops.platforms.slack')}
                                        </SelectItem>
                                        <SelectItem value="ms_teams">
                                            {t('enterpriseIntegrations.chatops.platforms.ms_teams')}
                                        </SelectItem>
                                        <SelectItem value="mattermost">
                                            {t('enterpriseIntegrations.chatops.platforms.mattermost')}
                                        </SelectItem>
                                        <SelectItem value="discord">
                                            {t('enterpriseIntegrations.chatops.platforms.discord')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.chatops.name')}</Label>
                                <Input
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                    placeholder="Engineering Slack"
                                    required
                                />
                            </div>
                            <div className="space-y-1 sm:col-span-2">
                                <Label>{t('enterpriseIntegrations.chatops.webhookUrl')}</Label>
                                <Input
                                    type="password"
                                    value={webhookUrl}
                                    onChange={(e) => setWebhookUrl(e.target.value)}
                                    placeholder={
                                        editing?.has_webhook_url
                                            ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                            : 'https://hooks.slack.com/services/...'
                                    }
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.chatops.apiBaseUrl')}</Label>
                                <Input
                                    value={apiBaseUrl}
                                    onChange={(e) => setApiBaseUrl(e.target.value)}
                                    placeholder="https://mattermost.company.internal"
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.chatops.botToken')}</Label>
                                <Input
                                    type="password"
                                    value={botToken}
                                    onChange={(e) => setBotToken(e.target.value)}
                                    placeholder={
                                        editing?.has_bot_token
                                            ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                            : 'xoxb-...'
                                    }
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.chatops.signingSecret')}</Label>
                                <Input
                                    type="password"
                                    value={signingSecret}
                                    onChange={(e) => setSigningSecret(e.target.value)}
                                    placeholder={
                                        editing?.has_signing_secret
                                            ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                            : '...'
                                    }
                                />
                            </div>
                            {platform === 'discord' && (
                                <div className="space-y-1">
                                    <Label>{t('enterpriseIntegrations.chatops.publicKeyHex')}</Label>
                                    <Input
                                        value={publicKeyHex}
                                        onChange={(e) => setPublicKeyHex(e.target.value)}
                                        className="font-mono text-xs"
                                    />
                                </div>
                            )}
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
                            <Button type="submit" disabled={saving} data-testid="save-chat-connection-btn">
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={Boolean(testTarget)} onOpenChange={(o) => !o && setTestTarget(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>
                            {t('enterpriseIntegrations.chatops.sendTestMessage')}: {testTarget?.name}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void sendTest(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.chatops.channelId')}</Label>
                            <Input
                                value={testChannel}
                                onChange={(e) => setTestChannel(e.target.value)}
                                placeholder={t('enterpriseIntegrations.chatops.testChannelPlaceholder')}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.automation.chatMessageLabel')}</Label>
                            <Textarea rows={2} value={testMessage} onChange={(e) => setTestMessage(e.target.value)} />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setTestTarget(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={testing}>
                                {t('enterpriseIntegrations.chatops.sendTestMessage')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('enterpriseIntegrations.chatops.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('enterpriseIntegrations.chatops.deleteDesc', { name: deleteTarget?.name ?? '' })}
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
