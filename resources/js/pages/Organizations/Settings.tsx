import { Head, router, useForm, usePage } from '@inertiajs/react';
import { Building2, Plus, Upload } from 'lucide-react';
import { useEffect, useState } from 'react';
import { type AiProviderConfigSummary, AiProviderSettingsCard } from '@/components/settings/AiProviderSettingsCard';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import type { SharedPageProps } from '@/types/auth';
import type { Organization } from '@/types/org';

interface OrganizationSettingsProps {
    organization: Organization | null;
    iconUrl?: string | null;
    canManage: boolean;
    canCreateOrganization: boolean;
    aiConfig?: AiProviderConfigSummary | null;
}

const DEFAULT_ORG_AI_CONFIG: AiProviderConfigSummary = {
    scope: 'organization',
    organization_id: null,
    enabled: false,
    provider: 'openai',
    base_url: null,
    chat_model: null,
    embedding_model: null,
    has_api_key: false,
    allow_local_endpoint: false,
    ssrf_allowlist: [],
};

export default function OrganizationSettings(props: OrganizationSettingsProps) {
    const { url } = usePage();
    const isAiTab = new URLSearchParams(url.split('#')[0].split('?')[1] ?? '').get('tab') === 'ai';
    return isAiTab ? (
        <AiSettings key={props.organization?.id} {...props} />
    ) : (
        <Settings key={props.organization?.id} {...props} />
    );
}

/** AI has its own page so it can be found without scrolling through the organization profile. */
function AiSettings({ organization, canManage, aiConfig }: OrganizationSettingsProps) {
    const { t } = useTranslation();
    return (
        <OrgAdminLayout maxWidth="max-w-3xl">
            <Head title={t('orgs.aiSettingsTitle')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('orgs.aiSettingsTitle')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('orgs.aiSettingsSubtitle')}</p>
                </div>
                {organization && canManage ? (
                    <AiProviderSettingsCard
                        id="ai-settings"
                        scope="organization"
                        initialConfig={aiConfig ?? { ...DEFAULT_ORG_AI_CONFIG, organization_id: organization.id }}
                        canManage={canManage}
                        endpointBase="/organizations/settings/ai"
                    />
                ) : (
                    <p className="text-sm text-[var(--text-muted)]">{t('orgs.aiSettingsForbidden')}</p>
                )}
            </div>
        </OrgAdminLayout>
    );
}

function Settings({ organization, iconUrl, canManage, canCreateOrganization, aiConfig }: OrganizationSettingsProps) {
    const { t } = useTranslation();
    const { props } = usePage<SharedPageProps>();
    const activeIconUrl = props.auth.activeOrganization?.icon_url || iconUrl || null;
    const errors = props.errors ?? {};

    const [logoFile, setLogoFile] = useState<File | null>(null);
    const [logoPreview, setLogoPreview] = useState<string | null>(activeIconUrl);
    const [uploadingLogo, setUploadingLogo] = useState(false);

    useEffect(() => {
        if (!logoFile) {
            setLogoPreview(activeIconUrl);
            return;
        }
        const objectUrl = URL.createObjectURL(logoFile);
        setLogoPreview(objectUrl);
        return () => URL.revokeObjectURL(objectUrl);
    }, [logoFile, activeIconUrl]);

    const updateForm = useForm({
        name: organization?.name ?? '',
        slug: organization?.slug ?? '',
        require_two_factor: Boolean(organization?.require_two_factor),
    });

    const createForm = useForm({
        name: '',
        slug: '',
    });

    const submitUpdate = (e: React.FormEvent) => {
        e.preventDefault();
        updateForm.patch('/organizations/settings');
    };

    const submitLogo = (e: React.FormEvent) => {
        e.preventDefault();
        if (!logoFile) return;
        setUploadingLogo(true);
        router.post('/organizations/logo', { logo: logoFile } as never, {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => setLogoFile(null),
            onFinish: () => setUploadingLogo(false),
        });
    };

    const submitCreate = (e: React.FormEvent) => {
        e.preventDefault();
        createForm.post('/organizations', {
            onSuccess: () => createForm.reset(),
        });
    };

    return (
        <OrgAdminLayout>
            <Head title={t('orgs.settingsTitle')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('orgs.settingsTitle')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">
                        {organization
                            ? t('orgs.settingsSubtitle')
                            : t(canCreateOrganization ? 'orgs.createOrJoinOrganization' : 'orgs.noOrganization')}
                    </p>
                </div>

                <div className="grid gap-6 lg:grid-cols-2">
                    {organization && (
                        <Card>
                            <CardHeader>
                                <CardTitle className="flex items-center gap-2.5">
                                    {activeIconUrl ? (
                                        <img
                                            src={activeIconUrl}
                                            alt={organization.name}
                                            className="h-7 w-7 rounded-md object-cover border border-[var(--border-default)]"
                                        />
                                    ) : (
                                        <Building2 className="h-5 w-5 text-[var(--accent-fg)]" />
                                    )}
                                    <span>{organization.name}</span>
                                </CardTitle>
                                <CardDescription>/{organization.slug}</CardDescription>
                            </CardHeader>
                            <CardContent className="space-y-6">
                                {canManage && (
                                    <form
                                        onSubmit={submitLogo}
                                        className="flex flex-wrap items-center gap-4 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5"
                                        data-testid="org-logo-form"
                                    >
                                        <div className="flex h-12 w-12 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)]">
                                            {logoPreview ? (
                                                <img
                                                    src={logoPreview}
                                                    alt={organization.name}
                                                    data-testid="org-logo-preview"
                                                    className="h-full w-full object-cover"
                                                />
                                            ) : (
                                                <Building2 className="h-5 w-5 text-[var(--text-muted)]" />
                                            )}
                                        </div>
                                        <div className="min-w-0 flex-1 space-y-1">
                                            <Label htmlFor="org-logo-input" className="text-xs font-semibold">
                                                {t('setup.orgLogoLabel')}
                                            </Label>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('setup.orgLogoHint')}
                                            </p>
                                            <div className="flex flex-wrap items-center gap-2 pt-1">
                                                <label
                                                    htmlFor="org-logo-input"
                                                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-2.5 py-1 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                                                >
                                                    <Upload className="h-3.5 w-3.5" />
                                                    <span>{logoFile ? logoFile.name : t('common.upload')}</span>
                                                </label>
                                                <input
                                                    id="org-logo-input"
                                                    type="file"
                                                    accept="image/png,image/jpeg,image/webp,image/svg+xml"
                                                    className="sr-only"
                                                    data-testid="org-logo-input"
                                                    onChange={(e) => setLogoFile(e.target.files?.[0] ?? null)}
                                                />
                                                {logoFile && (
                                                    <Button
                                                        type="submit"
                                                        size="sm"
                                                        disabled={uploadingLogo}
                                                        data-testid="org-logo-submit"
                                                        className="h-7 text-xs"
                                                    >
                                                        {uploadingLogo ? t('common.saving') : t('common.save')}
                                                    </Button>
                                                )}
                                            </div>
                                            {errors.logo && (
                                                <p className="text-xs text-[var(--danger-fg)]">{errors.logo}</p>
                                            )}
                                        </div>
                                    </form>
                                )}

                                <form onSubmit={submitUpdate} className="space-y-4">
                                    <div className="space-y-1">
                                        <Label htmlFor="org-name">{t('orgs.orgNameLabel')}</Label>
                                        <Input
                                            id="org-name"
                                            disabled={!canManage}
                                            value={updateForm.data.name}
                                            onChange={(e) => updateForm.setData('name', e.target.value)}
                                            required
                                        />
                                        {updateForm.errors.name && (
                                            <p className="text-xs text-[var(--danger-fg)]">{updateForm.errors.name}</p>
                                        )}
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="org-slug">{t('orgs.orgSlugLabel')}</Label>
                                        <Input
                                            id="org-slug"
                                            disabled={!canManage}
                                            value={updateForm.data.slug}
                                            onChange={(e) => updateForm.setData('slug', e.target.value)}
                                            required
                                        />
                                        {updateForm.errors.slug && (
                                            <p className="text-xs text-[var(--danger-fg)]">{updateForm.errors.slug}</p>
                                        )}
                                    </div>
                                    <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                                        <div className="space-y-0.5">
                                            <Label htmlFor="org-require-2fa" className="text-xs font-semibold">
                                                {t('orgs.requireTwoFactorLabel')}
                                            </Label>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('orgs.requireTwoFactorHelp')}
                                            </p>
                                        </div>
                                        <Switch
                                            id="org-require-2fa"
                                            disabled={!canManage}
                                            checked={updateForm.data.require_two_factor}
                                            onCheckedChange={(checked) =>
                                                updateForm.setData('require_two_factor', Boolean(checked))
                                            }
                                            data-testid="org-require-two-factor-switch"
                                        />
                                    </div>
                                    {canManage && (
                                        <Button type="submit" disabled={updateForm.processing}>
                                            {updateForm.processing ? t('common.saving') : t('common.save')}
                                        </Button>
                                    )}
                                </form>
                            </CardContent>
                        </Card>
                    )}

                    {canCreateOrganization && (
                        <Card>
                            <CardHeader>
                                <CardTitle className="flex items-center gap-2">
                                    <Plus className="h-4 w-4 text-[var(--accent-fg)]" />
                                    <span>{t('orgs.createOrgTitle')}</span>
                                </CardTitle>
                            </CardHeader>
                            <CardContent>
                                <form onSubmit={submitCreate} className="space-y-4">
                                    <div className="space-y-1">
                                        <Label htmlFor="new-org-name">{t('orgs.orgNameLabel')}</Label>
                                        <Input
                                            id="new-org-name"
                                            value={createForm.data.name}
                                            onChange={(e) => createForm.setData('name', e.target.value)}
                                            placeholder="Orion Labs"
                                            required
                                        />
                                        {createForm.errors.name && (
                                            <p className="text-xs text-[var(--danger-fg)]">{createForm.errors.name}</p>
                                        )}
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="new-org-slug">{t('orgs.orgSlugLabel')}</Label>
                                        <Input
                                            id="new-org-slug"
                                            value={createForm.data.slug}
                                            onChange={(e) => createForm.setData('slug', e.target.value)}
                                            placeholder="orion-labs"
                                        />
                                        {createForm.errors.slug && (
                                            <p className="text-xs text-[var(--danger-fg)]">{createForm.errors.slug}</p>
                                        )}
                                    </div>
                                    <Button type="submit" variant="outline" disabled={createForm.processing}>
                                        {t('nav.createOrg')}
                                    </Button>
                                </form>
                            </CardContent>
                        </Card>
                    )}
                </div>
            </div>
        </OrgAdminLayout>
    );
}
