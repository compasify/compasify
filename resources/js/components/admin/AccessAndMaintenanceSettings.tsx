import { router } from '@inertiajs/react';
import { KeyRound, Shield, UserPlus, Wrench } from 'lucide-react';
import { useEffect, useState } from 'react';
import {
    SettingsCard,
    SettingsField,
    SettingsNote,
    SettingsSaveBar,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';

export interface SystemAccessSettingsDto {
    allow_public_registration: boolean;
    allowed_signup_domains: string[];
    allow_password_login: boolean;
    maintenance_mode: boolean;
    maintenance_message: string | null;
}

function parseDomainsText(raw: string): string[] {
    return Array.from(
        new Set(
            raw
                .split(/[\n,;]+/)
                .map((item) => item.trim().replace(/^@/, '').toLowerCase())
                .filter(Boolean),
        ),
    );
}

export function AccessAndMaintenanceSettings({ settings }: { settings: SystemAccessSettingsDto }) {
    const { t } = useTranslation();

    const initialDomainsText = settings.allowed_signup_domains.join('\n');
    const [allowPublicRegistration, setAllowPublicRegistration] = useState(settings.allow_public_registration);
    const [domainsText, setDomainsText] = useState(initialDomainsText);
    const [allowPasswordLogin, setAllowPasswordLogin] = useState(settings.allow_password_login);
    const [maintenanceMode, setMaintenanceMode] = useState(settings.maintenance_mode);
    const [maintenanceMessage, setMaintenanceMessage] = useState(settings.maintenance_message ?? '');
    const [saving, setSaving] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    useEffect(() => {
        setAllowPublicRegistration(settings.allow_public_registration);
        setDomainsText(settings.allowed_signup_domains.join('\n'));
        setAllowPasswordLogin(settings.allow_password_login);
        setMaintenanceMode(settings.maintenance_mode);
        setMaintenanceMessage(settings.maintenance_message ?? '');
    }, [settings]);

    const parsedDomains = parseDomainsText(domainsText);
    const isDirty =
        allowPublicRegistration !== settings.allow_public_registration ||
        JSON.stringify(parsedDomains) !== JSON.stringify(settings.allowed_signup_domains) ||
        allowPasswordLogin !== settings.allow_password_login ||
        maintenanceMode !== settings.maintenance_mode ||
        maintenanceMessage !== (settings.maintenance_message ?? '');

    function resetForm() {
        setAllowPublicRegistration(settings.allow_public_registration);
        setDomainsText(settings.allowed_signup_domains.join('\n'));
        setAllowPasswordLogin(settings.allow_password_login);
        setMaintenanceMode(settings.maintenance_mode);
        setMaintenanceMessage(settings.maintenance_message ?? '');
        setErrors({});
    }

    function handleSubmit(event: React.FormEvent) {
        event.preventDefault();
        setErrors({});
        setSaving(true);
        router.patch(
            '/admin/system-settings',
            {
                allow_public_registration: allowPublicRegistration,
                allowed_signup_domains: parsedDomains,
                allow_password_login: allowPasswordLogin,
                maintenance_mode: maintenanceMode,
                maintenance_message: maintenanceMessage.trim() || null,
            } as never,
            {
                preserveScroll: true,
                preserveState: true,
                onError: (errs) => setErrors(errs),
                onFinish: () => setSaving(false),
            },
        );
    }

    return (
        <form onSubmit={handleSubmit}>
            <SettingsCard>
                <SettingsToggle
                    id="allow-public-registration"
                    icon={UserPlus}
                    label={t('systemSettings.access.publicRegistrationLabel')}
                    description={t('systemSettings.access.publicRegistrationHelp')}
                    checked={allowPublicRegistration}
                    onCheckedChange={setAllowPublicRegistration}
                    className="border-t-0"
                >
                    <SettingsField
                        id="allowed-signup-domains"
                        label={t('systemSettings.access.allowedDomainsLabel')}
                        hint={t('systemSettings.access.allowedDomainsHelp')}
                        error={errors.allowed_signup_domains}
                    >
                        <Textarea
                            id="allowed-signup-domains"
                            rows={3}
                            value={domainsText}
                            onChange={(e) => setDomainsText(e.target.value)}
                            placeholder={'company.com\nsubsidiary.vn'}
                            className="font-mono text-xs"
                        />
                    </SettingsField>
                    {parsedDomains.length > 0 && (
                        <div className="flex flex-wrap gap-1.5">
                            {parsedDomains.map((domain) => (
                                <Badge key={domain} variant="outline" className="font-mono text-[11px] break-all">
                                    @{domain}
                                </Badge>
                            ))}
                        </div>
                    )}
                </SettingsToggle>

                <SettingsToggle
                    id="allow-password-login"
                    icon={KeyRound}
                    label={t('systemSettings.access.passwordLoginLabel')}
                    description={t('systemSettings.access.passwordLoginHelp')}
                    checked={allowPasswordLogin}
                    onCheckedChange={setAllowPasswordLogin}
                >
                    {!allowPasswordLogin && (
                        <SettingsNote icon={Shield} tone="warning">
                            {t('systemSettings.access.passwordBreakGlassNote')}
                        </SettingsNote>
                    )}
                </SettingsToggle>

                <SettingsToggle
                    id="maintenance-mode"
                    icon={Wrench}
                    label={t('systemSettings.access.maintenanceToggleLabel')}
                    description={t('systemSettings.access.maintenanceToggleHelp')}
                    checked={maintenanceMode}
                    onCheckedChange={setMaintenanceMode}
                >
                    <SettingsField
                        id="maintenance-message"
                        label={t('systemSettings.access.maintenanceMessageLabel')}
                        error={errors.maintenance_message}
                    >
                        <Textarea
                            id="maintenance-message"
                            rows={3}
                            value={maintenanceMessage}
                            onChange={(e) => setMaintenanceMessage(e.target.value)}
                            placeholder={t('maintenance.defaultMessage')}
                            maxLength={1000}
                        />
                    </SettingsField>
                </SettingsToggle>

                <SettingsSaveBar
                    dirty={isDirty}
                    processing={saving}
                    onDiscard={resetForm}
                    data-testid="save-access-settings"
                />
            </SettingsCard>
        </form>
    );
}
