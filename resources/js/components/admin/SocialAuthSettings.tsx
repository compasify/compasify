import { router } from '@inertiajs/react';
import { Check, Copy, Info } from 'lucide-react';
import { useState } from 'react';
import { SettingsGroup } from '@/components/admin/SettingsParts';
import { SocialProviderIcon } from '@/components/auth/SocialLoginButtons';
import {
    SettingsCard,
    SettingsField,
    SettingsNote,
    SettingsSaveBar,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { SocialProviderName, SystemSocialProviderDto } from '@/types/auth';

type TenantPreset = 'common' | 'organizations' | 'consumers' | 'custom';

const PROVIDER_ICONS = {
    google: (props: { className?: string }) => <SocialProviderIcon provider="google" {...props} />,
    microsoft: (props: { className?: string }) => <SocialProviderIcon provider="microsoft" {...props} />,
    github: (props: { className?: string }) => <SocialProviderIcon provider="github" {...props} />,
} satisfies Record<SocialProviderName, unknown>;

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
        <form onSubmit={submit}>
            <SettingsCard data-testid={`system-social-card-${item.provider}`}>
                <SettingsToggle
                    id={`social-enabled-${item.provider}`}
                    icon={PROVIDER_ICONS[item.provider as SocialProviderName]}
                    label={title}
                    badges={
                        item.effective_mode === 'live' ? (
                            <Badge variant="success">{t('systemSocial.statusLive')}</Badge>
                        ) : (
                            item.enabled && <Badge variant="warning">{t('systemSocial.statusDisabled')}</Badge>
                        )
                    }
                    description={sourceLabel}
                    checked={enabled}
                    onCheckedChange={setEnabled}
                    className="border-t-0"
                    data-testid={`social-enabled-${item.provider}`}
                />

                <SettingsGroup title={t('systemSettings.social.credentialsSection')}>
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-[var(--text-muted)]">
                        <span>{t('systemSocial.callbackUrl')}</span>
                        <code className="min-w-0 font-mono text-[11px] break-all text-[var(--text-primary)] select-all">
                            {callbackDisplay}
                        </code>
                        <Button
                            type="button"
                            size="icon"
                            variant="ghost"
                            title={copied ? t('systemSettings.social.copied') : t('systemSettings.social.copyCallback')}
                            aria-label={`${t('systemSettings.social.copyCallback')}: ${title}`}
                            onClick={() => void copyCallback()}
                        >
                            {copied ? (
                                <Check className="size-3.5 text-[var(--success-fg)]" />
                            ) : (
                                <Copy className="size-3.5" />
                            )}
                        </Button>
                    </div>
                    <div className="grid gap-4 sm:grid-cols-2">
                        <SettingsField
                            id={`social-client-id-${item.provider}`}
                            label={t('systemSocial.clientId')}
                            error={errors.client_id}
                        >
                            <Input
                                id={`social-client-id-${item.provider}`}
                                value={clientId}
                                onChange={(e) => setClientId(e.target.value)}
                                placeholder={t('systemSocial.clientIdPlaceholder')}
                                className="font-mono text-xs"
                                data-testid={`social-client-id-${item.provider}`}
                            />
                        </SettingsField>
                        <SettingsField
                            id={`social-client-secret-${item.provider}`}
                            label={t('systemSocial.clientSecret')}
                            error={errors.client_secret}
                        >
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
                                <label className="flex cursor-pointer items-center gap-2 py-1 text-xs text-[var(--text-secondary)]">
                                    <Checkbox
                                        checked={clearSecret}
                                        onCheckedChange={(v) => setClearSecret(Boolean(v))}
                                    />
                                    {t('systemSocial.clearSecret')}
                                </label>
                            )}
                        </SettingsField>
                        <SettingsField
                            id={`social-redirect-uri-${item.provider}`}
                            label={t('systemSocial.redirectUriOverride')}
                            error={errors.redirect_uri}
                            className="sm:col-span-2"
                        >
                            <Input
                                id={`social-redirect-uri-${item.provider}`}
                                value={redirectUri}
                                onChange={(e) => setRedirectUri(e.target.value)}
                                placeholder={item.default_callback_url}
                                className="font-mono text-xs"
                            />
                        </SettingsField>
                    </div>
                </SettingsGroup>

                <SettingsGroup title={t('systemSettings.social.accessPolicySection')}>
                    {item.provider === 'google' && (
                        <SettingsField
                            id="google-allowed-domains"
                            label={t('systemSocial.googleAllowedDomains')}
                            hint={t('systemSocial.googleAllowedDomainsHelp')}
                        >
                            <Textarea
                                id="google-allowed-domains"
                                rows={2}
                                value={allowedDomainsText}
                                onChange={(e) => setAllowedDomainsText(e.target.value)}
                                placeholder="company.com"
                                className="font-mono text-xs"
                            />
                        </SettingsField>
                    )}

                    {item.provider === 'microsoft' && (
                        <>
                            <div className="grid gap-4 sm:grid-cols-2">
                                <SettingsField
                                    id="microsoft-tenant"
                                    label={t('systemSocial.microsoftAccountScope')}
                                    error={errors.tenant}
                                >
                                    <Select
                                        value={tenantPreset}
                                        onValueChange={(v) => setTenantPreset(v as TenantPreset)}
                                    >
                                        <SelectTrigger id="microsoft-tenant" data-testid="microsoft-tenant-select">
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
                                </SettingsField>
                                {tenantPreset === 'custom' && (
                                    <SettingsField
                                        id="microsoft-custom-tenant"
                                        label={t('systemSocial.microsoftCustomTenantId')}
                                    >
                                        <Input
                                            id="microsoft-custom-tenant"
                                            value={customTenant}
                                            onChange={(e) => setCustomTenant(e.target.value)}
                                            placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
                                            className="font-mono text-xs"
                                        />
                                    </SettingsField>
                                )}
                            </div>
                            <div className="grid gap-4 sm:grid-cols-2">
                                <SettingsField
                                    id="microsoft-allowed-tenants"
                                    label={t('systemSocial.microsoftAllowedTenants')}
                                    hint={t('systemSocial.microsoftAllowedTenantsHelp')}
                                >
                                    <Textarea
                                        id="microsoft-allowed-tenants"
                                        rows={2}
                                        value={allowedTenantsText}
                                        onChange={(e) => setAllowedTenantsText(e.target.value)}
                                        placeholder="tenant-guid-1"
                                        className="font-mono text-xs"
                                    />
                                </SettingsField>
                                <SettingsField
                                    id="microsoft-trusted-tenants"
                                    label={t('systemSocial.microsoftTrustedTenants')}
                                    hint={t('systemSocial.microsoftTrustedTenantsHelp')}
                                >
                                    <Textarea
                                        id="microsoft-trusted-tenants"
                                        rows={2}
                                        value={trustedTenantsText}
                                        onChange={(e) => setTrustedTenantsText(e.target.value)}
                                        placeholder="tenant-guid-1"
                                        className="font-mono text-xs"
                                    />
                                </SettingsField>
                            </div>
                            <SettingsNote icon={Info}>{t('systemSocial.microsoftEdovHint')}</SettingsNote>
                        </>
                    )}

                    {item.provider === 'github' && (
                        <SettingsField
                            id="github-enterprise-url"
                            label={t('systemSocial.githubEnterpriseUrl')}
                            error={errors.enterprise_url}
                        >
                            <Input
                                id="github-enterprise-url"
                                value={enterpriseUrl}
                                onChange={(e) => setEnterpriseUrl(e.target.value)}
                                placeholder="https://github.com"
                                className="font-mono text-xs"
                            />
                        </SettingsField>
                    )}
                </SettingsGroup>

                <SettingsSaveBar
                    dirty={isDirty}
                    processing={saving}
                    onDiscard={resetProvider}
                    data-testid={`save-social-${item.provider}`}
                />
            </SettingsCard>
        </form>
    );
}

export function SocialAuthSettings({ providers = [] }: { providers?: SystemSocialProviderDto[] }) {
    const { t } = useTranslation();

    if (providers.length === 0) {
        return null;
    }

    return (
        <div className="space-y-6" data-testid="system-social-settings">
            <SettingsNote icon={Info}>{t('systemSocial.scopeNote')}</SettingsNote>
            {providers.map((item) => (
                <ProviderCard key={item.provider} item={item} />
            ))}
        </div>
    );
}
