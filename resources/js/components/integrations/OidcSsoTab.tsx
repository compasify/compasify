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
import type { OidcDiscoveryReport, OidcPreset, OidcProviderDto } from '@/types/integrations';
import { Globe, Play, Plus } from 'lucide-react';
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
} from '@/components/integrations/ConnectionParts';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { Input } from '@/components/ui/input';
import { EmptyState } from '@/components/empty/EmptyState';
import { slugify } from '@/lib/utils';

const PRESET_TEMPLATES: Record<
    OidcPreset,
    { issuerHint: string; discoveryHint: string; scopes: string; groupClaim: string }
> = {
    generic: {
        issuerHint: 'https://idp.example.com',
        discoveryHint: 'https://idp.example.com/.well-known/openid-configuration',
        scopes: 'openid, profile, email, groups',
        groupClaim: 'groups',
    },
    keycloak: {
        issuerHint: 'https://auth.example.com/realms/corp',
        discoveryHint: 'https://auth.example.com/realms/corp/.well-known/openid-configuration',
        scopes: 'openid, profile, email, groups',
        groupClaim: 'groups',
    },
    authentik: {
        issuerHint: 'https://authentik.example.com/application/o/compasify/',
        discoveryHint: 'https://authentik.example.com/application/o/compasify/.well-known/openid-configuration',
        scopes: 'openid, profile, email, groups',
        groupClaim: 'groups',
    },
    entra_id: {
        issuerHint: 'https://login.microsoftonline.com/<tenant-id-or-organizations>/v2.0',
        discoveryHint:
            'https://login.microsoftonline.com/<tenant-id-or-organizations>/v2.0/.well-known/openid-configuration',
        scopes: 'openid, profile, email',
        groupClaim: 'groups',
    },
    okta: {
        issuerHint: 'https://your-org.okta.com/oauth2/default',
        discoveryHint: 'https://your-org.okta.com/oauth2/default/.well-known/openid-configuration',
        scopes: 'openid, profile, email, groups',
        groupClaim: 'groups',
    },
};

export function OidcSsoTab({ providers }: { providers: OidcProviderDto[] }) {
    const { t } = useTranslation();
    const id = useId();

    const [formOpen, setFormOpen] = useState(false);
    const [editing, setEditing] = useState<OidcProviderDto | null>(null);
    const [saving, setSaving] = useState(false);
    const [formError, setFormError] = useState<string | null>(null);

    const [preset, setPreset] = useState<OidcPreset>('keycloak');
    const [name, setName] = useState('');
    const [slug, setSlug] = useState('');
    const [issuerUrl, setIssuerUrl] = useState('');
    const [discoveryUrl, setDiscoveryUrl] = useState('');
    const [clientId, setClientId] = useState('');
    const [clientSecret, setClientSecret] = useState('');
    const [scopesText, setScopesText] = useState('openid, profile, email, groups');
    const [groupClaim, setGroupClaim] = useState('groups');
    const [groupMappingText, setGroupMappingText] = useState('{}');
    const [ssrfAllowlistText, setSsrfAllowlistText] = useState('');
    const [customCaPem, setCustomCaPem] = useState('');
    const [allowInsecureTls, setAllowInsecureTls] = useState(false);
    const [autoProvision, setAutoProvision] = useState(true);
    const [isActive, setIsActive] = useState(true);

    const [busyId, setBusyId] = useState<number | null>(null);
    const [reports, setReports] = useState<Record<number, OidcDiscoveryReport>>({});
    const [deleteTarget, setDeleteTarget] = useState<OidcProviderDto | null>(null);

    const openCreate = () => {
        const tpl = PRESET_TEMPLATES.keycloak;
        setEditing(null);
        setPreset('keycloak');
        setName('');
        setSlug('');
        setIssuerUrl('');
        setDiscoveryUrl('');
        setClientId('');
        setClientSecret('');
        setScopesText(tpl.scopes);
        setGroupClaim(tpl.groupClaim);
        setGroupMappingText('{}');
        setSsrfAllowlistText('');
        setCustomCaPem('');
        setAllowInsecureTls(false);
        setAutoProvision(true);
        setIsActive(true);
        setFormError(null);
        setFormOpen(true);
    };

    const openEdit = (p: OidcProviderDto) => {
        setEditing(p);
        setPreset((p.provider_preset as OidcPreset) || 'generic');
        setName(p.name);
        setSlug(p.slug);
        setIssuerUrl(p.issuer_url);
        setDiscoveryUrl(p.discovery_url);
        setClientId(p.client_id);
        setClientSecret('');
        setScopesText((p.scopes ?? ['openid', 'profile', 'email']).join(', '));
        setGroupClaim(p.group_claim || 'groups');
        setGroupMappingText(JSON.stringify(p.group_mapping ?? {}, null, 2));
        setSsrfAllowlistText((p.ssrf_allowlist ?? []).join('\n'));
        setCustomCaPem(p.custom_ca_pem ?? '');
        setAllowInsecureTls(Boolean(p.allow_insecure_tls));
        setAutoProvision(Boolean(p.auto_provision));
        setIsActive(Boolean(p.is_active));
        setFormError(null);
        setFormOpen(true);
    };

    const applyPreset = (nextPreset: OidcPreset) => {
        setPreset(nextPreset);
        const tpl = PRESET_TEMPLATES[nextPreset];
        if (!editing) {
            setScopesText(tpl.scopes);
            setGroupClaim(tpl.groupClaim);
        }
    };

    const submitForm = (e: React.FormEvent) => {
        e.preventDefault();
        setFormError(null);

        let parsedGroupMapping: Record<string, string> = {};
        try {
            const gm = JSON.parse(groupMappingText.trim() || '{}') as unknown;
            if (!gm || typeof gm !== 'object' || Array.isArray(gm)) {
                setFormError(t('integrations.oidc.errGroupMappingNotObject'));
                return;
            }
            parsedGroupMapping = gm as Record<string, string>;
        } catch {
            setFormError(t('integrations.oidc.errGroupMappingInvalidJson'));
            return;
        }

        const scopes = scopesText
            .split(/[,\s]+/)
            .map((s) => s.trim())
            .filter(Boolean);
        const ssrfAllowlist = ssrfAllowlistText
            .split(/\r?\n|,/)
            .map((s) => s.trim())
            .filter(Boolean);

        const normalizedIssuer = issuerUrl.trim().replace(/\/+$/, '');
        const resolvedDiscovery =
            discoveryUrl.trim() || (normalizedIssuer ? `${normalizedIssuer}/.well-known/openid-configuration` : '');

        const payload: Record<string, unknown> = {
            name: name.trim(),
            slug: slug.trim().toLowerCase(),
            provider_preset: preset,
            issuer_url: issuerUrl.trim(),
            discovery_url: resolvedDiscovery,
            client_id: clientId.trim(),
            scopes,
            group_claim: groupClaim.trim() || 'groups',
            group_mapping: parsedGroupMapping,
            ssrf_allowlist: ssrfAllowlist,
            custom_ca_pem: customCaPem.trim() || null,
            allow_insecure_tls: allowInsecureTls,
            auto_provision: autoProvision,
            is_active: isActive,
        };
        if (clientSecret !== '') {
            payload.client_secret = clientSecret;
        }

        setSaving(true);
        if (editing) {
            router.patch(`/admin/oidc-providers/${editing.id}`, payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setClientSecret('');
                    setFormOpen(false);
                },
            });
        } else {
            router.post('/admin/oidc-providers', payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setClientSecret('');
                    setFormOpen(false);
                },
            });
        }
    };

    const testDiscovery = async (p: OidcProviderDto) => {
        setBusyId(p.id);
        try {
            const res = await fetch(`/admin/oidc-providers/${p.id}/test-discovery`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            const data = (await res.json().catch(() => null)) as OidcDiscoveryReport | null;
            if (res.ok && data) {
                setReports((prev) => ({ ...prev, [p.id]: data }));
                if (data.ok) {
                    toast.success(`${p.name}: ${t('integrations.oidc.discoveryOk')}`);
                } else {
                    toast.error(`${p.name}: ${data.error || t('integrations.oidc.discoveryFailed')}`);
                }
            } else {
                toast.error(t('integrations.oidc.discoveryFailed'));
            }
        } finally {
            setBusyId(null);
        }
    };

    const callbackUrl = (providerSlug: string) =>
        `${typeof window !== 'undefined' ? window.location.origin : ''}/auth/oidc/${providerSlug}/callback`;

    const presetLabel = (raw: string) => {
        const known = (['generic', 'keycloak', 'authentik', 'entra_id', 'okta'] as const).find(
            (option) => option === raw,
        );
        return known ? t(`integrations.oidc.presets.${known}`) : raw;
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/oidc-providers/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
        });
    };

    const currentTemplate = PRESET_TEMPLATES[preset] ?? PRESET_TEMPLATES.generic;

    return (
        <div className="space-y-6" data-testid="hub-oidc-panel">
            {providers.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('integrations.oidc.empty')}
                    description={t('integrations.connections.identityHint')}
                    actionLabel={t('integrations.oidc.addProvider')}
                    onAction={openCreate}
                />
            ) : (
                <SettingsCard
                    title={t('integrations.connections.identityProviders')}
                    count={providers.length}
                    action={
                        <Button
                            type="button"
                            size="sm"
                            className="max-sm:h-11"
                            onClick={openCreate}
                            data-testid="add-oidc-btn"
                        >
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('integrations.oidc.addProvider')}
                        </Button>
                    }
                >
                    <SettingsRows>
                        {providers.map((p) => {
                            const report = reports[p.id];
                            const authEndpoint =
                                report?.authorization_endpoint ?? report?.discovery?.authorization_endpoint;
                            const tokenEndpoint = report?.token_endpoint ?? report?.discovery?.token_endpoint;
                            const jwksCount = report?.jwks_key_count ?? report?.jwks_keys_count;
                            return (
                                <SettingsRow
                                    key={p.id}
                                    data-testid={`oidc-card-${p.id}`}
                                    icon={Globe}
                                    title={p.name}
                                    meta={
                                        <span className="text-xs font-normal text-[var(--text-muted)]">
                                            {presetLabel(p.provider_preset)}
                                        </span>
                                    }
                                    description={<span className="font-mono">{p.issuer_url}</span>}
                                    inactive={!p.is_active}
                                    actions={
                                        <ConnectionControls
                                            name={p.name}
                                            active={Boolean(p.is_active)}
                                            onEdit={() => openEdit(p)}
                                            onDelete={() => setDeleteTarget(p)}
                                        >
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="max-sm:h-11"
                                                disabled={busyId === p.id}
                                                onClick={() => void testDiscovery(p)}
                                                data-testid={`test-discovery-btn-${p.id}`}
                                            >
                                                <Play className="mr-1.5 h-3.5 w-3.5" />
                                                {t('integrations.oidc.testDiscovery')}
                                            </Button>
                                        </ConnectionControls>
                                    }
                                >
                                    <ConnectionDetails>
                                        <AddressLine
                                            label={t('integrations.oidc.callbackUrl')}
                                            name={p.name}
                                            value={callbackUrl(p.slug)}
                                        />
                                        {report && (
                                            <ConnectionReport
                                                ok={Boolean(report.ok)}
                                                message={
                                                    report.ok
                                                        ? t('integrations.oidc.discoveryOk')
                                                        : report.error || t('integrations.oidc.discoveryFailed')
                                                }
                                                facts={
                                                    typeof jwksCount === 'number' &&
                                                    `${t('integrations.oidc.jwksKeys')}: ${jwksCount}`
                                                }
                                            >
                                                {authEndpoint && (
                                                    <p>
                                                        {t('integrations.connections.authEndpoint')}{' '}
                                                        <code className="font-mono text-[11px] break-all">
                                                            {authEndpoint}
                                                        </code>
                                                    </p>
                                                )}
                                                {tokenEndpoint && (
                                                    <p>
                                                        {t('integrations.connections.tokenEndpoint')}{' '}
                                                        <code className="font-mono text-[11px] break-all">
                                                            {tokenEndpoint}
                                                        </code>
                                                    </p>
                                                )}
                                            </ConnectionReport>
                                        )}
                                    </ConnectionDetails>
                                </SettingsRow>
                            );
                        })}
                    </SettingsRows>
                </SettingsCard>
            )}
            {/* Add / Edit OIDC Modal */}
            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent
                    className="max-w-2xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editing ? t('integrations.oidc.editProvider') : t('integrations.oidc.addProvider')}
                            </DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={submitForm} className="space-y-4">
                        <div className="grid gap-3 sm:grid-cols-3">
                            <SettingsField id={`${id}-preset`} label={t('integrations.oidc.preset')}>
                                <Select value={preset} onValueChange={(v) => applyPreset(v as OidcPreset)}>
                                    <SelectTrigger id={`${id}-preset`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="keycloak">
                                            {t('integrations.oidc.presets.keycloak')}
                                        </SelectItem>
                                        <SelectItem value="authentik">
                                            {t('integrations.oidc.presets.authentik')}
                                        </SelectItem>
                                        <SelectItem value="entra_id">
                                            {t('integrations.oidc.presets.entra_id')}
                                        </SelectItem>
                                        <SelectItem value="okta">{t('integrations.oidc.presets.okta')}</SelectItem>
                                        <SelectItem value="generic">
                                            {t('integrations.oidc.presets.generic')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                            <SettingsField id={`${id}-name`} label={t('integrations.oidc.name')}>
                                <Input
                                    id={`${id}-name`}
                                    value={name}
                                    onChange={(e) => {
                                        const val = e.target.value;
                                        setName(val);
                                        if (!editing && !slug) {
                                            setSlug(slugify(val, 80));
                                        }
                                    }}
                                    placeholder="Acme Keycloak"
                                    required
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-slug`} label={t('integrations.oidc.slug')}>
                                <Input
                                    id={`${id}-slug`}
                                    value={slug}
                                    onChange={(e) => setSlug(e.target.value)}
                                    placeholder="acme-keycloak"
                                    className="font-mono text-xs"
                                    required
                                />
                            </SettingsField>
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <SettingsField id={`${id}-issuerUrl`} label={t('integrations.oidc.issuerUrl')}>
                                <Input
                                    id={`${id}-issuerUrl`}
                                    value={issuerUrl}
                                    onChange={(e) => setIssuerUrl(e.target.value)}
                                    placeholder={currentTemplate.issuerHint}
                                    required
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-discoveryUrl`} label={t('integrations.oidc.discoveryUrl')}>
                                <Input
                                    id={`${id}-discoveryUrl`}
                                    value={discoveryUrl}
                                    onChange={(e) => setDiscoveryUrl(e.target.value)}
                                    placeholder={currentTemplate.discoveryHint}
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-clientId`} label={t('integrations.oidc.clientId')}>
                                <Input
                                    id={`${id}-clientId`}
                                    value={clientId}
                                    onChange={(e) => setClientId(e.target.value)}
                                    required
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-clientSecret`} label={t('integrations.oidc.clientSecret')}>
                                <Input
                                    id={`${id}-clientSecret`}
                                    type="password"
                                    autoComplete="new-password"
                                    value={clientSecret}
                                    onChange={(e) => setClientSecret(e.target.value)}
                                    placeholder={
                                        editing
                                            ? t('integrations.marketplace.secretsUnchangedPlaceholder')
                                            : t('integrations.oidc.clientSecretPlaceholder')
                                    }
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-scopes`} label={t('integrations.oidc.scopes')}>
                                <Input
                                    id={`${id}-scopes`}
                                    value={scopesText}
                                    onChange={(e) => setScopesText(e.target.value)}
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-groupClaim`} label={t('integrations.oidc.groupClaim')}>
                                <Input
                                    id={`${id}-groupClaim`}
                                    value={groupClaim}
                                    onChange={(e) => setGroupClaim(e.target.value)}
                                />
                            </SettingsField>
                        </div>

                        <SettingsField id={`${id}-groupMapping`} label={t('integrations.oidc.groupMapping')}>
                            <Textarea
                                id={`${id}-groupMapping`}
                                rows={3}
                                value={groupMappingText}
                                onChange={(e) => setGroupMappingText(e.target.value)}
                                placeholder={'{\n  "Engineering": "developers"\n}'}
                                className="font-mono text-xs"
                            />
                        </SettingsField>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <SettingsField
                                id={`${id}-ssrfAllowlist`}
                                label={t('integrations.marketplace.ssrfAllowlist')}
                            >
                                <Textarea
                                    id={`${id}-ssrfAllowlist`}
                                    rows={2}
                                    value={ssrfAllowlistText}
                                    onChange={(e) => setSsrfAllowlistText(e.target.value)}
                                    className="font-mono text-xs"
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-customCaPem`} label={t('integrations.marketplace.customCaPem')}>
                                <Textarea
                                    id={`${id}-customCaPem`}
                                    rows={2}
                                    value={customCaPem}
                                    onChange={(e) => setCustomCaPem(e.target.value)}
                                    className="font-mono text-xs"
                                />
                            </SettingsField>
                        </div>

                        <FormSwitches>
                            <FormSwitch
                                label={t('integrations.oidc.autoProvision')}
                                checked={autoProvision}
                                onCheckedChange={setAutoProvision}
                            />
                            <FormSwitch
                                label={t('integrations.marketplace.allowInsecureTls')}
                                checked={allowInsecureTls}
                                onCheckedChange={setAllowInsecureTls}
                            />
                            <FormSwitch label={t('common.enabled')} checked={isActive} onCheckedChange={setIsActive} />
                        </FormSwitches>

                        {formError && (
                            <SettingsNote role="alert" tone="danger">
                                {formError}
                            </SettingsNote>
                        )}

                        <FormActions onCancel={() => setFormOpen(false)}>
                            <Button type="submit" disabled={saving} data-testid="save-oidc-btn">
                                {t('common.save')}
                            </Button>
                        </FormActions>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('integrations.oidc.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('integrations.oidc.deleteDesc', { name: deleteTarget?.name ?? '' })}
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
