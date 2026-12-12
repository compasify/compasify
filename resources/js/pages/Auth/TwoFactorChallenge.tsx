import { Head, Link, useForm } from '@inertiajs/react';
import { KeyRound, ShieldCheck } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';

export default function TwoFactorChallenge({ emailHint }: { emailHint?: string }) {
    const { t } = useTranslation();
    const [useRecoveryCode, setUseRecoveryCode] = useState(false);

    const form = useForm({
        code: '',
        recovery_code: '',
    });

    const toggleMode = () => {
        setUseRecoveryCode((prev) => !prev);
        form.clearErrors();
        form.setData({ code: '', recovery_code: '' });
    };

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/two-factor-challenge');
    };

    return (
        <AuthLayout>
            <Head title={t('auth.twoFactorTitle')} />
            <div className="space-y-1.5 pb-5 text-center">
                <div className="mx-auto mb-2 flex h-10 w-10 items-center justify-center rounded-full bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                    {useRecoveryCode ? <KeyRound className="h-5 w-5" /> : <ShieldCheck className="h-5 w-5" />}
                </div>
                <h1 className="text-xl font-bold tracking-tight">{t('auth.twoFactorTitle')}</h1>
                <p className="text-sm text-[var(--text-muted)]">
                    {useRecoveryCode ? t('auth.twoFactorRecoverySubtitle') : t('auth.twoFactorSubtitle')}
                </p>
                {emailHint && (
                    <p className="text-xs font-medium text-[var(--text-secondary)]">
                        {t('auth.twoFactorSigningInAs', { email: emailHint })}
                    </p>
                )}
            </div>

            <form onSubmit={submit} className="space-y-4">
                {!useRecoveryCode ? (
                    <div className="space-y-1.5">
                        <Label htmlFor="two-factor-code">{t('auth.twoFactorCodeLabel')}</Label>
                        <Input
                            id="two-factor-code"
                            type="text"
                            inputMode="numeric"
                            autoComplete="one-time-code"
                            maxLength={8}
                            placeholder={t('auth.twoFactorCodePlaceholder')}
                            value={form.data.code}
                            onChange={(e) => form.setData('code', e.target.value)}
                            className="font-mono tracking-widest text-center text-base"
                            data-testid="two-factor-code-input"
                            required
                        />
                        {form.errors.code && <p className="text-xs text-[var(--danger-fg)]">{form.errors.code}</p>}
                    </div>
                ) : (
                    <div className="space-y-1.5">
                        <Label htmlFor="two-factor-recovery-code">{t('auth.twoFactorRecoveryCodeLabel')}</Label>
                        <Input
                            id="two-factor-recovery-code"
                            type="text"
                            autoComplete="off"
                            placeholder={t('auth.twoFactorRecoveryCodePlaceholder')}
                            value={form.data.recovery_code}
                            onChange={(e) => form.setData('recovery_code', e.target.value)}
                            className="font-mono tracking-wider text-center uppercase"
                            data-testid="two-factor-recovery-input"
                            required
                        />
                        {form.errors.recovery_code && (
                            <p className="text-xs text-[var(--danger-fg)]">{form.errors.recovery_code}</p>
                        )}
                    </div>
                )}

                <Button type="submit" className="w-full" disabled={form.processing} data-testid="two-factor-submit">
                    {t('auth.twoFactorVerifyButton')}
                </Button>
            </form>

            <div className="mt-5 flex items-center justify-between text-xs">
                <button
                    type="button"
                    onClick={toggleMode}
                    className="font-medium text-[var(--accent-fg)] hover:underline"
                    data-testid="two-factor-toggle-mode"
                >
                    {useRecoveryCode ? t('auth.twoFactorUseAuthenticatorCode') : t('auth.twoFactorUseRecoveryCode')}
                </button>
                <Link href="/login" className="text-[var(--text-muted)] hover:underline">
                    {t('auth.backToLogin')}
                </Link>
            </div>
        </AuthLayout>
    );
}
