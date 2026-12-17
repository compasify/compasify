import { router } from '@inertiajs/react';
import { Image as ImageIcon, Palette, RotateCcw, Sparkles, Trash2, Upload } from 'lucide-react';
import { useEffect, useState } from 'react';
import { CompasifyLogo } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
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

const ACCENT_PRESETS: { name: string; hex: string | null }[] = [
    { name: 'Default Blue', hex: null },
    { name: 'Indigo', hex: '#4F46E5' },
    { name: 'Violet', hex: '#7C3AED' },
    { name: 'Emerald', hex: '#059669' },
    { name: 'Teal', hex: '#0D9488' },
    { name: 'Rose', hex: '#E11D48' },
    { name: 'Amber', hex: '#D97706' },
    { name: 'Slate', hex: '#334155' },
];

type AssetSlot = 'logo-light' | 'logo-dark' | 'logo-mark' | 'favicon';

function AssetUploadCard({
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
        <div
            data-testid={`branding-asset-${slot}`}
            className="flex flex-col justify-between gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4"
        >
            <div className="space-y-1">
                <p className="text-sm font-medium text-[var(--text-primary)]">{title}</p>
                <p className="text-xs leading-relaxed text-[var(--text-muted)]">{description}</p>
            </div>

            <div
                className={cn(
                    'flex h-20 items-center justify-center rounded-md border border-dashed border-[var(--border-default)] p-3',
                    darkPreview ? 'bg-[#1D2125]' : 'bg-[#FFFFFF]',
                )}
            >
                {previewUrl ? (
                    <img
                        src={previewUrl}
                        alt={title}
                        className={cn('object-contain', slot === 'favicon' ? 'h-8 w-8' : 'max-h-12 max-w-[180px]')}
                    />
                ) : (
                    <span className={cn('text-xs', darkPreview ? 'text-[#8C9BAB]' : 'text-[#626F86]')}>
                        {t('systemSettings.branding.usingDefaultAsset')}
                    </span>
                )}
            </div>

            <div className="space-y-2">
                <Input
                    type="file"
                    accept={accept}
                    aria-label={title}
                    onChange={(e) => {
                        setError(null);
                        setSelectedFile(e.target.files?.[0] ?? null);
                    }}
                    className="h-9 cursor-pointer text-xs file:mr-2 file:rounded file:border-0 file:bg-[var(--bg-subtle)] file:px-2 file:py-1 file:text-xs file:font-medium"
                />
                {error && (
                    <p role="alert" className="text-xs text-[var(--danger-fg)]">
                        {error}
                    </p>
                )}
                <div className="flex flex-wrap items-center gap-2">
                    <Button
                        type="button"
                        size="sm"
                        disabled={!selectedFile || uploading || removing}
                        onClick={handleUpload}
                        data-testid={`branding-upload-${slot}`}
                    >
                        <Upload className="size-3.5" />
                        <span>{uploading ? t('common.saving') : t('systemSettings.branding.uploadAsset')}</span>
                    </Button>
                    {currentUrl && (
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            disabled={uploading || removing}
                            onClick={handleReset}
                            data-testid={`branding-reset-${slot}`}
                        >
                            <Trash2 className="size-3.5" />
                            <span>{t('systemSettings.branding.resetAsset')}</span>
                        </Button>
                    )}
                </div>
            </div>
        </div>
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
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <ImageIcon className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.branding.assetsTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.branding.assetsDesc')}</CardDescription>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] px-4 py-3">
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

                    <div className="grid gap-4 sm:grid-cols-2">
                        <AssetUploadCard
                            slot="logo-light"
                            title={t('systemSettings.branding.logoLightTitle')}
                            description={t('systemSettings.branding.logoLightDesc')}
                            currentUrl={branding.logo_light_url}
                            accept="image/png,image/jpeg,image/webp,image/svg+xml,image/gif"
                        />
                        <AssetUploadCard
                            slot="logo-dark"
                            title={t('systemSettings.branding.logoDarkTitle')}
                            description={t('systemSettings.branding.logoDarkDesc')}
                            currentUrl={branding.logo_dark_url}
                            accept="image/png,image/jpeg,image/webp,image/svg+xml,image/gif"
                            darkPreview
                        />
                        <AssetUploadCard
                            slot="logo-mark"
                            title={t('systemSettings.branding.logoMarkTitle')}
                            description={t('systemSettings.branding.logoMarkDesc')}
                            currentUrl={branding.logo_mark_url}
                            accept="image/png,image/jpeg,image/webp,image/svg+xml,image/gif"
                        />
                        <AssetUploadCard
                            slot="favicon"
                            title={t('systemSettings.branding.faviconTitle')}
                            description={t('systemSettings.branding.faviconDesc')}
                            currentUrl={branding.favicon_url}
                            accept="image/x-icon,image/vnd.microsoft.icon,image/svg+xml,image/png,.ico"
                        />
                    </div>
                </CardContent>
            </Card>

            <form onSubmit={handleSubmit} className="space-y-6">
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Sparkles className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('systemSettings.branding.identityTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('systemSettings.branding.identityDesc')}</CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="grid gap-4 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="branding-app-name">{t('systemSettings.branding.appNameLabel')}</Label>
                                <Input
                                    id="branding-app-name"
                                    value={appName}
                                    onChange={(e) => setAppName(e.target.value)}
                                    placeholder="Compasify"
                                    maxLength={100}
                                />
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('systemSettings.branding.appNameHelp')}
                                </p>
                                {errors.app_name && (
                                    <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                        {errors.app_name}
                                    </p>
                                )}
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="branding-app-tagline">
                                    {t('systemSettings.branding.taglineLabel')}
                                </Label>
                                <Input
                                    id="branding-app-tagline"
                                    value={appTagline}
                                    onChange={(e) => setAppTagline(e.target.value)}
                                    placeholder={t('systemSettings.branding.taglinePlaceholder')}
                                    maxLength={240}
                                />
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('systemSettings.branding.taglineHelp')}
                                </p>
                                {errors.app_tagline && (
                                    <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                        {errors.app_tagline}
                                    </p>
                                )}
                            </div>
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="branding-login-message">
                                {t('systemSettings.branding.loginWelcomeLabel')}
                            </Label>
                            <Textarea
                                id="branding-login-message"
                                rows={3}
                                value={loginWelcomeMessage}
                                onChange={(e) => setLoginWelcomeMessage(e.target.value)}
                                placeholder={t('systemSettings.branding.loginWelcomePlaceholder')}
                                maxLength={1000}
                            />
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('systemSettings.branding.loginWelcomeHelp')}
                            </p>
                            {errors.login_welcome_message && (
                                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                    {errors.login_welcome_message}
                                </p>
                            )}
                        </div>

                        <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                            <div className="space-y-1">
                                <Label htmlFor="branding-show-powered-by" className="text-sm font-medium">
                                    {t('systemSettings.branding.showPoweredByLabel')}
                                </Label>
                                <p className="text-xs leading-relaxed text-[var(--text-muted)]">
                                    {t('systemSettings.branding.showPoweredByHelp')}
                                </p>
                            </div>
                            <Switch
                                id="branding-show-powered-by"
                                checked={showPoweredBy}
                                onCheckedChange={setShowPoweredBy}
                            />
                        </div>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Palette className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('systemSettings.branding.accentTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('systemSettings.branding.accentDesc')}</CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="flex flex-wrap gap-2">
                            {ACCENT_PRESETS.map((preset) => {
                                const selected = (brandAccentColor.trim() || null) === preset.hex;
                                const swatch = preset.hex ?? '#0C66E4';
                                return (
                                    <button
                                        key={preset.name}
                                        type="button"
                                        onClick={() => setBrandAccentColor(preset.hex ?? '')}
                                        className={cn(
                                            'inline-flex items-center gap-2 rounded-md border px-2.5 py-1.5 text-xs font-medium transition-all cursor-pointer',
                                            selected
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)] ring-1 ring-[var(--accent-primary)]/30'
                                                : 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]',
                                        )}
                                    >
                                        <span
                                            className="size-3.5 rounded-full border border-black/15"
                                            style={{ backgroundColor: swatch }}
                                        />
                                        <span>{preset.name}</span>
                                    </button>
                                );
                            })}
                        </div>

                        <div className="flex flex-wrap items-center gap-3">
                            <div className="flex items-center gap-2">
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
                            </div>
                            {brandAccentColor.trim() !== '' && (
                                <Button type="button" size="sm" variant="ghost" onClick={() => setBrandAccentColor('')}>
                                    <RotateCcw className="size-3.5" />
                                    <span>{t('systemSettings.branding.resetColor')}</span>
                                </Button>
                            )}
                        </div>
                        {errors.brand_accent_color && (
                            <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                {errors.brand_accent_color}
                            </p>
                        )}
                    </CardContent>

                    <div className="flex flex-wrap items-center justify-between gap-3 rounded-b-lg border-t border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-5 py-3">
                        <span className="text-xs text-[var(--text-muted)]">
                            {isDirty ? t('systemSettings.actions.unsavedHint') : '\u00A0'}
                        </span>
                        <div className="flex items-center gap-2">
                            {isDirty && (
                                <Button type="button" size="sm" variant="ghost" onClick={resetForm} disabled={saving}>
                                    {t('systemSettings.actions.discard')}
                                </Button>
                            )}
                            <Button
                                type="submit"
                                size="sm"
                                disabled={saving || !isDirty}
                                data-testid="save-branding-settings"
                            >
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </div>
                </Card>
            </form>
        </div>
    );
}
