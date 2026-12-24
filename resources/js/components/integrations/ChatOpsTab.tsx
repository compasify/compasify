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
import type { ChatConnectionDto, ChatPlatform } from '@/types/enterprise-integrations';
import { MessageSquare, Plus, Send } from 'lucide-react';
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
    FormSwitches,
} from '@/components/integrations/ConnectionParts';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { Input } from '@/components/ui/input';
import { EmptyState } from '@/components/empty/EmptyState';

export function ChatOpsTab({ connections }: { connections: ChatConnectionDto[] }) {
    const { t } = useTranslation();
    const id = useId();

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
        <div className="space-y-6" data-testid="hub-chatops-panel">
            {connections.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('enterpriseIntegrations.chatops.empty')}
                    description={t('integrations.connections.chatHint')}
                    actionLabel={t('enterpriseIntegrations.chatops.addConnection')}
                    onAction={openCreate}
                />
            ) : (
                <SettingsCard
                    title={t('integrations.connections.chat')}
                    count={connections.length}
                    action={
                        <Button
                            type="button"
                            size="sm"
                            className="max-sm:h-11"
                            onClick={openCreate}
                            data-testid="add-chat-connection-btn"
                        >
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('enterpriseIntegrations.chatops.addConnection')}
                        </Button>
                    }
                >
                    <SettingsRows>
                        {connections.map((conn) => (
                            <SettingsRow
                                key={conn.id}
                                data-testid={`chat-connection-card-${conn.id}`}
                                icon={MessageSquare}
                                title={conn.name}
                                meta={
                                    <span className="text-xs font-normal text-[var(--text-muted)]">
                                        {t(
                                            `enterpriseIntegrations.chatops.platforms.${(conn.platform === 'ms_teams' || conn.platform === 'mattermost' || conn.platform === 'discord' ? conn.platform : 'slack') as ChatPlatform}`,
                                        )}
                                    </span>
                                }
                                description={
                                    conn.api_base_url && <span className="font-mono">{conn.api_base_url}</span>
                                }
                                inactive={!conn.is_active}
                                actions={
                                    <ConnectionControls
                                        name={conn.name}
                                        active={Boolean(conn.is_active)}
                                        onEdit={() => openEdit(conn)}
                                        onDelete={() => setDeleteTarget(conn)}
                                    >
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            className="max-sm:h-11"
                                            onClick={() => setTestTarget(conn)}
                                            data-testid={`test-chat-btn-${conn.id}`}
                                        >
                                            <Send className="mr-1.5 h-3.5 w-3.5" />
                                            {t('enterpriseIntegrations.chatops.sendTestMessage')}
                                        </Button>
                                    </ConnectionControls>
                                }
                            >
                                <ConnectionDetails>
                                    <AddressLine
                                        label={t('enterpriseIntegrations.chatops.commandsEndpoint')}
                                        name={conn.name}
                                        value={
                                            conn.commands_url ?? `/webhooks/chat/${conn.platform}/${conn.id}/commands`
                                        }
                                    />
                                    <AddressLine
                                        label={t('enterpriseIntegrations.chatops.interactionsEndpoint')}
                                        name={conn.name}
                                        value={
                                            conn.interactions_url ??
                                            `/webhooks/chat/${conn.platform}/${conn.id}/interactions`
                                        }
                                    />
                                    <AddressLine
                                        label={t('enterpriseIntegrations.chatops.eventsEndpoint')}
                                        name={conn.name}
                                        value={conn.events_url ?? `/webhooks/chat/${conn.platform}/${conn.id}/events`}
                                    />
                                </ConnectionDetails>
                            </SettingsRow>
                        ))}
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
                                    ? t('enterpriseIntegrations.chatops.editConnection')
                                    : t('enterpriseIntegrations.chatops.addConnection')}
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
                            <SettingsField id={`${id}-platform`} label={t('enterpriseIntegrations.chatops.platform')}>
                                <Select value={platform} onValueChange={(v) => setPlatform(v as ChatPlatform)}>
                                    <SelectTrigger id={`${id}-platform`}>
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
                            </SettingsField>
                            <SettingsField id={`${id}-name`} label={t('enterpriseIntegrations.chatops.name')}>
                                <Input
                                    id={`${id}-name`}
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                    placeholder="Engineering Slack"
                                    required
                                />
                            </SettingsField>
                            <SettingsField
                                id={`${id}-webhookUrl`}
                                label={t('enterpriseIntegrations.chatops.webhookUrl')}
                                className="sm:col-span-2"
                            >
                                <Input
                                    id={`${id}-webhookUrl`}
                                    type="password"
                                    value={webhookUrl}
                                    onChange={(e) => setWebhookUrl(e.target.value)}
                                    placeholder={
                                        editing?.has_webhook_url
                                            ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                            : 'https://hooks.slack.com/services/...'
                                    }
                                />
                            </SettingsField>
                            <SettingsField
                                id={`${id}-apiBaseUrl`}
                                label={t('enterpriseIntegrations.chatops.apiBaseUrl')}
                            >
                                <Input
                                    id={`${id}-apiBaseUrl`}
                                    value={apiBaseUrl}
                                    onChange={(e) => setApiBaseUrl(e.target.value)}
                                    placeholder="https://mattermost.company.internal"
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-botToken`} label={t('enterpriseIntegrations.chatops.botToken')}>
                                <Input
                                    id={`${id}-botToken`}
                                    type="password"
                                    value={botToken}
                                    onChange={(e) => setBotToken(e.target.value)}
                                    placeholder={
                                        editing?.has_bot_token
                                            ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                            : 'xoxb-...'
                                    }
                                />
                            </SettingsField>
                            <SettingsField
                                id={`${id}-signingSecret`}
                                label={t('enterpriseIntegrations.chatops.signingSecret')}
                            >
                                <Input
                                    id={`${id}-signingSecret`}
                                    type="password"
                                    value={signingSecret}
                                    onChange={(e) => setSigningSecret(e.target.value)}
                                    placeholder={
                                        editing?.has_signing_secret
                                            ? t('enterpriseIntegrations.chatops.secretSavedHint')
                                            : '...'
                                    }
                                />
                            </SettingsField>
                            {platform === 'discord' && (
                                <SettingsField
                                    id={`${id}-publicKeyHex`}
                                    label={t('enterpriseIntegrations.chatops.publicKeyHex')}
                                >
                                    <Input
                                        id={`${id}-publicKeyHex`}
                                        value={publicKeyHex}
                                        onChange={(e) => setPublicKeyHex(e.target.value)}
                                        className="font-mono text-xs"
                                    />
                                </SettingsField>
                            )}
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
                            <Button type="submit" disabled={saving} data-testid="save-chat-connection-btn">
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </FormActions>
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
                        <SettingsField id={`${id}-channelId`} label={t('enterpriseIntegrations.chatops.channelId')}>
                            <Input
                                id={`${id}-channelId`}
                                value={testChannel}
                                onChange={(e) => setTestChannel(e.target.value)}
                                placeholder={t('enterpriseIntegrations.chatops.testChannelPlaceholder')}
                            />
                        </SettingsField>
                        <SettingsField
                            id={`${id}-chatMessageLabel`}
                            label={t('enterpriseIntegrations.automation.chatMessageLabel')}
                        >
                            <Textarea
                                id={`${id}-chatMessageLabel`}
                                rows={2}
                                value={testMessage}
                                onChange={(e) => setTestMessage(e.target.value)}
                            />
                        </SettingsField>
                        <FormActions onCancel={() => setTestTarget(null)}>
                            <Button type="submit" disabled={testing}>
                                {t('enterpriseIntegrations.chatops.sendTestMessage')}
                            </Button>
                        </FormActions>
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
