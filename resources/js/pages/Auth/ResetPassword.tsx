import { Head, Link, useForm } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';

export default function ResetPassword({ token, email, valid }: { token: string; email: string; valid: boolean }) {
    const { t } = useTranslation();
    const form = useForm({
        token,
        email,
        password: '',
        password_confirmation: '',
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/reset-password');
    };

    return (
        <AuthLayout>
            <Head title={t('auth.resetTitle')} />
            <div className="space-y-1.5 pb-5 text-center">
                <h1 className="text-xl font-bold">{t('auth.resetTitle')}</h1>
            </div>

            {!valid && (
                <div className="mb-4 rounded-md bg-[var(--danger-bg)] p-3 text-xs text-[var(--danger-fg)]">
                    {t('auth.expiredToken')}
                </div>
            )}

            <form onSubmit={submit} className="space-y-4">
                <div className="space-y-1.5">
                    <Label htmlFor="email">{t('auth.emailLabel')}</Label>
                    <Input id="email" type="email" value={form.data.email} readOnly autoComplete="username" />
                    {form.errors.email && <p className="text-xs text-[var(--danger-fg)]">{form.errors.email}</p>}
                </div>

                <div className="space-y-1.5">
                    <Label htmlFor="password">{t('auth.newPasswordLabel')}</Label>
                    <Input
                        id="password"
                        type="password"
                        autoComplete="new-password"
                        value={form.data.password}
                        onChange={(e) => form.setData('password', e.target.value)}
                        required
                    />
                    {form.errors.password && <p className="text-xs text-[var(--danger-fg)]">{form.errors.password}</p>}
                </div>

                <div className="space-y-1.5">
                    <Label htmlFor="password_confirmation">{t('auth.confirmPasswordLabel')}</Label>
                    <Input
                        id="password_confirmation"
                        type="password"
                        autoComplete="new-password"
                        value={form.data.password_confirmation}
                        onChange={(e) => form.setData('password_confirmation', e.target.value)}
                        required
                    />
                    {form.errors.password_confirmation && (
                        <p className="text-xs text-[var(--danger-fg)]">{form.errors.password_confirmation}</p>
                    )}
                </div>

                <Button type="submit" className="w-full" disabled={form.processing}>
                    {t('auth.resetButton')}
                </Button>
            </form>

            <p className="mt-5 text-center text-xs">
                <Link href="/login" className="text-[var(--accent-fg)] hover:underline">
                    {t('auth.backToLogin')}
                </Link>
            </p>
        </AuthLayout>
    );
}
