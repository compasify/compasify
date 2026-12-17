import { router } from '@inertiajs/react';
import { AlertTriangle, CheckCircle2, KeyRound, Lock, Shield, UserPlus, Wrench } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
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
        <form onSubmit={handleSubmit} className="space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <UserPlus className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.access.registrationTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.access.registrationDesc')}</CardDescription>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                        <div className="space-y-1">
                            <Label htmlFor="allow-public-registration" className="text-sm font-medium">
                                {t('systemSettings.access.publicRegistrationLabel')}
                            </Label>
                            <p className="text-xs leading-relaxed text-[var(--text-muted)]">
                                {t('systemSettings.access.publicRegistrationHelp')}
                            </p>
                        </div>
                        <Switch
                            id="allow-public-registration"
                            checked={allowPublicRegistration}
                            onCheckedChange={setAllowPublicRegistration}
                        />
                    </div>

                    <div
                        className={`flex items-start gap-2.5 rounded-md border px-3.5 py-2.5 text-xs ${
                            allowPublicRegistration
                                ? 'border-[var(--success-fg)]/25 bg-[var(--success-bg)] text-[var(--success-fg)]'
                                : 'border-[var(--border-default)] bg-[var(--bg-subtle)] text-[var(--text-secondary)]'
                        }`}
                    >
                        {allowPublicRegistration ? (
                            <CheckCircle2 className="mt-0.5 size-4 shrink-0" />
                        ) : (
                            <Lock className="mt-0.5 size-4 shrink-0 text-[var(--text-muted)]" />
                        )}
                        <span>
                            {allowPublicRegistration
                                ? t('systemSettings.access.registrationOpenNote')
                                : t('systemSettings.access.registrationClosedNote')}
                        </span>
                    </div>

                    <div className="space-y-1.5">
                        <Label htmlFor="allowed-signup-domains">{t('systemSettings.access.allowedDomainsLabel')}</Label>
                        <Textarea
                            id="allowed-signup-domains"
                            rows={3}
                            value={domainsText}
                            onChange={(e) => setDomainsText(e.target.value)}
                            placeholder={'company.com\nsubsidiary.vn'}
                            className="font-mono text-xs"
                        />
                        <p className="text-xs text-[var(--text-muted)]">
                            {t('systemSettings.access.allowedDomainsHelp')}
                        </p>
                        {parsedDomains.length > 0 && (
                            <div className="flex flex-wrap gap-1.5 pt-1">
                                {parsedDomains.map((domain) => (
                                    <Badge key={domain} variant="outline" className="font-mono text-[11px]">
                                        @{domain}
                                    </Badge>
                                ))}
                            </div>
                        )}
                    </div>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <KeyRound className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.access.passwordLoginTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.access.passwordLoginDesc')}</CardDescription>
                </CardHeader>
                <CardContent className="space-y-3">
                    <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                        <div className="space-y-1">
                            <Label htmlFor="allow-password-login" className="text-sm font-medium">
                                {t('systemSettings.access.passwordLoginLabel')}
                            </Label>
                            <p className="text-xs leading-relaxed text-[var(--text-muted)]">
                                {t('systemSettings.access.passwordLoginHelp')}
                            </p>
                        </div>
                        <Switch
                            id="allow-password-login"
                            checked={allowPasswordLogin}
                            onCheckedChange={setAllowPasswordLogin}
                        />
                    </div>

                    {!allowPasswordLogin && (
                        <div className="flex items-start gap-2.5 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3.5 py-2.5 text-xs text-[var(--warning-fg)]">
                            <Shield className="mt-0.5 size-4 shrink-0" />
                            <span>{t('systemSettings.access.passwordBreakGlassNote')}</span>
                        </div>
                    )}
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Wrench className="size-4 text-[var(--warning-fg)]" />
                        <span>{t('systemSettings.access.maintenanceTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.access.maintenanceDesc')}</CardDescription>
                </CardHeader>
                <CardContent className="space-y-4">
                    <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                        <div className="space-y-1">
                            <Label htmlFor="maintenance-mode" className="text-sm font-medium">
                                {t('systemSettings.access.maintenanceToggleLabel')}
                            </Label>
                            <p className="text-xs leading-relaxed text-[var(--text-muted)]">
                                {t('systemSettings.access.maintenanceToggleHelp')}
                            </p>
                        </div>
                        <Switch id="maintenance-mode" checked={maintenanceMode} onCheckedChange={setMaintenanceMode} />
                    </div>

                    {maintenanceMode && (
                        <div className="flex items-start gap-2.5 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3.5 py-2.5 text-xs text-[var(--warning-fg)]">
                            <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                            <span>{t('systemSettings.access.maintenanceActiveNote')}</span>
                        </div>
                    )}

                    <div className="space-y-1.5">
                        <Label htmlFor="maintenance-message">
                            {t('systemSettings.access.maintenanceMessageLabel')}
                        </Label>
                        <Textarea
                            id="maintenance-message"
                            rows={3}
                            value={maintenanceMessage}
                            onChange={(e) => setMaintenanceMessage(e.target.value)}
                            placeholder={t('maintenance.defaultMessage')}
                            maxLength={1000}
                        />
                        {errors.maintenance_message && (
                            <p className="text-xs text-[var(--danger-fg)]">{errors.maintenance_message}</p>
                        )}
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
                            data-testid="save-access-settings"
                        >
                            {saving ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </div>
            </Card>
        </form>
    );
}
