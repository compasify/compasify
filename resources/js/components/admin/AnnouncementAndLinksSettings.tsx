import { router } from '@inertiajs/react';
import { AlertTriangle, Info, ShieldAlert } from 'lucide-react';
import { useEffect, useState } from 'react';
import { SettingsGroup } from '@/components/admin/SettingsParts';
import {
    SettingsBody,
    SettingsCard,
    SettingsField,
    SettingsSaveBar,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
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
            previewClass: 'bg-[var(--info-bg)] text-[var(--info-fg)]',
        },
        {
            value: 'warning',
            label: t('systemSettings.announcements.levelWarning'),
            icon: AlertTriangle,
            previewClass: 'bg-[var(--warning-bg)] text-[var(--warning-fg)]',
        },
        {
            value: 'danger',
            label: t('systemSettings.announcements.levelDanger'),
            icon: ShieldAlert,
            previewClass: 'bg-[var(--danger-bg)] text-[var(--danger-fg)]',
        },
    ];

    const currentLevel = levels.find((item) => item.value === level) ?? levels[0];
    const PreviewIcon = currentLevel.icon;

    return (
        <form onSubmit={handleSubmit}>
            <SettingsCard>
                <SettingsToggle
                    id="announcement-enabled"
                    label={t('systemSettings.announcements.enableLabel')}
                    description={t('systemSettings.announcements.enableHelp')}
                    checked={enabled}
                    onCheckedChange={setEnabled}
                    className="border-t-0"
                />
                <SettingsBody>
                    <SettingsField
                        id="announcement-message"
                        label={t('systemSettings.announcements.messageLabel')}
                        error={errors.announcement_message}
                    >
                        <Textarea
                            id="announcement-message"
                            rows={2}
                            value={message}
                            onChange={(e) => setMessage(e.target.value)}
                            placeholder={t('systemSettings.announcements.messagePlaceholder')}
                            maxLength={1000}
                        />
                    </SettingsField>
                    <div className="grid gap-4 sm:grid-cols-3">
                        <SettingsField
                            id="announcement-level"
                            label={t('systemSettings.announcements.levelLabel')}
                            error={errors.announcement_level}
                        >
                            <Select value={level} onValueChange={(value) => setLevel(value as typeof level)}>
                                <SelectTrigger id="announcement-level">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {levels.map((item) => (
                                        <SelectItem key={item.value} value={item.value}>
                                            {item.label}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </SettingsField>
                        <SettingsField
                            id="announcement-link-url"
                            label={t('systemSettings.announcements.linkUrlLabel')}
                            error={errors.announcement_link_url}
                        >
                            <Input
                                id="announcement-link-url"
                                value={linkUrl}
                                onChange={(e) => setLinkUrl(e.target.value)}
                                placeholder="https://status.example.com"
                                maxLength={500}
                            />
                        </SettingsField>
                        <SettingsField
                            id="announcement-link-label"
                            label={t('systemSettings.announcements.linkLabel')}
                            error={errors.announcement_link_label}
                        >
                            <Input
                                id="announcement-link-label"
                                value={linkLabel}
                                onChange={(e) => setLinkLabel(e.target.value)}
                                placeholder={t('systemBanner.learnMore')}
                                maxLength={120}
                            />
                        </SettingsField>
                    </div>
                    {message.trim() && (
                        <div
                            className={cn(
                                'flex items-center justify-center gap-2 rounded-md px-3.5 py-2 text-xs font-medium',
                                currentLevel.previewClass,
                            )}
                        >
                            <PreviewIcon className="size-3.5 shrink-0" />
                            <span className="min-w-0 wrap-anywhere">{message.trim()}</span>
                            {linkUrl.trim() && (
                                <span className="underline">{linkLabel.trim() || t('systemBanner.learnMore')}</span>
                            )}
                        </div>
                    )}
                </SettingsBody>
                <SettingsToggle
                    id="announcement-dismissible"
                    label={t('systemSettings.announcements.dismissibleLabel')}
                    description={t('systemSettings.announcements.dismissibleHelp')}
                    checked={dismissible}
                    onCheckedChange={setDismissible}
                />

                <SettingsGroup title={t('systemSettings.announcements.linksTitle')}>
                    <div className="grid gap-4 sm:grid-cols-2">
                        <SettingsField
                            id="guides-url"
                            label={t('systemSettings.announcements.guidesUrlLabel')}
                            hint={t('systemSettings.announcements.guidesUrlHelp', {
                                url: settings.effective_guides_url,
                            })}
                            error={errors.guides_url}
                            className="sm:col-span-2"
                        >
                            <Input
                                id="guides-url"
                                value={guidesUrl}
                                onChange={(e) => setGuidesUrl(e.target.value)}
                                placeholder={settings.effective_guides_url}
                                maxLength={500}
                            />
                        </SettingsField>
                        <SettingsField
                            id="support-url"
                            label={t('systemSettings.announcements.supportUrlLabel')}
                            error={errors.support_url}
                        >
                            <Input
                                id="support-url"
                                value={supportUrl}
                                onChange={(e) => setSupportUrl(e.target.value)}
                                placeholder="https://support.example.com"
                                maxLength={500}
                            />
                        </SettingsField>
                        <SettingsField
                            id="support-email"
                            label={t('systemSettings.announcements.supportEmailLabel')}
                            error={errors.support_email}
                        >
                            <Input
                                id="support-email"
                                type="email"
                                value={supportEmail}
                                onChange={(e) => setSupportEmail(e.target.value)}
                                placeholder="it-support@example.com"
                                maxLength={255}
                            />
                        </SettingsField>
                        <SettingsField
                            id="terms-url"
                            label={t('systemSettings.announcements.termsUrlLabel')}
                            error={errors.terms_url}
                        >
                            <Input
                                id="terms-url"
                                value={termsUrl}
                                onChange={(e) => setTermsUrl(e.target.value)}
                                placeholder="https://example.com/terms"
                                maxLength={500}
                            />
                        </SettingsField>
                        <SettingsField
                            id="privacy-url"
                            label={t('systemSettings.announcements.privacyUrlLabel')}
                            error={errors.privacy_url}
                        >
                            <Input
                                id="privacy-url"
                                value={privacyUrl}
                                onChange={(e) => setPrivacyUrl(e.target.value)}
                                placeholder="https://example.com/privacy"
                                maxLength={500}
                            />
                        </SettingsField>
                    </div>
                </SettingsGroup>

                <SettingsSaveBar
                    dirty={isDirty}
                    processing={saving}
                    onDiscard={resetForm}
                    data-testid="save-announcements-settings"
                />
            </SettingsCard>
        </form>
    );
}
