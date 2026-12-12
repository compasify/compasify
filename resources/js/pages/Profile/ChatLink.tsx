import { Head, router } from '@inertiajs/react';
import { CheckCircle2, Link2, MessageSquare, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { ChatConnectionDto, ChatUserLinkDto } from '@/types/enterprise-integrations';

interface PendingChatLink {
    token: string;
    connection_id: number;
    connection_name: string;
    platform: string;
    external_workspace_id: string;
    external_user_id: string;
}

export default function ProfileChatLink({
    chatConnections = [],
    chatUserLinks = [],
    pendingLink = null,
    canManualLink = false,
}: {
    chatConnections?: ChatConnectionDto[];
    chatUserLinks?: ChatUserLinkDto[];
    pendingLink?: PendingChatLink | null;
    canManualLink?: boolean;
}) {
    const { t } = useTranslation();
    const [submitting, setSubmitting] = useState(false);

    const [connectionId, setConnectionId] = useState(chatConnections[0]?.id ? String(chatConnections[0].id) : '');
    const [externalWorkspaceId, setExternalWorkspaceId] = useState('');
    const [externalUserId, setExternalUserId] = useState('');

    const showInertiaError = (errors: Record<string, string | undefined>) => {
        const first = Object.values(errors)[0];
        toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
    };

    const confirmPending = () => {
        if (!pendingLink) return;
        setSubmitting(true);
        router.post(
            '/profile/chat-link',
            { token: pendingLink.token },
            {
                preserveScroll: true,
                onFinish: () => setSubmitting(false),
                onError: showInertiaError,
            },
        );
    };

    const submitManual = (e: React.FormEvent) => {
        e.preventDefault();
        if (!connectionId || !externalUserId.trim()) return;
        setSubmitting(true);
        router.post(
            '/profile/chat-link',
            {
                chat_connection_id: Number(connectionId),
                external_workspace_id: externalWorkspaceId.trim(),
                external_user_id: externalUserId.trim(),
            },
            {
                preserveScroll: true,
                onFinish: () => setSubmitting(false),
                onSuccess: () => {
                    setExternalUserId('');
                    setExternalWorkspaceId('');
                },
                onError: showInertiaError,
            },
        );
    };

    return (
        <AppShell>
            <Head title={t('enterpriseIntegrations.chatops.chatLinkTitle')} />
            <div className="mx-auto max-w-3xl space-y-6" data-testid="profile-chat-link-page">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                        <MessageSquare className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('enterpriseIntegrations.chatops.chatLinkTitle')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">
                        {t('enterpriseIntegrations.chatops.chatLinkSubtitle')}
                    </p>
                </div>

                {pendingLink && (
                    <Card className="border-[var(--accent-primary)]" data-testid="pending-chat-link-card">
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Link2 className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{pendingLink.connection_name}</span>
                                <Badge variant="outline" className="uppercase text-[10px]">
                                    {pendingLink.platform}
                                </Badge>
                            </CardTitle>
                            <CardDescription className="font-mono text-xs">
                                {pendingLink.external_workspace_id ? `${pendingLink.external_workspace_id} / ` : ''}
                                {pendingLink.external_user_id}
                            </CardDescription>
                        </CardHeader>
                        <CardContent>
                            <Button
                                type="button"
                                disabled={submitting}
                                onClick={confirmPending}
                                data-testid="confirm-chat-link-btn"
                            >
                                <CheckCircle2 className="mr-1.5 h-4 w-4" />
                                {t('enterpriseIntegrations.chatops.confirmLinkButton')}
                            </Button>
                        </CardContent>
                    </Card>
                )}

                {canManualLink && chatConnections.length > 0 && !pendingLink && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">
                                {t('enterpriseIntegrations.chatops.confirmLinkButton')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={submitManual} className="grid gap-3 sm:grid-cols-4">
                                <div className="space-y-1">
                                    <Label className="text-xs">
                                        {t('enterpriseIntegrations.chatops.connectionLabel')}
                                    </Label>
                                    <Select value={connectionId} onValueChange={setConnectionId}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {chatConnections.map((c) => (
                                                <SelectItem key={c.id} value={String(c.id)}>
                                                    {c.name} ({c.platform})
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('enterpriseIntegrations.chatops.workspaceId')}</Label>
                                    <Input
                                        value={externalWorkspaceId}
                                        onChange={(e) => setExternalWorkspaceId(e.target.value)}
                                        placeholder="T012345"
                                    />
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">
                                        {t('enterpriseIntegrations.chatops.externalUserId')}
                                    </Label>
                                    <Input
                                        value={externalUserId}
                                        onChange={(e) => setExternalUserId(e.target.value)}
                                        placeholder="U012345"
                                        required
                                    />
                                </div>
                                <div className="flex items-end">
                                    <Button type="submit" disabled={submitting} className="w-full">
                                        {t('enterpriseIntegrations.chatops.confirmLinkButton')}
                                    </Button>
                                </div>
                            </form>
                        </CardContent>
                    </Card>
                )}

                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">
                            {t('enterpriseIntegrations.chatops.chatLinkTitle')} ({chatUserLinks.length})
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        {chatUserLinks.length === 0 ? (
                            <EmptyState
                                variant="generic"
                                title={t('enterpriseIntegrations.chatops.chatLinkTitle')}
                                description={t('enterpriseIntegrations.chatops.noUserLinks')}
                            />
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)] text-xs">
                                {chatUserLinks.map((lnk) => (
                                    <div key={lnk.id} className="flex items-center justify-between gap-3 py-2.5">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <Badge variant="outline" className="uppercase text-[10px]">
                                                {lnk.provider}
                                            </Badge>
                                            <span className="font-mono font-semibold text-[var(--text-primary)]">
                                                {lnk.external_user_id}
                                            </span>
                                            {lnk.external_workspace_id && (
                                                <span className="font-mono text-[var(--text-muted)]">
                                                    ({lnk.external_workspace_id})
                                                </span>
                                            )}
                                            <Badge variant="success" className="text-[10px]">
                                                {t('common.verified')}
                                            </Badge>
                                        </div>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            className="text-[var(--danger-fg)]"
                                            onClick={() =>
                                                router.delete(`/profile/chat-link/${lnk.id}`, {
                                                    preserveScroll: true,
                                                    onError: showInertiaError,
                                                })
                                            }
                                        >
                                            <Trash2 className="mr-1 h-3.5 w-3.5" />
                                            {t('enterpriseIntegrations.chatops.unlinkAccount')}
                                        </Button>
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            </div>
        </AppShell>
    );
}
