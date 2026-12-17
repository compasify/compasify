import { router } from '@inertiajs/react';
import { AlertTriangle, Info, Link2, Megaphone, ShieldAlert } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

export interface SystemAnnouncementSettingsDto {
    announcement_enabled: boolean;
    announcement_level: 'info' | 'warning' | 'danger';
    announcement_message: string | null;
    announcement_link_url: string | null;
    announcement_link_label: string | null;
    announcement_dismissible: boolean;
    guides_url: string | null;
    effective_guides_url: string;
    support_url: string | null;
    support_email: string | null;
    terms_url: string | null;
    privacy_url: string | null;
}

export function AnnouncementAndLinksSettings({ settings }: { settings: SystemAnnouncementSettingsDto }) {
    const { t } = useTranslation();

    const [enabled, setEnabled] = useState(settings.announcement_enabled);
    const [level, setLevel] = useState<'info' | 'warning' | 'danger'>(settings.announcement_level || 'info');
    const [message, setMessage] = useState(settings.announcement_message ?? '');
    const [linkUrl, setLinkUrl] = useState(settings.announcement_link_url ?? '');
    const [linkLabel, setLinkLabel] = useState(settings.announcement_link_label ?? '');
    const [dismissible, setDismissible] = useState(settings.announcement_dismissible);

    const [guidesUrl, setGuidesUrl] = useState(settings.guides_url ?? '');
    const [supportUrl, setSupportUrl] = useState(settings.support_url ?? '');
    const [supportEmail, setSupportEmail] = useState(settings.support_email ?? '');
    const [termsUrl, setTermsUrl] = useState(settings.terms_url ?? '');
    const [privacyUrl, setPrivacyUrl] = useState(settings.privacy_url ?? '');

    const [saving, setSaving] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    useEffect(() => {
        setEnabled(settings.announcement_enabled);
        setLevel(settings.announcement_level || 'info');
        setMessage(settings.announcement_message ?? '');
        setLinkUrl(settings.announcement_link_url ?? '');
        setLinkLabel(settings.announcement_link_label ?? '');
        setDismissible(settings.announcement_dismissible);
        setGuidesUrl(settings.guides_url ?? '');
        setSupportUrl(settings.support_url ?? '');
        setSupportEmail(settings.support_email ?? '');
        setTermsUrl(settings.terms_url ?? '');
        setPrivacyUrl(settings.privacy_url ?? '');
    }, [settings]);

    const isDirty =
        enabled !== settings.announcement_enabled ||
        level !== (settings.announcement_level || 'info') ||
        message !== (settings.announcement_message ?? '') ||
        linkUrl !== (settings.announcement_link_url ?? '') ||
        linkLabel !== (settings.announcement_link_label ?? '') ||
        dismissible !== settings.announcement_dismissible ||
        guidesUrl !== (settings.guides_url ?? '') ||
        supportUrl !== (settings.support_url ?? '') ||
        supportEmail !== (settings.support_email ?? '') ||
        termsUrl !== (settings.terms_url ?? '') ||
        privacyUrl !== (settings.privacy_url ?? '');

    function resetForm() {
        setEnabled(settings.announcement_enabled);
        setLevel(settings.announcement_level || 'info');
        setMessage(settings.announcement_message ?? '');
        setLinkUrl(settings.announcement_link_url ?? '');
        setLinkLabel(settings.announcement_link_label ?? '');
        setDismissible(settings.announcement_dismissible);
        setGuidesUrl(settings.guides_url ?? '');
        setSupportUrl(settings.support_url ?? '');
        setSupportEmail(settings.support_email ?? '');
        setTermsUrl(settings.terms_url ?? '');
        setPrivacyUrl(settings.privacy_url ?? '');
        setErrors({});
    }

    function handleSubmit(event: React.FormEvent) {
        event.preventDefault();
        setErrors({});
        setSaving(true);
        router.patch(
            '/admin/system-settings',
            {
                announcement_enabled: enabled,
                announcement_level: level,
                announcement_message: message.trim() || null,
                announcement_link_url: linkUrl.trim() || null,
                announcement_link_label: linkLabel.trim() || null,
                announcement_dismissible: dismissible,
                guides_url: guidesUrl.trim() || null,
                support_url: supportUrl.trim() || null,
                support_email: supportEmail.trim() || null,
                terms_url: termsUrl.trim() || null,
                privacy_url: privacyUrl.trim() || null,
            } as never,
            {
                preserveScroll: true,
                preserveState: true,
                onError: (errs) => setErrors(errs),
                onFinish: () => setSaving(false),
            },
        );
    }

    const levels: { value: 'info' | 'warning' | 'danger'; label: string; icon: typeof Info; previewClass: string }[] = [
        {
            value: 'info',
            label: t('systemSettings.announcements.levelInfo'),
            icon: Info,
            previewClass: 'border-[var(--info-fg)]/20 bg-[var(--info-bg)] text-[var(--info-fg)]',
        },
        {
            value: 'warning',
            label: t('systemSettings.announcements.levelWarning'),
            icon: AlertTriangle,
            previewClass: 'border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] text-[var(--warning-fg)]',
        },
        {
            value: 'danger',
            label: t('systemSettings.announcements.levelDanger'),
            icon: ShieldAlert,
            previewClass: 'border-[var(--danger-fg)]/25 bg-[var(--danger-bg)] text-[var(--danger-fg)]',
        },
    ];

    const currentLevel = levels.find((item) => item.value === level) ?? levels[0];
    const PreviewIcon = currentLevel.icon;

    return (
        <form onSubmit={handleSubmit} className="space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Megaphone className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.announcements.bannerTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.announcements.bannerDesc')}</CardDescription>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                        <div className="space-y-1">
                            <Label htmlFor="announcement-enabled" className="text-sm font-medium">
                                {t('systemSettings.announcements.enableLabel')}
                            </Label>
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('systemSettings.announcements.enableHelp')}
                            </p>
                        </div>
                        <Switch id="announcement-enabled" checked={enabled} onCheckedChange={setEnabled} />
                    </div>

                    <div className="space-y-2">
                        <Label>{t('systemSettings.announcements.levelLabel')}</Label>
                        <div className="grid gap-2 sm:grid-cols-3">
                            {levels.map((item) => {
                                const Icon = item.icon;
                                const active = level === item.value;
                                return (
                                    <button
                                        key={item.value}
                                        type="button"
                                        onClick={() => setLevel(item.value)}
                                        className={cn(
                                            'flex items-center gap-2 rounded-md border px-3 py-2 text-xs font-medium transition-all cursor-pointer',
                                            active
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]',
                                        )}
                                    >
                                        <Icon className="size-3.5 shrink-0" />
                                        <span>{item.label}</span>
                                    </button>
                                );
                            })}
                        </div>
                    </div>

                    <div className="space-y-1.5">
                        <Label htmlFor="announcement-message">{t('systemSettings.announcements.messageLabel')}</Label>
                        <Textarea
                            id="announcement-message"
                            rows={2}
                            value={message}
                            onChange={(e) => setMessage(e.target.value)}
                            placeholder={t('systemSettings.announcements.messagePlaceholder')}
                            maxLength={1000}
                        />
                        {errors.announcement_message && (
                            <p className="text-xs text-[var(--danger-fg)]">{errors.announcement_message}</p>
                        )}
                    </div>

                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label htmlFor="announcement-link-url">
                                {t('systemSettings.announcements.linkUrlLabel')}
                            </Label>
                            <Input
                                id="announcement-link-url"
                                value={linkUrl}
                                onChange={(e) => setLinkUrl(e.target.value)}
                                placeholder="https://status.example.com"
                                maxLength={500}
                            />
                            {errors.announcement_link_url && (
                                <p className="text-xs text-[var(--danger-fg)]">{errors.announcement_link_url}</p>
                            )}
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="announcement-link-label">
                                {t('systemSettings.announcements.linkLabel')}
                            </Label>
                            <Input
                                id="announcement-link-label"
                                value={linkLabel}
                                onChange={(e) => setLinkLabel(e.target.value)}
                                placeholder={t('systemBanner.learnMore')}
                                maxLength={120}
                            />
                        </div>
                    </div>

                    <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                        <div className="space-y-1">
                            <Label htmlFor="announcement-dismissible" className="text-sm font-medium">
                                {t('systemSettings.announcements.dismissibleLabel')}
                            </Label>
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('systemSettings.announcements.dismissibleHelp')}
                            </p>
                        </div>
                        <Switch id="announcement-dismissible" checked={dismissible} onCheckedChange={setDismissible} />
                    </div>

                    {message.trim() && (
                        <div
                            className={cn(
                                'flex items-center justify-center gap-2 rounded-md border px-3.5 py-2 text-xs font-medium',
                                currentLevel.previewClass,
                            )}
                        >
                            <PreviewIcon className="size-3.5 shrink-0" />
                            <span>{message.trim()}</span>
                            {linkUrl.trim() && (
                                <span className="underline">{linkLabel.trim() || t('systemBanner.learnMore')}</span>
                            )}
                        </div>
                    )}
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Link2 className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.announcements.linksTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.announcements.linksDesc')}</CardDescription>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="space-y-1.5">
                        <Label htmlFor="guides-url">{t('systemSettings.announcements.guidesUrlLabel')}</Label>
                        <Input
                            id="guides-url"
                            value={guidesUrl}
                            onChange={(e) => setGuidesUrl(e.target.value)}
                            placeholder={settings.effective_guides_url}
                            maxLength={500}
                        />
                        <p className="text-xs text-[var(--text-muted)]">
                            {t('systemSettings.announcements.guidesUrlHelp', { url: settings.effective_guides_url })}
                        </p>
                        {errors.guides_url && <p className="text-xs text-[var(--danger-fg)]">{errors.guides_url}</p>}
                    </div>

                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label htmlFor="support-url">{t('systemSettings.announcements.supportUrlLabel')}</Label>
                            <Input
                                id="support-url"
                                value={supportUrl}
                                onChange={(e) => setSupportUrl(e.target.value)}
                                placeholder="https://support.example.com"
                                maxLength={500}
                            />
                            {errors.support_url && (
                                <p className="text-xs text-[var(--danger-fg)]">{errors.support_url}</p>
                            )}
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="support-email">{t('systemSettings.announcements.supportEmailLabel')}</Label>
                            <Input
                                id="support-email"
                                type="email"
                                value={supportEmail}
                                onChange={(e) => setSupportEmail(e.target.value)}
                                placeholder="it-support@example.com"
                                maxLength={255}
                            />
                            {errors.support_email && (
                                <p className="text-xs text-[var(--danger-fg)]">{errors.support_email}</p>
                            )}
                        </div>
                    </div>

                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label htmlFor="terms-url">{t('systemSettings.announcements.termsUrlLabel')}</Label>
                            <Input
                                id="terms-url"
                                value={termsUrl}
                                onChange={(e) => setTermsUrl(e.target.value)}
                                placeholder="https://example.com/terms"
                                maxLength={500}
                            />
                            {errors.terms_url && <p className="text-xs text-[var(--danger-fg)]">{errors.terms_url}</p>}
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="privacy-url">{t('systemSettings.announcements.privacyUrlLabel')}</Label>
                            <Input
                                id="privacy-url"
                                value={privacyUrl}
                                onChange={(e) => setPrivacyUrl(e.target.value)}
                                placeholder="https://example.com/privacy"
                                maxLength={500}
                            />
                            {errors.privacy_url && (
                                <p className="text-xs text-[var(--danger-fg)]">{errors.privacy_url}</p>
                            )}
                        </div>
                    </div>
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
                            data-testid="save-announcements-settings"
                        >
                            {saving ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </div>
            </Card>
        </form>
    );
}
