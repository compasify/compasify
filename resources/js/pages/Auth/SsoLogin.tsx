import { Head, Link, useForm } from '@inertiajs/react';
import { ArrowLeft, KeyRound } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';

export default function SsoLogin() {
    const { t } = useTranslation();
    const form = useForm({
        identifier: '',
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/login/sso/discover');
    };

    return (
        <AuthLayout>
            <Head title={t('auth.ssoLoginTitle')} />
            <div className="space-y-1.5 pb-5 text-center">
                <div className="mx-auto mb-2 flex h-10 w-10 items-center justify-center rounded-full bg-[var(--bg-subtle)]">
                    <KeyRound className="h-5 w-5 text-[var(--accent-fg)]" />
                </div>
                <h1 className="text-xl font-bold tracking-tight">{t('auth.ssoLoginTitle')}</h1>
                <p className="text-sm text-[var(--text-muted)]">{t('auth.ssoLoginSubtitle')}</p>
            </div>

            <form onSubmit={submit} className="space-y-4">
                <div className="space-y-1.5">
                    <Label htmlFor="sso-identifier">{t('auth.ssoIdentifierLabel')}</Label>
                    <Input
                        id="sso-identifier"
                        type="text"
                        autoComplete="username"
                        value={form.data.identifier}
                        onChange={(e) => form.setData('identifier', e.target.value)}
                        placeholder={t('auth.ssoIdentifierPlaceholder')}
                        required
                        data-testid="sso-identifier-input"
                    />
                    {form.errors.identifier && (
                        <p className="text-xs text-[var(--danger-fg)]" data-testid="sso-identifier-error">
                            {form.errors.identifier}
                        </p>
                    )}
                </div>

                <Button type="submit" className="w-full" disabled={form.processing} data-testid="sso-discover-submit">
                    {t('auth.ssoContinueButton')}
                </Button>
            </form>

            <div className="mt-5 text-center">
                <Link
                    href="/login"
                    className="inline-flex items-center gap-1.5 text-xs text-[var(--accent-fg)] hover:underline"
                >
                    <ArrowLeft className="h-3.5 w-3.5" />
                    <span>{t('auth.backToLogin')}</span>
                </Link>
            </div>
        </AuthLayout>
    );
}
