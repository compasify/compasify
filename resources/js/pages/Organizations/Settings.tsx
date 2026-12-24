import { Head, router, useForm, usePage } from '@inertiajs/react';
import { Building2, Lock, Plus, Settings as SettingsGear, ShieldCheck, Sparkles, Upload } from 'lucide-react';
import { useEffect, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { type AiProviderConfigSummary, AiProviderSettingsCard } from '@/components/settings/AiProviderSettingsCard';
import {
    SettingsBody,
    SettingsCard,
    SettingsField,
    SettingsNote,
    SettingsPageHeader,
    SettingsSaveBar,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
import { Button, buttonVariants } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { cn } from '@/lib/utils';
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
        <OrgAdminLayout>
            <Head title={t('orgs.aiSettingsTitle')} />
            <SettingsPageHeader
                icon={Sparkles}
                title={t('orgs.aiSettingsTitle')}
                subtitle={t('orgs.aiSettingsSubtitle')}
            />
            <div className="space-y-6">
                {organization && canManage ? (
                    <AiProviderSettingsCard
                        id="ai-settings"
                        scope="organization"
                        initialConfig={aiConfig ?? { ...DEFAULT_ORG_AI_CONFIG, organization_id: organization.id }}
                        canManage={canManage}
                        endpointBase="/organizations/settings/ai"
                    />
                ) : (
                    <SettingsNote icon={Lock}>{t('orgs.aiSettingsForbidden')}</SettingsNote>
                )}
            </div>
        </OrgAdminLayout>
    );
}

function Settings({ organization, iconUrl, canManage, canCreateOrganization }: OrganizationSettingsProps) {
    const { t } = useTranslation();
    const { props } = usePage<SharedPageProps>();
    const activeIconUrl = props.auth.activeOrganization?.icon_url || iconUrl || null;
    const errors = props.errors ?? {};

    const [logoFile, setLogoFile] = useState<File | null>(null);
    const [logoPreview, setLogoPreview] = useState<string | null>(activeIconUrl);
    const [uploadingLogo, setUploadingLogo] = useState(false);
    const [creating, setCreating] = useState(false);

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

    const savedProfile = {
        name: organization?.name ?? '',
        slug: organization?.slug ?? '',
        require_two_factor: Boolean(organization?.require_two_factor),
    };
    const isDirty =
        updateForm.data.name !== savedProfile.name ||
        updateForm.data.slug !== savedProfile.slug ||
        updateForm.data.require_two_factor !== savedProfile.require_two_factor;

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

    return (
        <OrgAdminLayout>
            <Head title={t('orgs.settingsTitle')} />
            <SettingsPageHeader
                icon={SettingsGear}
                title={t('orgs.settingsTitle')}
                subtitle={organization ? t('orgs.settingsSubtitle') : undefined}
                actions={
                    organization &&
                    canCreateOrganization && (
                        <Button type="button" size="sm" variant="outline" onClick={() => setCreating(true)}>
                            <Plus className="h-4 w-4" />
                            {t('nav.createOrg')}
                        </Button>
                    )
                }
            />

            {organization ? (
                <SettingsCard>
                    <div className="flex items-center gap-4 px-5 py-4">
                        <div className="flex size-12 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-subtle)]">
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
                        {canManage ? (
                            <form
                                onSubmit={submitLogo}
                                className="flex min-w-0 flex-1 flex-wrap items-center justify-between gap-x-4 gap-y-3"
                                data-testid="org-logo-form"
                            >
                                <div className="min-w-0 flex-1 basis-48">
                                    <Label
                                        htmlFor="org-logo-input"
                                        className="text-sm font-medium tracking-normal text-[var(--text-primary)]"
                                    >
                                        {t('setup.orgLogoLabel')}
                                    </Label>
                                    <p className="mt-0.5 text-xs text-[var(--text-muted)]">{t('setup.orgLogoHint')}</p>
                                    {errors.logo && (
                                        <p role="alert" className="mt-1 text-xs text-[var(--danger-fg)]">
                                            {errors.logo}
                                        </p>
                                    )}
                                </div>
                                <div className="flex min-w-0 flex-wrap items-center gap-2">
                                    <input
                                        id="org-logo-input"
                                        type="file"
                                        accept="image/png,image/jpeg,image/webp,image/svg+xml"
                                        className="peer sr-only"
                                        data-testid="org-logo-input"
                                        onChange={(e) => setLogoFile(e.target.files?.[0] ?? null)}
                                    />
                                    <label
                                        htmlFor="org-logo-input"
                                        className={cn(
                                            buttonVariants({ variant: 'outline', size: 'sm' }),
                                            'min-w-0 peer-focus-visible:ring-2 peer-focus-visible:ring-[var(--focus-ring)]',
                                        )}
                                    >
                                        <Upload className="h-3.5 w-3.5 shrink-0" />
                                        <span className="max-w-40 truncate">
                                            {logoFile ? logoFile.name : t('common.upload')}
                                        </span>
                                    </label>
                                    {logoFile && (
                                        <Button
                                            type="submit"
                                            size="sm"
                                            disabled={uploadingLogo}
                                            data-testid="org-logo-submit"
                                        >
                                            {uploadingLogo ? t('common.saving') : t('common.save')}
                                        </Button>
                                    )}
                                </div>
                            </form>
                        ) : (
                            <div className="min-w-0">
                                <p className="text-sm font-medium wrap-anywhere">{organization.name}</p>
                                <p className="text-xs text-[var(--text-muted)] wrap-anywhere">/{organization.slug}</p>
                            </div>
                        )}
                    </div>

                    <form onSubmit={submitUpdate}>
                        <SettingsBody className="grid gap-4 space-y-0 border-t border-[var(--border-subtle)] pt-5 sm:grid-cols-2">
                            <SettingsField id="org-name" label={t('orgs.orgNameLabel')} error={updateForm.errors.name}>
                                <Input
                                    id="org-name"
                                    disabled={!canManage}
                                    value={updateForm.data.name}
                                    onChange={(e) => updateForm.setData('name', e.target.value)}
                                    required
                                />
                            </SettingsField>
                            <SettingsField id="org-slug" label={t('orgs.orgSlugLabel')} error={updateForm.errors.slug}>
                                <Input
                                    id="org-slug"
                                    disabled={!canManage}
                                    value={updateForm.data.slug}
                                    onChange={(e) => updateForm.setData('slug', e.target.value)}
                                    required
                                />
                            </SettingsField>
                        </SettingsBody>
                        <SettingsToggle
                            id="org-require-2fa"
                            icon={ShieldCheck}
                            label={t('orgs.requireTwoFactorLabel')}
                            description={t('orgs.requireTwoFactorHelp')}
                            disabled={!canManage}
                            checked={updateForm.data.require_two_factor}
                            onCheckedChange={(checked) => updateForm.setData('require_two_factor', checked)}
                            data-testid="org-require-two-factor-switch"
                        />
                        {canManage && (
                            <SettingsSaveBar
                                dirty={isDirty}
                                processing={updateForm.processing}
                                onDiscard={() => {
                                    updateForm.setData(savedProfile);
                                    updateForm.clearErrors();
                                }}
                            />
                        )}
                    </form>
                </SettingsCard>
            ) : (
                <EmptyState
                    variant="generic"
                    title={t('orgs.noOrganizationTitle')}
                    description={t(canCreateOrganization ? 'orgs.createOrJoinOrganization' : 'orgs.noOrganization')}
                    actionLabel={canCreateOrganization ? t('nav.createOrg') : undefined}
                    onAction={canCreateOrganization ? () => setCreating(true) : undefined}
                />
            )}

            {canCreateOrganization && <CreateOrganizationDialog open={creating} onOpenChange={setCreating} />}
        </OrgAdminLayout>
    );
}

function CreateOrganizationDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
    const { t } = useTranslation();
    const form = useForm({
        name: '',
        slug: '',
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/organizations', {
            onSuccess: () => {
                form.reset();
                onOpenChange(false);
            },
        });
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('orgs.createOrgTitle')}</DialogTitle>
                    </DialogHeader>
                }
            >
                <form onSubmit={submit} className="space-y-4">
                    <SettingsField id="new-org-name" label={t('orgs.orgNameLabel')} error={form.errors.name}>
                        <Input
                            id="new-org-name"
                            value={form.data.name}
                            onChange={(e) => form.setData('name', e.target.value)}
                            placeholder="Orion Labs"
                            required
                        />
                    </SettingsField>
                    <SettingsField id="new-org-slug" label={t('orgs.orgSlugLabel')} error={form.errors.slug}>
                        <Input
                            id="new-org-slug"
                            value={form.data.slug}
                            onChange={(e) => form.setData('slug', e.target.value)}
                            placeholder="orion-labs"
                        />
                    </SettingsField>
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={form.processing}>
                            {t('nav.createOrg')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
