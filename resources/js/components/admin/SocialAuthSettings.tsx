import { router } from '@inertiajs/react';
import { Check, Copy, Info } from 'lucide-react';
import { useState } from 'react';
import { SocialProviderIcon } from '@/components/auth/SocialLoginButtons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { SocialProviderName, SystemSocialProviderDto } from '@/types/auth';

type TenantPreset = 'common' | 'organizations' | 'consumers' | 'custom';

function splitLinesOrCsv(raw: string): string[] {
    return raw
        .split(/[\r\n,]+/)
        .map((s) => s.trim())
        .filter(Boolean);
}

function classifyTenant(raw: string | null): { preset: TenantPreset; customValue: string } {
    const val = (raw ?? 'common').trim();
    const lower = val.toLowerCase();
    if (lower === 'common' || lower === '') return { preset: 'common', customValue: '' };
    if (lower === 'organizations') return { preset: 'organizations', customValue: '' };
    if (lower === 'consumers') return { preset: 'consumers', customValue: '' };
    return { preset: 'custom', customValue: val };
}

function ProviderCard({ item }: { item: SystemSocialProviderDto }) {
    const { t } = useTranslation();
    const initialTenant = classifyTenant(item.tenant);

    const [enabled, setEnabled] = useState(item.enabled);
    const [clientId, setClientId] = useState(item.client_id ?? '');
    const [clientSecret, setClientSecret] = useState('');
    const [clearSecret, setClearSecret] = useState(false);
    const [redirectUri, setRedirectUri] = useState(item.redirect_uri ?? '');
    const [tenantPreset, setTenantPreset] = useState<TenantPreset>(initialTenant.preset);
    const [customTenant, setCustomTenant] = useState(initialTenant.customValue);
    const [allowedDomainsText, setAllowedDomainsText] = useState(item.allowed_domains.join('\n'));
    const [allowedTenantsText, setAllowedTenantsText] = useState(item.allowed_tenants.join('\n'));
    const [trustedTenantsText, setTrustedTenantsText] = useState(item.trusted_tenants.join('\n'));
    const [enterpriseUrl, setEnterpriseUrl] = useState(item.enterprise_url ?? 'https://github.com');
    const [saving, setSaving] = useState(false);
    const [copied, setCopied] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    const title =
        item.provider === 'google'
            ? 'Google'
            : item.provider === 'microsoft'
              ? 'Microsoft (Personal & Entra ID)'
              : 'GitHub';

    const statusVariant = item.effective_mode === 'live' ? 'success' : 'default';
    const statusLabel =
        item.effective_mode === 'live' ? t('systemSocial.statusLive') : t('systemSocial.statusDisabled');

    const sourceLabel =
        item.credential_source === 'database'
            ? t('systemSocial.sourceDatabase')
            : item.credential_source === 'env'
              ? t('systemSocial.sourceEnv')
              : t('systemSocial.sourceNone');

    const callbackDisplay =
        typeof window !== 'undefined'
            ? `${window.location.origin}/auth/${item.provider}/callback`
            : item.default_callback_url;

    const isDirty =
        enabled !== item.enabled ||
        clientId !== (item.client_id ?? '') ||
        clientSecret.trim() !== '' ||
        clearSecret ||
        redirectUri !== (item.redirect_uri ?? '') ||
        (item.provider === 'google' && allowedDomainsText !== item.allowed_domains.join('\n')) ||
        (item.provider === 'microsoft' &&
            (tenantPreset !== initialTenant.preset ||
                customTenant !== initialTenant.customValue ||
                allowedTenantsText !== item.allowed_tenants.join('\n') ||
                trustedTenantsText !== item.trusted_tenants.join('\n'))) ||
        (item.provider === 'github' && enterpriseUrl !== (item.enterprise_url ?? 'https://github.com'));

    function resetProvider() {
        setEnabled(item.enabled);
        setClientId(item.client_id ?? '');
        setClientSecret('');
        setClearSecret(false);
        setRedirectUri(item.redirect_uri ?? '');
        setTenantPreset(initialTenant.preset);
        setCustomTenant(initialTenant.customValue);
        setAllowedDomainsText(item.allowed_domains.join('\n'));
        setAllowedTenantsText(item.allowed_tenants.join('\n'));
        setTrustedTenantsText(item.trusted_tenants.join('\n'));
        setEnterpriseUrl(item.enterprise_url ?? 'https://github.com');
        setErrors({});
    }

    const copyCallback = async () => {
        try {
            await navigator.clipboard.writeText(callbackDisplay);
            setCopied(true);
            setTimeout(() => setCopied(false), 1800);
        } catch {
            // Clipboard unavailable
        }
    };

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        setErrors({});

        const payload: Record<string, unknown> = {
            enabled,
            client_id: clientId.trim() || null,
            redirect_uri: redirectUri.trim() || null,
        };

        if (clearSecret) {
            payload.clear_client_secret = true;
        } else if (clientSecret.trim() !== '') {
            payload.client_secret = clientSecret.trim();
        }

        if (item.provider === 'google') {
            payload.allowed_domains = splitLinesOrCsv(allowedDomainsText);
        } else if (item.provider === 'microsoft') {
            payload.tenant = tenantPreset === 'custom' ? customTenant.trim() || 'common' : tenantPreset;
            payload.allowed_tenants = splitLinesOrCsv(allowedTenantsText);
            payload.trusted_tenants = splitLinesOrCsv(trustedTenantsText);
        } else if (item.provider === 'github') {
            payload.enterprise_url = enterpriseUrl.trim() || 'https://github.com';
        }

        setSaving(true);
        router.patch(`/admin/system-settings/social-providers/${item.provider}`, payload as never, {
            preserveScroll: true,
            preserveState: true,
            onError: (errs) => setErrors(errs),
            onSuccess: () => {
                setClientSecret('');
                setClearSecret(false);
            },
            onFinish: () => setSaving(false),
        });
    };

    return (
        <Card data-testid={`system-social-card-${item.provider}`}>
            <form onSubmit={submit}>
                <CardHeader className="space-y-3 border-b border-[var(--border-subtle)] pb-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div className="flex items-center gap-3">
                            <div className="flex size-9 shrink-0 items-center justify-center rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]">
                                <SocialProviderIcon
                                    provider={item.provider as SocialProviderName}
                                    className="h-5 w-5"
                                />
                            </div>
                            <div className="space-y-1">
                                <div className="flex flex-wrap items-center gap-2">
                                    <CardTitle className="text-sm font-semibold">{title}</CardTitle>
                                    <Badge variant={statusVariant}>{statusLabel}</Badge>
                                    <Badge variant="outline">{sourceLabel}</Badge>
                                </div>
                            </div>
                        </div>

                        <div className="flex items-center gap-2.5">
                            <Label
                                htmlFor={`social-enabled-${item.provider}`}
                                className="text-xs font-medium text-[var(--text-secondary)]"
                            >
                                {t('common.enabled')}
                            </Label>
                            <Switch
                                id={`social-enabled-${item.provider}`}
                                checked={enabled}
                                onCheckedChange={setEnabled}
                                data-testid={`social-enabled-${item.provider}`}
                            />
                        </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs text-[var(--text-muted)]">
                        <span className="font-medium text-[var(--text-secondary)]">
                            {t('systemSocial.callbackUrl')}:
                        </span>
                        <code className="min-w-0 flex-1 truncate font-mono text-[11px] text-[var(--text-primary)]">
                            {callbackDisplay}
                        </code>
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            className="h-6 gap-1 px-2 text-[11px]"
                            onClick={() => void copyCallback()}
                        >
                            {copied ? (
                                <>
                                    <Check className="h-3 w-3 text-[var(--success-fg)]" />
                                    <span className="text-[var(--success-fg)]">
                                        {t('systemSettings.social.copied')}
                                    </span>
                                </>
                            ) : (
                                <>
                                    <Copy className="h-3 w-3" />
                                    <span>{t('systemSettings.social.copyCallback')}</span>
                                </>
                            )}
                        </Button>
                    </div>
                </CardHeader>

                <CardContent className="space-y-4 pt-5">
                    <div className="space-y-3">
                        <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                            {t('systemSettings.social.credentialsSection')}
                        </p>
                        <div className="grid gap-3.5 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor={`social-client-id-${item.provider}`} className="text-xs">
                                    {t('systemSocial.clientId')}
                                </Label>
                                <Input
                                    id={`social-client-id-${item.provider}`}
                                    value={clientId}
                                    onChange={(e) => setClientId(e.target.value)}
                                    placeholder={t('systemSocial.clientIdPlaceholder')}
                                    className="font-mono text-xs"
                                    data-testid={`social-client-id-${item.provider}`}
                                />
                                {errors.client_id && (
                                    <p className="text-xs text-[var(--danger-fg)]">{errors.client_id}</p>
                                )}
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor={`social-client-secret-${item.provider}`} className="text-xs">
                                    {t('systemSocial.clientSecret')}
                                </Label>
                                <Input
                                    id={`social-client-secret-${item.provider}`}
                                    type="password"
                                    autoComplete="new-password"
                                    value={clientSecret}
                                    disabled={clearSecret}
                                    onChange={(e) => setClientSecret(e.target.value)}
                                    placeholder={
                                        item.has_client_secret
                                            ? t('systemSocial.secretSavedPlaceholder')
                                            : t('systemSocial.secretEmptyPlaceholder')
                                    }
                                    className="font-mono text-xs"
                                    data-testid={`social-client-secret-${item.provider}`}
                                />
                                {item.has_client_secret && (
                                    <label className="flex cursor-pointer items-center gap-1.5 pt-0.5 text-[11px] text-[var(--text-muted)]">
                                        <Checkbox
                                            checked={clearSecret}
                                            onCheckedChange={(v) => setClearSecret(Boolean(v))}
                                        />
                                        <span>{t('systemSocial.clearSecret')}</span>
                                    </label>
                                )}
                                {errors.client_secret && (
                                    <p className="text-xs text-[var(--danger-fg)]">{errors.client_secret}</p>
                                )}
                            </div>
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor={`social-redirect-uri-${item.provider}`} className="text-xs">
                                {t('systemSocial.redirectUriOverride')}
                            </Label>
                            <Input
                                id={`social-redirect-uri-${item.provider}`}
                                value={redirectUri}
                                onChange={(e) => setRedirectUri(e.target.value)}
                                placeholder={item.default_callback_url}
                                className="font-mono text-xs"
                            />
                            {errors.redirect_uri && (
                                <p className="text-xs text-[var(--danger-fg)]">{errors.redirect_uri}</p>
                            )}
                        </div>
                    </div>

                    <div className="space-y-3 border-t border-[var(--border-subtle)] pt-4">
                        <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                            {t('systemSettings.social.accessPolicySection')}
                        </p>

                        {item.provider === 'google' && (
                            <div className="space-y-1.5">
                                <Label htmlFor="google-allowed-domains" className="text-xs">
                                    {t('systemSocial.googleAllowedDomains')}
                                </Label>
                                <Textarea
                                    id="google-allowed-domains"
                                    rows={2}
                                    value={allowedDomainsText}
                                    onChange={(e) => setAllowedDomainsText(e.target.value)}
                                    placeholder="company.com"
                                    className="font-mono text-xs"
                                />
                                <p className="text-[11px] text-[var(--text-muted)]">
                                    {t('systemSocial.googleAllowedDomainsHelp')}
                                </p>
                            </div>
                        )}

                        {item.provider === 'microsoft' && (
                            <div className="space-y-3.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                                <div className="grid gap-3.5 sm:grid-cols-2">
                                    <div className="space-y-1.5">
                                        <Label className="text-xs">{t('systemSocial.microsoftAccountScope')}</Label>
                                        <Select
                                            value={tenantPreset}
                                            onValueChange={(v) => setTenantPreset(v as TenantPreset)}
                                        >
                                            <SelectTrigger data-testid="microsoft-tenant-select">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="common">{t('systemSocial.tenantCommon')}</SelectItem>
                                                <SelectItem value="organizations">
                                                    {t('systemSocial.tenantOrganizations')}
                                                </SelectItem>
                                                <SelectItem value="consumers">
                                                    {t('systemSocial.tenantConsumers')}
                                                </SelectItem>
                                                <SelectItem value="custom">{t('systemSocial.tenantCustom')}</SelectItem>
                                            </SelectContent>
                                        </Select>
                                        {errors.tenant && (
                                            <p className="text-xs text-[var(--danger-fg)]">{errors.tenant}</p>
                                        )}
                                    </div>

                                    {tenantPreset === 'custom' && (
                                        <div className="space-y-1.5">
                                            <Label htmlFor="microsoft-custom-tenant" className="text-xs">
                                                {t('systemSocial.microsoftCustomTenantId')}
                                            </Label>
                                            <Input
                                                id="microsoft-custom-tenant"
                                                value={customTenant}
                                                onChange={(e) => setCustomTenant(e.target.value)}
                                                placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
                                                className="font-mono text-xs"
                                            />
                                        </div>
                                    )}
                                </div>

                                <div className="grid gap-3.5 sm:grid-cols-2">
                                    <div className="space-y-1.5">
                                        <Label htmlFor="microsoft-allowed-tenants" className="text-xs">
                                            {t('systemSocial.microsoftAllowedTenants')}
                                        </Label>
                                        <Textarea
                                            id="microsoft-allowed-tenants"
                                            rows={2}
                                            value={allowedTenantsText}
                                            onChange={(e) => setAllowedTenantsText(e.target.value)}
                                            placeholder="tenant-guid-1"
                                            className="font-mono text-xs"
                                        />
                                        <p className="text-[11px] text-[var(--text-muted)]">
                                            {t('systemSocial.microsoftAllowedTenantsHelp')}
                                        </p>
                                    </div>

                                    <div className="space-y-1.5">
                                        <Label htmlFor="microsoft-trusted-tenants" className="text-xs">
                                            {t('systemSocial.microsoftTrustedTenants')}
                                        </Label>
                                        <Textarea
                                            id="microsoft-trusted-tenants"
                                            rows={2}
                                            value={trustedTenantsText}
                                            onChange={(e) => setTrustedTenantsText(e.target.value)}
                                            placeholder="tenant-guid-1"
                                            className="font-mono text-xs"
                                        />
                                        <p className="text-[11px] text-[var(--text-muted)]">
                                            {t('systemSocial.microsoftTrustedTenantsHelp')}
                                        </p>
                                    </div>
                                </div>

                                <p className="flex items-start gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-[11px] leading-relaxed text-[var(--text-muted)]">
                                    <Info className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                    <span>{t('systemSocial.microsoftEdovHint')}</span>
                                </p>
                            </div>
                        )}

                        {item.provider === 'github' && (
                            <div className="space-y-1.5">
                                <Label htmlFor="github-enterprise-url" className="text-xs">
                                    {t('systemSocial.githubEnterpriseUrl')}
                                </Label>
                                <Input
                                    id="github-enterprise-url"
                                    value={enterpriseUrl}
                                    onChange={(e) => setEnterpriseUrl(e.target.value)}
                                    placeholder="https://github.com"
                                    className="font-mono text-xs"
                                />
                                {errors.enterprise_url && (
                                    <p className="text-xs text-[var(--danger-fg)]">{errors.enterprise_url}</p>
                                )}
                            </div>
                        )}
                    </div>
                </CardContent>

                <div className="flex flex-wrap items-center justify-between gap-3 rounded-b-lg border-t border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-5 py-3">
                    <span className="text-xs text-[var(--text-muted)]">
                        {isDirty ? t('systemSettings.social.unsavedChanges') : '\u00A0'}
                    </span>
                    <div className="flex items-center gap-2">
                        {isDirty && (
                            <Button type="button" size="sm" variant="ghost" onClick={resetProvider} disabled={saving}>
                                {t('systemSettings.social.reset')}
                            </Button>
                        )}
                        <Button type="submit" size="sm" disabled={saving} data-testid={`save-social-${item.provider}`}>
                            {saving ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </div>
            </form>
        </Card>
    );
}

export function SocialAuthSettings({ providers = [] }: { providers?: SystemSocialProviderDto[] }) {
    const { t } = useTranslation();

    if (providers.length === 0) {
        return null;
    }

    const activeCount = providers.filter((p) => p.effective_mode === 'live').length;

    return (
        <div className="space-y-5" data-testid="system-social-settings">
            <div className="flex flex-wrap items-start justify-between gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4">
                <div className="flex min-w-0 flex-1 items-start gap-2.5 text-xs leading-relaxed text-[var(--text-secondary)]">
                    <Info className="mt-0.5 size-4 shrink-0 text-[var(--accent-fg)]" />
                    <span>{t('systemSocial.scopeNote')}</span>
                </div>
                <Badge variant={activeCount > 0 ? 'success' : 'default'} className="shrink-0">
                    {t('systemSettings.social.activeProviders')
                        .replace('{count}', String(activeCount))
                        .replace('{total}', String(providers.length))}
                </Badge>
            </div>

            <div className="space-y-4">
                {providers.map((item) => (
                    <ProviderCard key={item.provider} item={item} />
                ))}
            </div>
        </div>
    );
}
