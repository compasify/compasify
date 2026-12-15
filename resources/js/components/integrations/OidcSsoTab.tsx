import { router } from '@inertiajs/react';
import { Check, CheckCircle2, Copy, Globe, Pencil, Play, Plus, Trash2, XCircle } from 'lucide-react';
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
import { slugify } from '@/lib/utils';
import { buildJsonHeaders } from '@/lib/http';
import type { OidcDiscoveryReport, OidcPreset, OidcProviderDto } from '@/types/integrations';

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
    const [copiedSlug, setCopiedSlug] = useState<string | null>(null);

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

    const copyCallbackUrl = async (p: OidcProviderDto) => {
        const callbackUrl =
            typeof window !== 'undefined'
                ? `${window.location.origin}/auth/oidc/${p.slug}/callback`
                : `/auth/oidc/${p.slug}/callback`;
        try {
            await navigator.clipboard.writeText(callbackUrl);
            setCopiedSlug(p.slug);
            setTimeout(() => setCopiedSlug((prev) => (prev === p.slug ? null : prev)), 1800);
        } catch {
            // Clipboard unavailable
        }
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
        <div className="space-y-4" data-testid="hub-oidc-panel">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-base font-semibold text-[var(--text-primary)]">
                        {t('integrations.oidc.title')}
                    </h2>
                    <p className="mt-0.5 text-xs text-[var(--text-muted)]">{t('integrations.oidc.subtitle')}</p>
                </div>
                <Button type="button" onClick={openCreate} data-testid="add-oidc-btn">
                    <Plus className="mr-1.5 h-4 w-4" />
                    {t('integrations.oidc.addProvider')}
                </Button>
            </div>

            {providers.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('integrations.oidc.title')}
                    description={t('integrations.oidc.empty')}
                    actionLabel={t('integrations.oidc.addProvider')}
                    onAction={openCreate}
                />
            ) : (
                <div className="space-y-3">
                    {providers.map((p) => {
                        const report = reports[p.id];
                        const callbackPath = `/auth/oidc/${p.slug}/callback`;

                        return (
                            <Card key={p.id} data-testid={`oidc-card-${p.id}`}>
                                <CardHeader className="pb-2">
                                    <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                                        <div className="space-y-1 min-w-0">
                                            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
                                                <Globe className="h-4 w-4 text-[var(--accent-fg)]" />
                                                <span>{p.name}</span>
                                                <Badge variant="outline" className="text-[10px] uppercase">
                                                    {p.provider_preset}
                                                </Badge>
                                                <Badge
                                                    variant={p.is_active ? 'success' : 'default'}
                                                    className="text-[10px]"
                                                >
                                                    {p.is_active ? t('common.enabled') : t('common.disabled')}
                                                </Badge>
                                            </CardTitle>
                                            <p className="truncate font-mono text-xs text-[var(--text-muted)]">
                                                {p.issuer_url}
                                            </p>
                                            <div className="flex flex-wrap items-center gap-1.5 text-xs text-[var(--text-muted)]">
                                                <span>{t('integrations.oidc.callbackUrl')}:</span>
                                                <code className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-primary)]">
                                                    {callbackPath}
                                                </code>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-6 px-1.5"
                                                    onClick={() => void copyCallbackUrl(p)}
                                                >
                                                    {copiedSlug === p.slug ? (
                                                        <Check className="h-3 w-3 text-[var(--success-fg)]" />
                                                    ) : (
                                                        <Copy className="h-3 w-3" />
                                                    )}
                                                </Button>
                                            </div>
                                        </div>

                                        <div className="flex flex-wrap items-center gap-2">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busyId === p.id}
                                                onClick={() => void testDiscovery(p)}
                                                data-testid={`test-discovery-btn-${p.id}`}
                                            >
                                                <Play className="mr-1 h-3.5 w-3.5" />
                                                {t('integrations.oidc.testDiscovery')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                aria-label={t('common.edit')}
                                                onClick={() => openEdit(p)}
                                            >
                                                <Pencil className="h-3.5 w-3.5" />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="text-[var(--danger-fg)]"
                                                aria-label={t('common.delete')}
                                                onClick={() => setDeleteTarget(p)}
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    </div>
                                </CardHeader>

                                {report &&
                                    (() => {
                                        const authEndpoint =
                                            report.authorization_endpoint ?? report.discovery?.authorization_endpoint;
                                        const tokenEndpoint = report.token_endpoint ?? report.discovery?.token_endpoint;
                                        const jwksCount = report.jwks_key_count ?? report.jwks_keys_count;
                                        return (
                                            <CardContent className="border-t border-[var(--border-subtle)] pt-3">
                                                <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-3 text-xs space-y-1.5">
                                                    <div className="flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                                                        {report.ok ? (
                                                            <CheckCircle2 className="h-4 w-4 text-[var(--success-fg)]" />
                                                        ) : (
                                                            <XCircle className="h-4 w-4 text-[var(--danger-fg)]" />
                                                        )}
                                                        <span>
                                                            {report.ok
                                                                ? t('integrations.oidc.discoveryOk')
                                                                : report.error ||
                                                                  t('integrations.oidc.discoveryFailed')}
                                                        </span>
                                                        {typeof jwksCount === 'number' && (
                                                            <Badge variant="outline" className="ml-auto text-[10px]">
                                                                {t('integrations.oidc.jwksKeys')}: {jwksCount}
                                                            </Badge>
                                                        )}
                                                    </div>
                                                    {authEndpoint && (
                                                        <p className="font-mono text-[11px] text-[var(--text-muted)] truncate">
                                                            auth: {authEndpoint}
                                                        </p>
                                                    )}
                                                    {tokenEndpoint && (
                                                        <p className="font-mono text-[11px] text-[var(--text-muted)] truncate">
                                                            token: {tokenEndpoint}
                                                        </p>
                                                    )}
                                                </div>
                                            </CardContent>
                                        );
                                    })()}
                            </Card>
                        );
                    })}
                </div>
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
                            <DialogDescription>{t('integrations.oidc.subtitle')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={submitForm} className="space-y-4">
                        <div className="grid gap-3 sm:grid-cols-3">
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oidc.preset')}</Label>
                                <Select value={preset} onValueChange={(v) => applyPreset(v as OidcPreset)}>
                                    <SelectTrigger>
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
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oidc.name')}</Label>
                                <Input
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
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oidc.slug')}</Label>
                                <Input
                                    value={slug}
                                    onChange={(e) => setSlug(e.target.value)}
                                    placeholder="acme-keycloak"
                                    className="font-mono text-xs"
                                    required
                                />
                            </div>
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oidc.issuerUrl')}</Label>
                                <Input
                                    value={issuerUrl}
                                    onChange={(e) => setIssuerUrl(e.target.value)}
                                    placeholder={currentTemplate.issuerHint}
                                    required
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oidc.discoveryUrl')}</Label>
                                <Input
                                    value={discoveryUrl}
                                    onChange={(e) => setDiscoveryUrl(e.target.value)}
                                    placeholder={currentTemplate.discoveryHint}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oidc.clientId')}</Label>
                                <Input value={clientId} onChange={(e) => setClientId(e.target.value)} required />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oidc.clientSecret')}</Label>
                                <Input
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
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oidc.scopes')}</Label>
                                <Input value={scopesText} onChange={(e) => setScopesText(e.target.value)} />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.oidc.groupClaim')}</Label>
                                <Input value={groupClaim} onChange={(e) => setGroupClaim(e.target.value)} />
                            </div>
                        </div>

                        <div className="space-y-1">
                            <Label className="text-xs">{t('integrations.oidc.groupMapping')}</Label>
                            <Textarea
                                rows={3}
                                value={groupMappingText}
                                onChange={(e) => setGroupMappingText(e.target.value)}
                                placeholder={'{\n  "Engineering": "developers"\n}'}
                                className="font-mono text-xs"
                            />
                        </div>

                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.marketplace.ssrfAllowlist')}</Label>
                                <Textarea
                                    rows={2}
                                    value={ssrfAllowlistText}
                                    onChange={(e) => setSsrfAllowlistText(e.target.value)}
                                    className="font-mono text-xs"
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.marketplace.customCaPem')}</Label>
                                <Textarea
                                    rows={2}
                                    value={customCaPem}
                                    onChange={(e) => setCustomCaPem(e.target.value)}
                                    className="font-mono text-xs"
                                />
                            </div>
                        </div>

                        <div className="grid gap-2 rounded-md border border-[var(--border-subtle)] p-3 sm:grid-cols-3">
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span>{t('integrations.oidc.autoProvision')}</span>
                                <Switch checked={autoProvision} onCheckedChange={setAutoProvision} />
                            </label>
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span>{t('integrations.marketplace.allowInsecureTls')}</span>
                                <Switch checked={allowInsecureTls} onCheckedChange={setAllowInsecureTls} />
                            </label>
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span>{t('common.enabled')}</span>
                                <Switch checked={isActive} onCheckedChange={setIsActive} />
                            </label>
                        </div>

                        {formError && <p className="text-xs text-[var(--danger-fg)]">{formError}</p>}

                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setFormOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={saving} data-testid="save-oidc-btn">
                                {t('common.save')}
                            </Button>
                        </div>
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
