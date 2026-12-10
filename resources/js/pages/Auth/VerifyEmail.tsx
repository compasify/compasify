import { Head, Link, useForm } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';

export default function VerifyEmail({ email }: { email: string }) {
    const { t } = useTranslation();
    const form = useForm({});

    const resend = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/verify-email');
    };

    return (
        <AuthLayout>
            <Head title={t('auth.verifyTitle')} />
            <div className="space-y-2 pb-5 text-center">
                <h1 className="text-xl font-bold">{t('auth.verifyTitle')}</h1>
                <p className="text-sm text-[var(--text-muted)]">{t('auth.verifyDescription', { email })}</p>
            </div>

            <form onSubmit={resend} className="space-y-3">
                <Button type="submit" className="w-full" disabled={form.processing}>
                    {t('auth.resendVerification')}
                </Button>
            </form>

            <div className="mt-4 flex items-center justify-between text-xs">
                <Link href="/your-work" className="text-[var(--accent-fg)] hover:underline">
                    {t('nav.yourWork')}
                </Link>
                <Link href="/logout" method="post" as="button" className="text-[var(--text-muted)] hover:underline">
                    {t('nav.logout')}
                </Link>
            </div>
        </AuthLayout>
    );
}
