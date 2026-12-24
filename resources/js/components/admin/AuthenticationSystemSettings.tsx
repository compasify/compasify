import { useForm } from '@inertiajs/react';
import { LayoutGrid, ShieldCheck } from 'lucide-react';
import { type SettingsOption, SettingsOptions } from '@/components/admin/SettingsParts';
import { SettingsBody, SettingsCard, SettingsSaveBar } from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';

type OidcDisplayMode = 'sso_button' | 'direct_buttons';

export function AuthenticationSystemSettings({ oidcLoginDisplayMode }: { oidcLoginDisplayMode: OidcDisplayMode }) {
    const { t } = useTranslation();
    const form = useForm({
        oidc_login_display_mode: oidcLoginDisplayMode,
    });

    const isDirty = form.data.oidc_login_display_mode !== oidcLoginDisplayMode;

    function handleSubmit(event: React.FormEvent) {
        event.preventDefault();
        form.patch('/admin/system-settings', {
            preserveScroll: true,
            preserveState: true,
        });
    }

    const options: SettingsOption<OidcDisplayMode>[] = [
        {
            value: 'sso_button',
            title: t('systemSettings.auth.ssoButtonTitle'),
            description: t('systemSettings.auth.ssoButtonDesc'),
            badge: <Badge variant="primary">{t('systemSettings.auth.ssoButtonBadge')}</Badge>,
            icon: ShieldCheck,
            testId: 'oidc-display-mode-sso_button',
        },
        {
            value: 'direct_buttons',
            title: t('systemSettings.auth.directButtonsTitle'),
            description: t('systemSettings.auth.directButtonsDesc'),
            badge: <Badge>{t('systemSettings.auth.directButtonsBadge')}</Badge>,
            icon: LayoutGrid,
            testId: 'oidc-display-mode-direct_buttons',
        },
    ];

    return (
        <form onSubmit={handleSubmit}>
            <SettingsCard>
                <SettingsOptions
                    label={t('systemSocial.oidcDisplayModeLabel')}
                    options={options}
                    value={form.data.oidc_login_display_mode}
                    onChange={(value) => form.setData('oidc_login_display_mode', value)}
                    className="border-t-0"
                />
                {form.errors.oidc_login_display_mode && (
                    <SettingsBody>
                        <p role="alert" className="text-xs text-[var(--danger-fg)]">
                            {form.errors.oidc_login_display_mode}
                        </p>
                    </SettingsBody>
                )}
                <SettingsSaveBar
                    dirty={isDirty}
                    processing={form.processing}
                    onDiscard={() => form.setData('oidc_login_display_mode', oidcLoginDisplayMode)}
                />
            </SettingsCard>
        </form>
    );
}
