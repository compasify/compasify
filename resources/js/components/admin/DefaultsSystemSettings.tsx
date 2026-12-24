import { useForm } from '@inertiajs/react';
import { SettingsBody, SettingsCard, SettingsField, SettingsSaveBar } from '@/components/settings/SettingsPrimitives';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { DensityMode, Locale, ThemeMode } from '@/types/auth';

export interface SystemDefaultsSettingsDto {
    default_locale: Locale;
    default_theme: ThemeMode;
    default_ui_density: DensityMode;
    default_timezone: string;
    default_week_start: 'monday' | 'sunday';
}

const COMMON_TIMEZONES = [
    'UTC',
    'Asia/Ho_Chi_Minh',
    'Asia/Bangkok',
    'Asia/Singapore',
    'Asia/Tokyo',
    'Asia/Seoul',
    'Europe/London',
    'Europe/Berlin',
    'America/New_York',
    'America/Chicago',
    'America/Los_Angeles',
    'Australia/Sydney',
];

export function DefaultsSystemSettings({ defaults }: { defaults: SystemDefaultsSettingsDto }) {
    const { t } = useTranslation();
    const form = useForm({
        default_locale: defaults.default_locale,
        default_theme: defaults.default_theme,
        default_ui_density: defaults.default_ui_density,
        default_timezone: defaults.default_timezone || 'UTC',
        default_week_start: defaults.default_week_start,
    });

    const isDirty =
        form.data.default_locale !== defaults.default_locale ||
        form.data.default_theme !== defaults.default_theme ||
        form.data.default_ui_density !== defaults.default_ui_density ||
        form.data.default_timezone !== (defaults.default_timezone || 'UTC') ||
        form.data.default_week_start !== defaults.default_week_start;

    function handleSubmit(event: React.FormEvent) {
        event.preventDefault();
        form.patch('/admin/system-settings', {
            preserveScroll: true,
            preserveState: true,
        });
    }

    return (
        <form onSubmit={handleSubmit}>
            <SettingsCard>
                <SettingsBody className="grid gap-4 space-y-0 pt-5 sm:grid-cols-2">
                    <SettingsField
                        id="default-locale"
                        label={t('systemSettings.defaults.localeLabel')}
                        error={form.errors.default_locale}
                    >
                        <Select
                            value={form.data.default_locale}
                            onValueChange={(value) => form.setData('default_locale', value as Locale)}
                        >
                            <SelectTrigger id="default-locale">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="en">English</SelectItem>
                                <SelectItem value="vi">Tiếng Việt</SelectItem>
                            </SelectContent>
                        </Select>
                    </SettingsField>
                    <SettingsField
                        id="default-theme"
                        label={t('systemSettings.defaults.themeLabel')}
                        error={form.errors.default_theme}
                    >
                        <Select
                            value={form.data.default_theme}
                            onValueChange={(value) => form.setData('default_theme', value as ThemeMode)}
                        >
                            <SelectTrigger id="default-theme">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="system">{t('systemSettings.defaults.themeSystem')}</SelectItem>
                                <SelectItem value="light">{t('systemSettings.defaults.themeLight')}</SelectItem>
                                <SelectItem value="dark">{t('systemSettings.defaults.themeDark')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </SettingsField>
                    <SettingsField
                        id="default-ui-density"
                        label={t('systemSettings.defaults.densityLabel')}
                        error={form.errors.default_ui_density}
                    >
                        <Select
                            value={form.data.default_ui_density}
                            onValueChange={(value) => form.setData('default_ui_density', value as DensityMode)}
                        >
                            <SelectTrigger id="default-ui-density">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="comfortable">
                                    {t('systemSettings.defaults.densityComfortable')}
                                </SelectItem>
                                <SelectItem value="compact">{t('systemSettings.defaults.densityCompact')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </SettingsField>
                    <SettingsField
                        id="default-week-start"
                        label={t('systemSettings.defaults.weekStartLabel')}
                        error={form.errors.default_week_start}
                    >
                        <Select
                            value={form.data.default_week_start}
                            onValueChange={(value) => form.setData('default_week_start', value as 'monday' | 'sunday')}
                        >
                            <SelectTrigger id="default-week-start">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="monday">{t('systemSettings.defaults.weekMonday')}</SelectItem>
                                <SelectItem value="sunday">{t('systemSettings.defaults.weekSunday')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </SettingsField>

                    <SettingsField
                        id="default-timezone"
                        label={t('systemSettings.defaults.timezoneLabel')}
                        hint={t('systemSettings.defaults.timezoneHelp')}
                        error={form.errors.default_timezone}
                    >
                        <Input
                            id="default-timezone"
                            list="common-timezones"
                            value={form.data.default_timezone}
                            onChange={(e) => form.setData('default_timezone', e.target.value)}
                            placeholder="UTC"
                            maxLength={64}
                        />
                        <datalist id="common-timezones">
                            {COMMON_TIMEZONES.map((tz) => (
                                <option key={tz} value={tz} />
                            ))}
                        </datalist>
                    </SettingsField>
                </SettingsBody>
                <SettingsSaveBar
                    dirty={isDirty}
                    processing={form.processing}
                    onDiscard={() => form.reset()}
                    data-testid="save-defaults-settings"
                />
            </SettingsCard>
        </form>
    );
}
