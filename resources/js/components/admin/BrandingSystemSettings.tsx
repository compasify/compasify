import { router } from '@inertiajs/react';
import { RotateCcw, Trash2, Upload } from 'lucide-react';
import { useEffect, useState } from 'react';
import { CompasifyLogo } from '@/components/icons/JiraIcons';
import {
    SettingsBody,
    SettingsCard,
    SettingsField,
    SettingsRow,
    SettingsRows,
    SettingsSaveBar,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

export interface SystemBrandingSettingsDto {
    app_name: string | null;
    effective_app_name: string;
    app_tagline: string | null;
    logo_light_url: string | null;
    logo_dark_url: string | null;
    logo_mark_url: string | null;
    favicon_url: string | null;
    brand_accent_color: string | null;
    login_welcome_message: string | null;
    show_powered_by: boolean;
}

const ACCENT_PRESETS = [
    { key: 'default', hex: null },
    { key: 'indigo', hex: '#4F46E5' },
    { key: 'violet', hex: '#7C3AED' },
    { key: 'emerald', hex: '#059669' },
    { key: 'teal', hex: '#0D9488' },
    { key: 'rose', hex: '#E11D48' },
    { key: 'amber', hex: '#D97706' },
    { key: 'slate', hex: '#334155' },
] as const;

type AssetSlot = 'logo-light' | 'logo-dark' | 'logo-mark' | 'favicon';

function AssetUploadRow({
    slot,
    title,
    description,
    currentUrl,
    accept,
    darkPreview = false,
}: {
    slot: AssetSlot;
    title: string;
    description: string;
    currentUrl: string | null;
    accept: string;
    darkPreview?: boolean;
}) {
    const { t } = useTranslation();
    const [selectedFile, setSelectedFile] = useState<File | null>(null);
    const [previewUrl, setPreviewUrl] = useState<string | null>(currentUrl);
    const [uploading, setUploading] = useState(false);
    const [removing, setRemoving] = useState(false);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        if (!selectedFile) {
            setPreviewUrl(currentUrl);
            return;
        }
        const obj = URL.createObjectURL(selectedFile);
        setPreviewUrl(obj);
        return () => URL.revokeObjectURL(obj);
    }, [selectedFile, currentUrl]);

    function handleUpload() {
        if (!selectedFile) return;
        setError(null);
        setUploading(true);
        router.post(`/admin/system-settings/branding-assets/${slot}`, { file: selectedFile } as never, {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => setSelectedFile(null),
            onError: (errs) => setError(errs.file || errs.logo || Object.values(errs)[0] || null),
            onFinish: () => setUploading(false),
        });
    }

    function handleReset() {
        setError(null);
        setRemoving(true);
        router.delete(`/admin/system-settings/branding-assets/${slot}`, {
            preserveScroll: true,
            onSuccess: () => setSelectedFile(null),
            onFinish: () => setRemoving(false),
        });
    }

    return (
        <SettingsRow
            data-testid={`branding-asset-${slot}`}
            media={
                // Each logo is made for one background, so the preview keeps it whatever theme is active.
                <div
                    className={cn(
                        'flex h-14 w-24 shrink-0 items-center justify-center rounded-md border border-[var(--border-default)] p-2',
                        darkPreview ? 'bg-[#1D2125]' : 'bg-[#FFFFFF]',
                    )}
                >
                    {previewUrl ? (
                        <img
                            src={previewUrl}
                            alt={title}
                            className={cn('object-contain', slot === 'favicon' ? 'size-8' : 'max-h-full max-w-full')}
                        />
                    ) : (
                        <span
                            className={cn(
                                'text-center text-[10px] leading-tight',
                                darkPreview ? 'text-[#8C9BAB]' : 'text-[#626F86]',
                            )}
                        >
                            {t('systemSettings.branding.usingDefaultAsset')}
                        </span>
                    )}
                </div>
            }
            title={title}
            description={description}
            actions={
                <>
                    <Input
                        type="file"
                        accept={accept}
                        aria-label={title}
                        onChange={(e) => {
                            setError(null);
                            setSelectedFile(e.target.files?.[0] ?? null);
                        }}
                        className="w-56 max-w-full cursor-pointer text-xs file:mr-2 file:rounded file:border-0 file:bg-[var(--bg-subtle)] file:px-2 file:py-1 file:text-xs file:font-medium file:text-[var(--text-primary)]"
                    />
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        disabled={!selectedFile || uploading || removing}
                        onClick={handleUpload}
                        data-testid={`branding-upload-${slot}`}
                    >
                        <Upload className="size-3.5" />
                        {uploading ? t('common.saving') : t('systemSettings.branding.uploadAsset')}
                    </Button>
                    {currentUrl && (
                        <Button
                            type="button"
                            size="icon"
                            variant="ghost"
                            disabled={uploading || removing}
                            onClick={handleReset}
                            title={t('systemSettings.branding.resetAsset')}
                            aria-label={`${t('systemSettings.branding.resetAsset')}: ${title}`}
                            className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                            data-testid={`branding-reset-${slot}`}
                        >
                            <Trash2 className="size-4" />
                        </Button>
                    )}
                </>
            }
        >
            {error && (
                <p role="alert" className="mt-2 text-xs text-[var(--danger-fg)]">
                    {error}
                </p>
            )}
        </SettingsRow>
    );
}

export function BrandingSystemSettings({ branding }: { branding: SystemBrandingSettingsDto }) {
    const { t } = useTranslation();

    const [appName, setAppName] = useState(branding.app_name ?? '');
    const [appTagline, setAppTagline] = useState(branding.app_tagline ?? '');
    const [brandAccentColor, setBrandAccentColor] = useState(branding.brand_accent_color ?? '');
    const [loginWelcomeMessage, setLoginWelcomeMessage] = useState(branding.login_welcome_message ?? '');
    const [showPoweredBy, setShowPoweredBy] = useState(branding.show_powered_by);
    const [saving, setSaving] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    useEffect(() => {
        setAppName(branding.app_name ?? '');
        setAppTagline(branding.app_tagline ?? '');
        setBrandAccentColor(branding.brand_accent_color ?? '');
        setLoginWelcomeMessage(branding.login_welcome_message ?? '');
        setShowPoweredBy(branding.show_powered_by);
    }, [branding]);

    const isDirty =
        appName !== (branding.app_name ?? '') ||
        appTagline !== (branding.app_tagline ?? '') ||
        brandAccentColor !== (branding.brand_accent_color ?? '') ||
        loginWelcomeMessage !== (branding.login_welcome_message ?? '') ||
        showPoweredBy !== branding.show_powered_by;

    function resetForm() {
        setAppName(branding.app_name ?? '');
        setAppTagline(branding.app_tagline ?? '');
        setBrandAccentColor(branding.brand_accent_color ?? '');
        setLoginWelcomeMessage(branding.login_welcome_message ?? '');
        setShowPoweredBy(branding.show_powered_by);
        setErrors({});
    }

    function handleSubmit(event: React.FormEvent) {
        event.preventDefault();
        setErrors({});
        setSaving(true);
        router.patch(
            '/admin/system-settings',
            {
                app_name: appName.trim() || null,
                app_tagline: appTagline.trim() || null,
                brand_accent_color: brandAccentColor.trim() || null,
                login_welcome_message: loginWelcomeMessage.trim() || null,
                show_powered_by: showPoweredBy,
            } as never,
            {
                preserveScroll: true,
                preserveState: true,
                onError: (errs) => setErrors(errs),
                onFinish: () => setSaving(false),
            },
        );
    }

    const previewName = appName.trim() || branding.effective_app_name || 'Compasify';
    const previewColor = /^#[0-9a-fA-F]{6}$/.test(brandAccentColor.trim()) ? brandAccentColor.trim() : '#0C66E4';

    return (
        <div className="space-y-6">
            <form onSubmit={handleSubmit}>
                <SettingsCard title={t('systemSettings.branding.identityTitle')}>
                    <SettingsBody>
                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField
                                id="branding-app-name"
                                label={t('systemSettings.branding.appNameLabel')}
                                hint={t('systemSettings.branding.appNameHelp')}
                                error={errors.app_name}
                            >
                                <Input
                                    id="branding-app-name"
                                    value={appName}
                                    onChange={(e) => setAppName(e.target.value)}
                                    placeholder="Compasify"
                                    maxLength={100}
                                />
                            </SettingsField>
                            <SettingsField
                                id="branding-app-tagline"
                                label={t('systemSettings.branding.taglineLabel')}
                                hint={t('systemSettings.branding.taglineHelp')}
                                error={errors.app_tagline}
                            >
                                <Input
                                    id="branding-app-tagline"
                                    value={appTagline}
                                    onChange={(e) => setAppTagline(e.target.value)}
                                    placeholder={t('systemSettings.branding.taglinePlaceholder')}
                                    maxLength={240}
                                />
                            </SettingsField>
                        </div>

                        <SettingsField
                            id="branding-login-message"
                            label={t('systemSettings.branding.loginWelcomeLabel')}
                            hint={t('systemSettings.branding.loginWelcomeHelp')}
                            error={errors.login_welcome_message}
                        >
                            <Textarea
                                id="branding-login-message"
                                rows={3}
                                value={loginWelcomeMessage}
                                onChange={(e) => setLoginWelcomeMessage(e.target.value)}
                                placeholder={t('systemSettings.branding.loginWelcomePlaceholder')}
                                maxLength={1000}
                            />
                        </SettingsField>

                        <SettingsField
                            id="branding-accent-color"
                            label={t('systemSettings.branding.accentTitle')}
                            hint={t('systemSettings.branding.accentDesc')}
                            error={errors.brand_accent_color}
                        >
                            <div className="flex flex-wrap items-center gap-2">
                                <input
                                    type="color"
                                    aria-label={t('systemSettings.branding.accentCustomLabel')}
                                    value={previewColor}
                                    onChange={(e) => setBrandAccentColor(e.target.value.toUpperCase())}
                                    className="h-9 w-11 cursor-pointer rounded-md border border-[var(--border-default)] bg-transparent p-0.5"
                                />
                                <Input
                                    id="branding-accent-color"
                                    value={brandAccentColor}
                                    onChange={(e) => setBrandAccentColor(e.target.value)}
                                    placeholder="#0C66E4"
                                    maxLength={16}
                                    className="w-36 font-mono text-xs"
                                />
                                {brandAccentColor.trim() !== '' && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        onClick={() => setBrandAccentColor('')}
                                    >
                                        <RotateCcw className="size-3.5" />
                                        {t('systemSettings.branding.resetColor')}
                                    </Button>
                                )}
                            </div>
                            <div className="flex flex-wrap gap-2 py-1">
                                {ACCENT_PRESETS.map((preset) => {
                                    const selected = (brandAccentColor.trim() || null) === preset.hex;
                                    return (
                                        <button
                                            key={preset.key}
                                            type="button"
                                            aria-pressed={selected}
                                            onClick={() => setBrandAccentColor(preset.hex ?? '')}
                                            className={cn(
                                                'inline-flex h-8 cursor-pointer items-center gap-2 rounded-md border px-2.5 text-xs font-medium transition-colors focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none',
                                                selected
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]',
                                            )}
                                        >
                                            <span
                                                className="size-3.5 rounded-full border border-[var(--border-default)]"
                                                style={{ backgroundColor: preset.hex ?? '#0C66E4' }}
                                            />
                                            {t(`systemSettings.branding.accentPresets.${preset.key}`)}
                                        </button>
                                    );
                                })}
                            </div>
                        </SettingsField>
                    </SettingsBody>

                    <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border-subtle)] px-5 py-3.5">
                        <CompasifyLogo
                            size="md"
                            showWordmark
                            appName={previewName}
                            logoLightUrl={branding.logo_light_url}
                            logoDarkUrl={branding.logo_dark_url}
                            logoMarkUrl={branding.logo_mark_url}
                        />
                        <span
                            className="inline-flex items-center rounded-md px-2.5 py-1 text-xs font-medium text-white"
                            style={{ backgroundColor: previewColor }}
                        >
                            {t('systemSettings.branding.livePreviewBadge')}
                        </span>
                    </div>

                    <SettingsToggle
                        id="branding-show-powered-by"
                        label={t('systemSettings.branding.showPoweredByLabel')}
                        description={t('systemSettings.branding.showPoweredByHelp')}
                        checked={showPoweredBy}
                        onCheckedChange={setShowPoweredBy}
                    />
                    <SettingsSaveBar
                        dirty={isDirty}
                        processing={saving}
                        onDiscard={resetForm}
                        data-testid="save-branding-settings"
                    />
                </SettingsCard>
            </form>

            <SettingsCard
                title={t('systemSettings.branding.assetsTitle')}
                description={t('systemSettings.branding.assetsDesc')}
            >
                <SettingsRows>
                    <AssetUploadRow
                        slot="logo-light"
                        title={t('systemSettings.branding.logoLightTitle')}
                        description={t('systemSettings.branding.logoLightDesc')}
                        currentUrl={branding.logo_light_url}
                        accept="image/png,image/jpeg,image/webp,image/svg+xml,image/gif"
                    />
                    <AssetUploadRow
                        slot="logo-dark"
                        title={t('systemSettings.branding.logoDarkTitle')}
                        description={t('systemSettings.branding.logoDarkDesc')}
                        currentUrl={branding.logo_dark_url}
                        accept="image/png,image/jpeg,image/webp,image/svg+xml,image/gif"
                        darkPreview
                    />
                    <AssetUploadRow
                        slot="logo-mark"
                        title={t('systemSettings.branding.logoMarkTitle')}
                        description={t('systemSettings.branding.logoMarkDesc')}
                        currentUrl={branding.logo_mark_url}
                        accept="image/png,image/jpeg,image/webp,image/svg+xml,image/gif"
                    />
                    <AssetUploadRow
                        slot="favicon"
                        title={t('systemSettings.branding.faviconTitle')}
                        description={t('systemSettings.branding.faviconDesc')}
                        currentUrl={branding.favicon_url}
                        accept="image/x-icon,image/vnd.microsoft.icon,image/svg+xml,image/png,.ico"
                    />
                </SettingsRows>
            </SettingsCard>
        </div>
    );
}
