import { router } from '@inertiajs/react';
import { Check, Copy, KeyRound, Pencil, Plus, ShieldAlert, Trash2 } from 'lucide-react';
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
import { Checkbox } from '@/components/ui/checkbox';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { OauthAppDto, OauthCreatedAppResponse } from '@/types/integrations';

const OAUTH_SCOPES = [
    'read:user',
    'read:projects',
    'write:projects',
    'read:issues',
    'write:issues',
    'offline_access',
] as const;

type OAuthScopeKey = (typeof OAUTH_SCOPES)[number];

const SCOPE_TRANSLATION_KEY: Record<
    OAuthScopeKey,
    | 'integrations.oauth.scopes.read:user'
    | 'integrations.oauth.scopes.read:projects'
    | 'integrations.oauth.scopes.write:projects'
    | 'integrations.oauth.scopes.read:issues'
    | 'integrations.oauth.scopes.write:issues'
    | 'integrations.oauth.scopes.offline_access'
> = {
    'read:user': 'integrations.oauth.scopes.read:user',
    'read:projects': 'integrations.oauth.scopes.read:projects',
    'write:projects': 'integrations.oauth.scopes.write:projects',
    'read:issues': 'integrations.oauth.scopes.read:issues',
    'write:issues': 'integrations.oauth.scopes.write:issues',
    offline_access: 'integrations.oauth.scopes.offline_access',
};

export function OAuthAppsTab({ apps }: { apps: OauthAppDto[] }) {
    const { t } = useTranslation();

    const [formOpen, setFormOpen] = useState(false);
    const [editing, setEditing] = useState<OauthAppDto | null>(null);
    const [saving, setSaving] = useState(false);
    const [formError, setFormError] = useState<string | null>(null);

    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [redirectUrisText, setRedirectUrisText] = useState('https://app.example.com/callback');
    const [allowedScopes, setAllowedScopes] = useState<string[]>(['read:user', 'read:issues']);
    const [isConfidential, setIsConfidential] = useState(true);
    const [isActive, setIsActive] = useState(true);

    const [createdSecret, setCreatedSecret] = useState<{
        name: string;
        clientId: string;
        clientSecret: string;
    } | null>(null);
    const [copiedField, setCopiedField] = useState<'id' | 'secret' | null>(null);
    const [deleteTarget, setDeleteTarget] = useState<OauthAppDto | null>(null);

    const openCreate = () => {
        setEditing(null);
        setName('');
        setDescription('');
        setRedirectUrisText('https://app.example.com/callback');
        setAllowedScopes(['read:user', 'read:issues']);
        setIsConfidential(true);
        setIsActive(true);
        setFormError(null);
        setFormOpen(true);
    };

    const openEdit = (app: OauthAppDto) => {
        setEditing(app);
        setName(app.name);
        setDescription(app.description ?? '');
        setRedirectUrisText((app.redirect_uris ?? []).join('\n'));
        setAllowedScopes(app.allowed_scopes ?? ['read:user']);
        setIsConfidential(Boolean(app.is_confidential));
        setIsActive(Boolean(app.is_active));
        setFormError(null);
        setFormOpen(true);
    };

    const toggleScope = (scope: string) => {
        setAllowedScopes((prev) => (prev.includes(scope) ? prev.filter((s) => s !== scope) : [...prev, scope]));
    };

    const submitForm = async (e: React.FormEvent) => {
        e.preventDefault();
        setFormError(null);

        const redirectUris = redirectUrisText
            .split(/\r?\n/)
            .map((s) => s.trim())
            .filter(Boolean);

        if (redirectUris.length === 0) {
            setFormError(t('integrations.oauth.errRedirectUriRequired'));
            return;
        }
        if (allowedScopes.length === 0) {
            setFormError(t('integrations.oauth.errScopeRequired'));
            return;
        }

        const payload = {
            name: name.trim(),
            description: description.trim() || null,
            redirect_uris: redirectUris,
            allowed_scopes: allowedScopes,
            is_confidential: isConfidential,
            is_active: isActive,
        };

        if (editing) {
            setSaving(true);
            router.patch(`/admin/oauth-apps/${editing.id}`, payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => setFormOpen(false),
            });
            return;
        }

        setSaving(true);
        try {
            const res = await fetch('/admin/oauth-apps', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify(payload),
            });
            const data = (await res.json().catch(() => null)) as
                | (OauthCreatedAppResponse & { message?: string })
                | null;
            if (!res.ok) {
                setFormError(data?.message || t('errors.serverErrorTitle'));
                return;
            }
            const clientId = data?.client_id || data?.app?.client_id || '';
            const clientSecret = data?.client_secret || '';
            const appName = data?.app?.name || data?.name || name.trim();
            setFormOpen(false);
            if (clientSecret) {
                setCreatedSecret({ name: appName, clientId, clientSecret });
            } else {
                toast.success(appName);
            }
            router.reload({ only: ['oauthApps'] });
        } finally {
            setSaving(false);
        }
    };

    const toggleActive = (app: OauthAppDto) => {
        router.patch(`/admin/oauth-apps/${app.id}`, { is_active: !app.is_active }, { preserveScroll: true });
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/oauth-apps/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
        });
    };

    const copyValue = async (val: string, field: 'id' | 'secret') => {
        try {
            await navigator.clipboard.writeText(val);
            setCopiedField(field);
            setTimeout(() => setCopiedField((prev) => (prev === field ? null : prev)), 1800);
        } catch {
            // Clipboard unavailable
        }
    };

    return (
        <div className="space-y-4" data-testid="hub-oauth-panel">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-base font-semibold text-[var(--text-primary)]">
                        {t('integrations.oauth.title')}
                    </h2>
                    <p className="mt-0.5 text-xs text-[var(--text-muted)]">{t('integrations.oauth.subtitle')}</p>
                </div>
                <Button type="button" onClick={openCreate} data-testid="add-oauth-app-btn">
                    <Plus className="mr-1.5 h-4 w-4" />
                    {t('integrations.oauth.addApp')}
                </Button>
            </div>

            {apps.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('integrations.oauth.title')}
                    description={t('integrations.oauth.empty')}
                    actionLabel={t('integrations.oauth.addApp')}
                    onAction={openCreate}
                />
            ) : (
                <div className="space-y-3">
                    {apps.map((app) => (
                        <Card key={app.id} data-testid={`oauth-app-card-${app.id}`}>
                            <CardHeader className="pb-2">
                                <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                                    <div className="space-y-1 min-w-0">
                                        <CardTitle className="flex flex-wrap items-center gap-2 text-base">
                                            <KeyRound className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{app.name}</span>
                                            <Badge variant="outline" className="text-[10px]">
                                                {app.is_confidential
                                                    ? t('integrations.oauth.confidentialBadge')
                                                    : t('integrations.oauth.publicPkceBadge')}
                                            </Badge>
                                            <Badge
                                                variant={app.is_active ? 'success' : 'default'}
                                                className="text-[10px]"
                                            >
                                                {app.is_active ? t('common.enabled') : t('common.disabled')}
                                            </Badge>
                                        </CardTitle>
                                        {app.description && (
                                            <p className="text-xs text-[var(--text-muted)]">{app.description}</p>
                                        )}
                                        <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--text-muted)]">
                                            <span>{t('integrations.oauth.clientId')}:</span>
                                            <code className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-primary)]">
                                                {app.client_id}
                                            </code>
                                        </div>
                                    </div>

                                    <div className="flex items-center gap-2">
                                        <Switch
                                            checked={app.is_active}
                                            onCheckedChange={() => toggleActive(app)}
                                            aria-label={t('integrations.oauth.isActive')}
                                        />
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            aria-label={t('common.edit')}
                                            onClick={() => openEdit(app)}
                                        >
                                            <Pencil className="h-3.5 w-3.5" />
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            className="text-[var(--danger-fg)]"
                                            aria-label={t('common.delete')}
                                            onClick={() => setDeleteTarget(app)}
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                </div>
                            </CardHeader>
                            <CardContent className="space-y-2 border-t border-[var(--border-subtle)] pt-3 text-xs">
                                <div className="flex flex-wrap gap-1.5">
                                    {(app.allowed_scopes ?? []).map((sc) => (
                                        <Badge key={sc} variant="outline" className="font-mono text-[10px]">
                                            {sc}
                                        </Badge>
                                    ))}
                                </div>
                                <div className="text-[11px] text-[var(--text-muted)] font-mono">
                                    {(app.redirect_uris ?? []).join(' · ')}
                                </div>
                            </CardContent>
                        </Card>
                    ))}
                </div>
            )}

            {/* Create / Edit Dialog */}
            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editing ? t('integrations.oauth.editApp') : t('integrations.oauth.addApp')}
                            </DialogTitle>
                            <DialogDescription>{t('integrations.oauth.subtitle')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={(e) => void submitForm(e)} className="space-y-4">
                        <div className="space-y-1">
                            <Label className="text-xs">{t('integrations.oauth.name')}</Label>
                            <Input value={name} onChange={(e) => setName(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label className="text-xs">{t('integrations.oauth.description')}</Label>
                            <Input value={description} onChange={(e) => setDescription(e.target.value)} />
                        </div>
                        <div className="space-y-1">
                            <Label className="text-xs">{t('integrations.oauth.redirectUris')}</Label>
                            <Textarea
                                rows={3}
                                value={redirectUrisText}
                                onChange={(e) => setRedirectUrisText(e.target.value)}
                                className="font-mono text-xs"
                                required
                            />
                            <p className="text-[11px] text-[var(--text-muted)]">
                                {t('integrations.oauth.redirectUrisHint')}
                            </p>
                        </div>

                        <div className="space-y-2">
                            <Label className="text-xs">{t('integrations.oauth.allowedScopes')}</Label>
                            <div className="grid gap-2 rounded-md border border-[var(--border-subtle)] p-3">
                                {OAUTH_SCOPES.map((scope) => (
                                    <label key={scope} className="flex items-center gap-2 text-xs cursor-pointer">
                                        <Checkbox
                                            checked={allowedScopes.includes(scope)}
                                            onCheckedChange={() => toggleScope(scope)}
                                        />
                                        <span>{t(SCOPE_TRANSLATION_KEY[scope])}</span>
                                    </label>
                                ))}
                            </div>
                        </div>

                        <div className="grid gap-2 rounded-md border border-[var(--border-subtle)] p-3 sm:grid-cols-2">
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span>{t('integrations.oauth.isConfidential')}</span>
                                <Switch checked={isConfidential} onCheckedChange={setIsConfidential} />
                            </label>
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span>{t('integrations.oauth.isActive')}</span>
                                <Switch checked={isActive} onCheckedChange={setIsActive} />
                            </label>
                        </div>

                        {formError && <p className="text-xs text-[var(--danger-fg)]">{formError}</p>}

                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setFormOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={saving} data-testid="save-oauth-app-btn">
                                {t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* One-Time Client Secret Modal */}
            <Dialog open={Boolean(createdSecret)} onOpenChange={(open) => !open && setCreatedSecret(null)}>
                <DialogContent className="max-w-md" data-testid="oauth-secret-modal">
                    <DialogHeader>
                        <DialogTitle>{t('integrations.oauth.secretModalTitle')}</DialogTitle>
                        <DialogDescription>{t('integrations.oauth.secretModalDesc')}</DialogDescription>
                    </DialogHeader>
                    {createdSecret && (
                        <div className="space-y-3">
                            <div className="rounded-md border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] p-2.5 text-xs text-[var(--warning-fg)] flex items-start gap-2">
                                <ShieldAlert className="h-4 w-4 shrink-0 mt-0.5" />
                                <span>{t('integrations.oauth.secretModalWarning')}</span>
                            </div>

                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oauth.clientId')}</Label>
                                <div className="flex items-center gap-1.5">
                                    <Input
                                        readOnly
                                        value={createdSecret.clientId}
                                        className="font-mono text-xs"
                                        data-testid="oauth-created-client-id"
                                    />
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        onClick={() => void copyValue(createdSecret.clientId, 'id')}
                                    >
                                        {copiedField === 'id' ? (
                                            <Check className="h-3.5 w-3.5 text-[var(--success-fg)]" />
                                        ) : (
                                            <Copy className="h-3.5 w-3.5" />
                                        )}
                                    </Button>
                                </div>
                            </div>

                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oauth.clientSecretLabel')}</Label>
                                <div className="flex items-center gap-1.5">
                                    <Input
                                        readOnly
                                        value={createdSecret.clientSecret}
                                        className="font-mono text-xs"
                                        data-testid="oauth-created-client-secret"
                                    />
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        onClick={() => void copyValue(createdSecret.clientSecret, 'secret')}
                                    >
                                        {copiedField === 'secret' ? (
                                            <Check className="h-3.5 w-3.5 text-[var(--success-fg)]" />
                                        ) : (
                                            <Copy className="h-3.5 w-3.5" />
                                        )}
                                    </Button>
                                </div>
                            </div>

                            <div className="flex justify-end pt-2">
                                <Button type="button" onClick={() => setCreatedSecret(null)}>
                                    {t('common.close')}
                                </Button>
                            </div>
                        </div>
                    )}
                </DialogContent>
            </Dialog>

            {/* Delete Confirm */}
            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('integrations.oauth.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('integrations.oauth.deleteDesc', { name: deleteTarget?.name ?? '' })}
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
