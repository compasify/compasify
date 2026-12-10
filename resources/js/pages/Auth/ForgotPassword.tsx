import { Head, Link, useForm } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';

export default function ForgotPassword() {
    const { t } = useTranslation();
    const form = useForm({ email: '' });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/forgot-password');
    };

    return (
        <AuthLayout>
            <Head title={t('auth.forgotTitle')} />
            <div className="space-y-1.5 pb-5 text-center">
                <h1 className="text-xl font-bold">{t('auth.forgotTitle')}</h1>
                <p className="text-sm text-[var(--text-muted)]">{t('auth.forgotSubtitle')}</p>
            </div>

            <form onSubmit={submit} className="space-y-4">
                <div className="space-y-1.5">
                    <Label htmlFor="email">{t('auth.emailLabel')}</Label>
                    <Input
                        id="email"
                        type="email"
                        value={form.data.email}
                        onChange={(e) => form.setData('email', e.target.value)}
                        required
                    />
                    {form.errors.email && <p className="text-xs text-[var(--danger-fg)]">{form.errors.email}</p>}
                </div>

                <Button type="submit" className="w-full" disabled={form.processing}>
                    {t('auth.sendResetLink')}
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
