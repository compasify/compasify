import { router, useForm, usePage } from '@inertiajs/react';
import { AlertTriangle, Check, Copy, KeyRound, RefreshCw, ShieldAlert, ShieldCheck } from 'lucide-react';
import { useState } from 'react';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
    AlertDialogTrigger,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { TwoFactorStatusDto } from '@/types/org';

interface TwoFactorSetupPayload {
    secret: string;
    otpauth_uri: string;
}

export function TwoFactorSettings({ twoFactor, hasPassword }: { twoFactor: TwoFactorStatusDto; hasPassword: boolean }) {
    const { t } = useTranslation();
    const page = usePage<SharedPageProps>();
    const flash = page.flash as Record<string, unknown> | undefined;

    const flashedSetup =
        flash?.two_factor_setup &&
        typeof flash.two_factor_setup === 'object' &&
        'secret' in (flash.two_factor_setup as Record<string, unknown>)
            ? (flash.two_factor_setup as TwoFactorSetupPayload)
            : null;
    const flashedRecoveryCodes = Array.isArray(flash?.two_factor_recovery_codes)
        ? (flash.two_factor_recovery_codes as string[])
        : null;

    const [startingSetup, setStartingSetup] = useState(false);
    const [copiedField, setCopiedField] = useState<'secret' | 'uri' | 'codes' | null>(null);
    const [disableDialogOpen, setDisableDialogOpen] = useState(false);

    const confirmForm = useForm({ code: '' });
    const disableForm = useForm({ password: '', code: '' });
    const regenerateForm = useForm({ password: '', code: '' });

    const copyText = async (value: string, field: 'secret' | 'uri' | 'codes') => {
        await navigator.clipboard.writeText(value);
        setCopiedField(field);
        setTimeout(() => setCopiedField(null), 1500);
    };

    const startSetup = () => {
        setStartingSetup(true);
        router.post(
            '/profile/two-factor/setup',
            {},
            {
                preserveScroll: true,
                onFinish: () => setStartingSetup(false),
            },
        );
    };

    const submitConfirm = (e: React.FormEvent) => {
        e.preventDefault();
        confirmForm.post('/profile/two-factor/confirm', {
            preserveScroll: true,
            onSuccess: () => confirmForm.reset(),
        });
    };

    const submitDisable = (e: React.FormEvent) => {
        e.preventDefault();
        disableForm.delete('/profile/two-factor', {
            preserveScroll: true,
            onSuccess: () => {
                disableForm.reset();
                setDisableDialogOpen(false);
            },
        });
    };

    const submitRegenerate = (e: React.FormEvent) => {
        e.preventDefault();
        regenerateForm.post('/profile/two-factor/recovery-codes', {
            preserveScroll: true,
            onSuccess: () => regenerateForm.reset(),
        });
    };

    return (
        <Card data-testid="two-factor-settings-card">
            <CardHeader>
                <div className="flex items-center justify-between gap-2">
                    <CardTitle className="flex items-center gap-2">
                        {twoFactor.enabled ? (
                            <ShieldCheck className="h-4 w-4 text-[var(--status-done-fg)]" />
                        ) : (
                            <ShieldAlert className="h-4 w-4 text-[var(--accent-fg)]" />
                        )}
                        <span>{t('profile.twoFactorTitle')}</span>
                    </CardTitle>
                    <Badge variant={twoFactor.enabled ? 'success' : 'outline'}>
                        {twoFactor.enabled ? t('common.enabled') : t('common.disabled')}
                    </Badge>
                </div>
                <CardDescription>{t('profile.twoFactorSubtitle')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
                {twoFactor.required_by_org && !twoFactor.enabled && (
                    <div
                        className="flex items-start gap-2.5 rounded-md border border-[var(--status-warning-border,var(--border-default))] bg-[var(--status-warning-bg,var(--bg-surface))] p-3 text-xs text-[var(--text-primary)]"
                        data-testid="two-factor-required-banner"
                    >
                        <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-[var(--danger-fg)]" />
                        <span>{t('profile.twoFactorRequiredBanner')}</span>
                    </div>
                )}

                {flashedRecoveryCodes && flashedRecoveryCodes.length > 0 && (
                    <div
                        className="space-y-2.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5 text-xs"
                        data-testid="two-factor-recovery-codes-box"
                    >
                        <div className="flex items-center justify-between gap-2">
                            <p className="font-semibold text-[var(--text-primary)]">
                                {t('profile.twoFactorRecoveryTitle')}
                            </p>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => void copyText(flashedRecoveryCodes.join('\n'), 'codes')}
                            >
                                {copiedField === 'codes' ? (
                                    <Check className="h-3.5 w-3.5" />
                                ) : (
                                    <Copy className="h-3.5 w-3.5" />
                                )}
                                <span>
                                    {copiedField === 'codes' ? t('common.copied') : t('profile.twoFactorCopyAllCodes')}
                                </span>
                            </Button>
                        </div>
                        <p className="text-[var(--text-muted)]">{t('profile.twoFactorRecoveryWarning')}</p>
                        <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
                            {flashedRecoveryCodes.map((code) => (
                                <code
                                    key={code}
                                    className="rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 py-1 text-center font-mono text-xs font-medium"
                                >
                                    {code}
                                </code>
                            ))}
                        </div>
                    </div>
                )}

                {!twoFactor.enabled ? (
                    <div className="space-y-4">
                        {!flashedSetup ? (
                            <Button
                                type="button"
                                size="sm"
                                onClick={startSetup}
                                disabled={startingSetup}
                                data-testid="two-factor-enable-btn"
                            >
                                <ShieldCheck className="h-3.5 w-3.5" />
                                <span>{t('profile.twoFactorEnableButton')}</span>
                            </Button>
                        ) : (
                            <div
                                className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4 text-xs"
                                data-testid="two-factor-setup-panel"
                            >
                                <div>
                                    <p className="font-semibold text-[var(--text-primary)]">
                                        {t('profile.twoFactorSetupTitle')}
                                    </p>
                                    <p className="mt-0.5 text-[var(--text-muted)]">
                                        {t('profile.twoFactorSetupInstructions')}
                                    </p>
                                </div>

                                <div className="space-y-1">
                                    <Label className="text-xs">{t('profile.twoFactorSecretLabel')}</Label>
                                    <div className="flex items-center gap-2">
                                        <code
                                            className="flex-1 break-all rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1.5 font-mono text-xs tracking-wider"
                                            data-testid="two-factor-secret-value"
                                        >
                                            {flashedSetup.secret}
                                        </code>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => void copyText(flashedSetup.secret, 'secret')}
                                        >
                                            <Copy className="h-3.5 w-3.5" />
                                            <span>
                                                {copiedField === 'secret' ? t('common.copied') : t('common.copy')}
                                            </span>
                                        </Button>
                                    </div>
                                </div>

                                <div className="space-y-1">
                                    <Label className="text-xs">{t('profile.twoFactorUriLabel')}</Label>
                                    <div className="flex items-center gap-2">
                                        <code className="flex-1 truncate rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-muted)]">
                                            {flashedSetup.otpauth_uri}
                                        </code>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => void copyText(flashedSetup.otpauth_uri, 'uri')}
                                        >
                                            <Copy className="h-3.5 w-3.5" />
                                            <span>{copiedField === 'uri' ? t('common.copied') : t('common.copy')}</span>
                                        </Button>
                                    </div>
                                </div>

                                <form
                                    onSubmit={submitConfirm}
                                    className="space-y-2 border-t border-[var(--border-subtle)] pt-3"
                                >
                                    <Label htmlFor="totp-confirm-code" className="text-xs">
                                        {t('profile.twoFactorConfirmCodeLabel')}
                                    </Label>
                                    <div className="flex items-center gap-2">
                                        <Input
                                            id="totp-confirm-code"
                                            type="text"
                                            inputMode="numeric"
                                            maxLength={8}
                                            placeholder={t('auth.twoFactorCodePlaceholder')}
                                            value={confirmForm.data.code}
                                            onChange={(e) => confirmForm.setData('code', e.target.value)}
                                            className="max-w-[180px] font-mono tracking-widest"
                                            data-testid="two-factor-confirm-input"
                                            required
                                        />
                                        <Button
                                            type="submit"
                                            size="sm"
                                            disabled={confirmForm.processing}
                                            data-testid="two-factor-confirm-btn"
                                        >
                                            {t('profile.twoFactorConfirmButton')}
                                        </Button>
                                    </div>
                                    {confirmForm.errors.code && (
                                        <p className="text-xs text-[var(--danger-fg)]">{confirmForm.errors.code}</p>
                                    )}
                                </form>
                            </div>
                        )}
                    </div>
                ) : (
                    <div className="space-y-4">
                        <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs">
                            <span className="flex items-center gap-1.5 text-[var(--text-secondary)]">
                                <KeyRound className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                <span>
                                    {t('profile.twoFactorRecoveryRemaining', {
                                        count: twoFactor.recovery_codes_remaining,
                                    })}
                                </span>
                            </span>
                            {twoFactor.confirmed_at && (
                                <span className="font-mono text-[11px] text-[var(--text-muted)]">
                                    {twoFactor.confirmed_at.slice(0, 10)}
                                </span>
                            )}
                        </div>

                        <form onSubmit={submitRegenerate} className="flex flex-wrap items-center gap-2">
                            {hasPassword ? (
                                <Input
                                    type="password"
                                    placeholder={t('profile.twoFactorPasswordRequired')}
                                    value={regenerateForm.data.password}
                                    onChange={(e) => regenerateForm.setData('password', e.target.value)}
                                    className="max-w-[220px]"
                                    required
                                />
                            ) : (
                                <Input
                                    type="text"
                                    inputMode="numeric"
                                    maxLength={8}
                                    placeholder={t('auth.twoFactorCodePlaceholder')}
                                    value={regenerateForm.data.code}
                                    onChange={(e) => regenerateForm.setData('code', e.target.value)}
                                    className="max-w-[160px] font-mono tracking-widest"
                                    required
                                />
                            )}
                            <Button
                                type="submit"
                                size="sm"
                                variant="outline"
                                disabled={regenerateForm.processing}
                                data-testid="two-factor-regenerate-btn"
                            >
                                <RefreshCw className="h-3.5 w-3.5" />
                                <span>{t('profile.twoFactorRegenerateCodes')}</span>
                            </Button>
                        </form>
                        {regenerateForm.errors.password && (
                            <p className="text-xs text-[var(--danger-fg)]">{regenerateForm.errors.password}</p>
                        )}
                        {regenerateForm.errors.code && (
                            <p className="text-xs text-[var(--danger-fg)]">{regenerateForm.errors.code}</p>
                        )}

                        <div className="border-t border-[var(--border-subtle)] pt-3">
                            <AlertDialog open={disableDialogOpen} onOpenChange={setDisableDialogOpen}>
                                <AlertDialogTrigger asChild>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="destructive"
                                        data-testid="two-factor-disable-trigger"
                                    >
                                        {t('profile.twoFactorDisableButton')}
                                    </Button>
                                </AlertDialogTrigger>
                                <AlertDialogContent>
                                    <form onSubmit={submitDisable} className="space-y-4">
                                        <AlertDialogHeader>
                                            <AlertDialogTitle>
                                                {t('profile.twoFactorDisableConfirmTitle')}
                                            </AlertDialogTitle>
                                            <AlertDialogDescription>
                                                {t('profile.twoFactorDisableConfirmDesc')}
                                            </AlertDialogDescription>
                                        </AlertDialogHeader>

                                        {hasPassword ? (
                                            <div className="space-y-1.5">
                                                <Label htmlFor="disable-2fa-password">
                                                    {t('profile.currentPasswordLabel')}
                                                </Label>
                                                <Input
                                                    id="disable-2fa-password"
                                                    type="password"
                                                    value={disableForm.data.password}
                                                    onChange={(e) => disableForm.setData('password', e.target.value)}
                                                    required
                                                />
                                                {disableForm.errors.password && (
                                                    <p className="text-xs text-[var(--danger-fg)]">
                                                        {disableForm.errors.password}
                                                    </p>
                                                )}
                                            </div>
                                        ) : (
                                            <div className="space-y-1.5">
                                                <Label htmlFor="disable-2fa-code">{t('auth.twoFactorCodeLabel')}</Label>
                                                <Input
                                                    id="disable-2fa-code"
                                                    type="text"
                                                    inputMode="numeric"
                                                    maxLength={8}
                                                    value={disableForm.data.code}
                                                    onChange={(e) => disableForm.setData('code', e.target.value)}
                                                    required
                                                />
                                                {disableForm.errors.code && (
                                                    <p className="text-xs text-[var(--danger-fg)]">
                                                        {disableForm.errors.code}
                                                    </p>
                                                )}
                                            </div>
                                        )}

                                        <AlertDialogFooter>
                                            <AlertDialogCancel type="button">{t('common.cancel')}</AlertDialogCancel>
                                            <AlertDialogAction
                                                type="submit"
                                                variant="destructive"
                                                disabled={disableForm.processing}
                                            >
                                                {t('profile.twoFactorDisableButton')}
                                            </AlertDialogAction>
                                        </AlertDialogFooter>
                                    </form>
                                </AlertDialogContent>
                            </AlertDialog>
                        </div>
                    </div>
                )}
            </CardContent>
        </Card>
    );
}
