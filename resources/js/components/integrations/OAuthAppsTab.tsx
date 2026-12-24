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
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { OauthAppDto, OauthCreatedAppResponse } from '@/types/integrations';
import { Check, Copy, KeyRound, Plus, ShieldAlert } from 'lucide-react';
import {
    SettingsCard,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import {
    AddressLine,
    ConnectionDetails,
    DeleteButton,
    EditButton,
    FormActions,
    FormSwitch,
    FormSwitches,
} from '@/components/integrations/ConnectionParts';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { Input } from '@/components/ui/input';
import { EmptyState } from '@/components/empty/EmptyState';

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
    const id = useId();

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
        <div className="space-y-6" data-testid="hub-oauth-panel">
            {apps.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('integrations.oauth.empty')}
                    description={t('integrations.connections.oauthHint')}
                    actionLabel={t('integrations.oauth.addApp')}
                    onAction={openCreate}
                />
            ) : (
                <SettingsCard
                    title={t('integrations.connections.oauthApps')}
                    count={apps.length}
                    action={
                        <Button
                            type="button"
                            size="sm"
                            className="max-sm:h-11"
                            onClick={openCreate}
                            data-testid="add-oauth-app-btn"
                        >
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('integrations.oauth.addApp')}
                        </Button>
                    }
                >
                    <SettingsRows>
                        {apps.map((app) => (
                            <SettingsRow
                                key={app.id}
                                data-testid={`oauth-app-card-${app.id}`}
                                icon={KeyRound}
                                title={app.name}
                                meta={
                                    <span className="text-xs font-normal text-[var(--text-muted)]">
                                        {app.is_confidential
                                            ? t('integrations.oauth.confidentialBadge')
                                            : t('integrations.oauth.publicPkceBadge')}
                                    </span>
                                }
                                description={app.description}
                                inactive={!app.is_active}
                                actions={
                                    <>
                                        <span className="flex items-center max-sm:min-h-11">
                                            <Switch
                                                checked={app.is_active}
                                                onCheckedChange={() => toggleActive(app)}
                                                aria-label={`${t('integrations.oauth.isActive')}: ${app.name}`}
                                            />
                                        </span>
                                        <EditButton name={app.name} onClick={() => openEdit(app)} />
                                        <DeleteButton name={app.name} onClick={() => setDeleteTarget(app)} />
                                    </>
                                }
                            >
                                <ConnectionDetails>
                                    <AddressLine
                                        label={t('integrations.oauth.clientId')}
                                        name={app.name}
                                        value={app.client_id}
                                    />
                                    {(app.redirect_uris ?? []).map((uri) => (
                                        <p key={uri} className="font-mono text-[11px] break-all">
                                            {uri}
                                        </p>
                                    ))}
                                    {(app.allowed_scopes ?? []).length > 0 && (
                                        <p>
                                            {t('integrations.oauth.allowedScopes')}:{' '}
                                            <span className="font-mono text-[11px] text-[var(--text-secondary)]">
                                                {(app.allowed_scopes ?? []).join(', ')}
                                            </span>
                                        </p>
                                    )}
                                </ConnectionDetails>
                            </SettingsRow>
                        ))}
                    </SettingsRows>
                </SettingsCard>
            )}
            {/* Create / Edit Dialog */}
            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editing ? t('integrations.oauth.editApp') : t('integrations.oauth.addApp')}
                            </DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={(e) => void submitForm(e)} className="space-y-4">
                        <SettingsField id={`${id}-name`} label={t('integrations.oauth.name')}>
                            <Input id={`${id}-name`} value={name} onChange={(e) => setName(e.target.value)} required />
                        </SettingsField>
                        <SettingsField id={`${id}-description`} label={t('integrations.oauth.description')}>
                            <Input
                                id={`${id}-description`}
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                            />
                        </SettingsField>
                        <SettingsField
                            id={`${id}-redirectUris`}
                            label={t('integrations.oauth.redirectUris')}
                            hint={t('integrations.oauth.redirectUrisHint')}
                        >
                            <Textarea
                                id={`${id}-redirectUris`}
                                rows={3}
                                value={redirectUrisText}
                                onChange={(e) => setRedirectUrisText(e.target.value)}
                                className="font-mono text-xs"
                                required
                            />
                        </SettingsField>

                        <fieldset>
                            <legend className="mb-1.5 text-xs font-semibold tracking-wide text-[var(--text-secondary)]">
                                {t('integrations.oauth.allowedScopes')}
                            </legend>
                            <div className="grid gap-x-4 gap-y-1 sm:grid-cols-2">
                                {OAUTH_SCOPES.map((scope) => (
                                    <label
                                        key={scope}
                                        className="flex cursor-pointer items-center gap-2 py-1 text-sm max-sm:min-h-11"
                                    >
                                        <Checkbox
                                            checked={allowedScopes.includes(scope)}
                                            onCheckedChange={() => toggleScope(scope)}
                                        />
                                        <span>{t(SCOPE_TRANSLATION_KEY[scope])}</span>
                                    </label>
                                ))}
                            </div>
                        </fieldset>

                        <FormSwitches>
                            <FormSwitch
                                label={t('integrations.oauth.isConfidential')}
                                checked={isConfidential}
                                onCheckedChange={setIsConfidential}
                            />
                            <FormSwitch
                                label={t('integrations.oauth.isActive')}
                                checked={isActive}
                                onCheckedChange={setIsActive}
                            />
                        </FormSwitches>

                        {formError && (
                            <SettingsNote role="alert" tone="danger">
                                {formError}
                            </SettingsNote>
                        )}

                        <FormActions onCancel={() => setFormOpen(false)}>
                            <Button type="submit" disabled={saving} data-testid="save-oauth-app-btn">
                                {t('common.save')}
                            </Button>
                        </FormActions>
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
                            <SettingsNote icon={ShieldAlert} tone="warning">
                                {t('integrations.oauth.secretModalWarning')}
                            </SettingsNote>

                            <SettingsField id={`${id}-clientId`} label={t('integrations.oauth.clientId')}>
                                <div className="flex items-center gap-1.5">
                                    <Input
                                        id={`${id}-clientId`}
                                        readOnly
                                        value={createdSecret.clientId}
                                        className="font-mono text-xs"
                                        data-testid="oauth-created-client-id"
                                    />
                                    <Button
                                        className="max-sm:h-11"
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        aria-label={`${t('common.copy')} ${t('integrations.oauth.clientId')}`}
                                        onClick={() => void copyValue(createdSecret.clientId, 'id')}
                                    >
                                        {copiedField === 'id' ? (
                                            <Check className="h-3.5 w-3.5 text-[var(--success-fg)]" />
                                        ) : (
                                            <Copy className="h-3.5 w-3.5" />
                                        )}
                                    </Button>
                                </div>
                            </SettingsField>

                            <SettingsField
                                id={`${id}-clientSecretLabel`}
                                label={t('integrations.oauth.clientSecretLabel')}
                            >
                                <div className="flex items-center gap-1.5">
                                    <Input
                                        id={`${id}-clientSecretLabel`}
                                        readOnly
                                        value={createdSecret.clientSecret}
                                        className="font-mono text-xs"
                                        data-testid="oauth-created-client-secret"
                                    />
                                    <Button
                                        className="max-sm:h-11"
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        aria-label={`${t('common.copy')} ${t('integrations.oauth.clientSecretLabel')}`}
                                        onClick={() => void copyValue(createdSecret.clientSecret, 'secret')}
                                    >
                                        {copiedField === 'secret' ? (
                                            <Check className="h-3.5 w-3.5 text-[var(--success-fg)]" />
                                        ) : (
                                            <Copy className="h-3.5 w-3.5" />
                                        )}
                                    </Button>
                                </div>
                            </SettingsField>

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
