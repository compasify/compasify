import { useForm } from '@inertiajs/react';
import { Calendar, Globe2, SlidersHorizontal } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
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

    const selectClass =
        'flex h-9 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] px-3 py-1 text-sm text-[var(--text-primary)] shadow-2xs focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]';

    return (
        <form onSubmit={handleSubmit} className="space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <SlidersHorizontal className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.defaults.uiTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.defaults.uiDesc')}</CardDescription>
                </CardHeader>
                <CardContent className="grid gap-4 sm:grid-cols-3">
                    <div className="space-y-1.5">
                        <Label htmlFor="default-locale">{t('systemSettings.defaults.localeLabel')}</Label>
                        <select
                            id="default-locale"
                            value={form.data.default_locale}
                            onChange={(e) => form.setData('default_locale', e.target.value as Locale)}
                            className={selectClass}
                        >
                            <option value="en">English (en)</option>
                            <option value="vi">Tiếng Việt (vi)</option>
                        </select>
                        {form.errors.default_locale && (
                            <p className="text-xs text-[var(--danger-fg)]">{form.errors.default_locale}</p>
                        )}
                    </div>

                    <div className="space-y-1.5">
                        <Label htmlFor="default-theme">{t('systemSettings.defaults.themeLabel')}</Label>
                        <select
                            id="default-theme"
                            value={form.data.default_theme}
                            onChange={(e) => form.setData('default_theme', e.target.value as ThemeMode)}
                            className={selectClass}
                        >
                            <option value="system">{t('systemSettings.defaults.themeSystem')}</option>
                            <option value="light">{t('systemSettings.defaults.themeLight')}</option>
                            <option value="dark">{t('systemSettings.defaults.themeDark')}</option>
                        </select>
                        {form.errors.default_theme && (
                            <p className="text-xs text-[var(--danger-fg)]">{form.errors.default_theme}</p>
                        )}
                    </div>

                    <div className="space-y-1.5">
                        <Label htmlFor="default-ui-density">{t('systemSettings.defaults.densityLabel')}</Label>
                        <select
                            id="default-ui-density"
                            value={form.data.default_ui_density}
                            onChange={(e) => form.setData('default_ui_density', e.target.value as DensityMode)}
                            className={selectClass}
                        >
                            <option value="comfortable">{t('systemSettings.defaults.densityComfortable')}</option>
                            <option value="compact">{t('systemSettings.defaults.densityCompact')}</option>
                        </select>
                        {form.errors.default_ui_density && (
                            <p className="text-xs text-[var(--danger-fg)]">{form.errors.default_ui_density}</p>
                        )}
                    </div>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Globe2 className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.defaults.regionalTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.defaults.regionalDesc')}</CardDescription>
                </CardHeader>
                <CardContent className="grid gap-4 sm:grid-cols-2">
                    <div className="space-y-1.5">
                        <Label htmlFor="default-timezone">{t('systemSettings.defaults.timezoneLabel')}</Label>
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
                        <p className="text-xs text-[var(--text-muted)]">{t('systemSettings.defaults.timezoneHelp')}</p>
                        {form.errors.default_timezone && (
                            <p className="text-xs text-[var(--danger-fg)]">{form.errors.default_timezone}</p>
                        )}
                    </div>

                    <div className="space-y-1.5">
                        <Label htmlFor="default-week-start" className="flex items-center gap-1.5">
                            <Calendar className="size-3.5 text-[var(--text-muted)]" />
                            <span>{t('systemSettings.defaults.weekStartLabel')}</span>
                        </Label>
                        <select
                            id="default-week-start"
                            value={form.data.default_week_start}
                            onChange={(e) => form.setData('default_week_start', e.target.value as 'monday' | 'sunday')}
                            className={selectClass}
                        >
                            <option value="monday">{t('systemSettings.defaults.weekMonday')}</option>
                            <option value="sunday">{t('systemSettings.defaults.weekSunday')}</option>
                        </select>
                        {form.errors.default_week_start && (
                            <p className="text-xs text-[var(--danger-fg)]">{form.errors.default_week_start}</p>
                        )}
                    </div>
                </CardContent>

                <div className="flex flex-wrap items-center justify-between gap-3 rounded-b-lg border-t border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-5 py-3">
                    <span className="text-xs text-[var(--text-muted)]">
                        {isDirty ? t('systemSettings.actions.unsavedHint') : '\u00A0'}
                    </span>
                    <div className="flex items-center gap-2">
                        {isDirty && (
                            <Button
                                type="button"
                                size="sm"
                                variant="ghost"
                                onClick={() => form.reset()}
                                disabled={form.processing}
                            >
                                {t('systemSettings.actions.discard')}
                            </Button>
                        )}
                        <Button
                            type="submit"
                            size="sm"
                            disabled={form.processing || !isDirty}
                            data-testid="save-defaults-settings"
                        >
                            {form.processing ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </div>
            </Card>
        </form>
    );
}
