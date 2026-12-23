import { Head, Link, useForm, usePage } from '@inertiajs/react';
import { Lock } from 'lucide-react';
import { SocialLoginButtons } from '@/components/auth/SocialLoginButtons';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';
import { resolveSupportHref } from '@/lib/branding';
import type { SharedPageProps } from '@/types/auth';

export default function Register({
    registrationOpen = true,
    allowedSignupDomains = [],
    invitedEmail = null,
}: {
    registrationOpen?: boolean;
    allowedSignupDomains?: string[];
    invitedEmail?: string | null;
}) {
    const { t, locale } = useTranslation();
    const page = usePage<SharedPageProps>();
    const branding = page.props?.systemBranding;
    const supportHref = resolveSupportHref(branding);
    const form = useForm({
        name: '',
        email: invitedEmail ?? '',
        password: '',
        password_confirmation: '',
        locale,
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/register');
    };

    if (!registrationOpen) {
        return (
            <AuthLayout>
                <Head title={t('auth.registerTitle')} />
                <div className="space-y-4 py-2 text-center" data-testid="registration-closed-card">
                    <div className="mx-auto flex size-11 items-center justify-center rounded-xl bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                        <Lock className="size-5" />
                    </div>
                    <div className="space-y-1.5">
                        <h1 className="text-lg font-bold tracking-tight">{t('auth.registrationClosedTitle')}</h1>
                        <p className="text-sm text-[var(--text-muted)]">{t('auth.registrationClosedDesc')}</p>
                    </div>
                    <div className="flex flex-wrap items-center justify-center gap-2 pt-2">
                        <Button asChild size="sm">
                            <Link href="/login">{t('auth.signInLink')}</Link>
                        </Button>
                        {supportHref && (
                            <Button asChild variant="outline" size="sm">
                                <a
                                    href={supportHref}
                                    target={supportHref.startsWith('http') ? '_blank' : undefined}
                                    rel={supportHref.startsWith('http') ? 'noopener noreferrer' : undefined}
                                >
                                    {t('nav.support')}
                                </a>
                            </Button>
                        )}
                    </div>
                </div>
            </AuthLayout>
        );
    }

    return (
        <AuthLayout>
            <Head title={t('auth.registerTitle')} />
            <div className="space-y-1.5 pb-5 text-center">
                <h1 className="text-xl font-bold tracking-tight">{t('auth.registerTitle')}</h1>
                <p className="text-sm text-[var(--text-muted)]">{t('auth.registerSubtitle')}</p>
            </div>

            {!invitedEmail && allowedSignupDomains.length > 0 && (
                <div
                    data-testid="allowed-signup-domains-hint"
                    className="mb-4 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-xs text-[var(--text-secondary)]"
                >
                    {t('auth.allowedDomainsHint', {
                        domains: allowedSignupDomains.map((d) => `@${d}`).join(', '),
                    })}
                </div>
            )}

            <form onSubmit={submit} className="space-y-3.5">
                <div className="space-y-1">
                    <Label htmlFor="name">{t('auth.fullNameLabel')}</Label>
                    <Input
                        id="name"
                        value={form.data.name}
                        onChange={(e) => form.setData('name', e.target.value)}
                        required
                    />
                    {form.errors.name && <p className="text-xs text-[var(--danger-fg)]">{form.errors.name}</p>}
                </div>

                <div className="space-y-1">
                    <Label htmlFor="email">{t('auth.emailLabel')}</Label>
                    <Input
                        id="email"
                        type="email"
                        autoComplete="username"
                        value={form.data.email}
                        readOnly={Boolean(invitedEmail)}
                        onChange={(e) => form.setData('email', e.target.value)}
                        required
                    />
                    {form.errors.email && <p className="text-xs text-[var(--danger-fg)]">{form.errors.email}</p>}
                </div>

                <div className="space-y-1">
                    <Label htmlFor="password">{t('auth.passwordLabel')}</Label>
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

                <div className="space-y-1">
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

                <Button type="submit" className="w-full" disabled={form.processing} data-testid="register-submit">
                    {t('auth.registerButton')}
                </Button>
            </form>

            <SocialLoginButtons />

            <p className="mt-5 text-center text-xs text-[var(--text-muted)]">
                {t('auth.alreadyHaveAccount')}{' '}
                <Link href="/login" className="font-semibold text-[var(--accent-fg)] hover:underline">
                    {t('auth.signInLink')}
                </Link>
            </p>
        </AuthLayout>
    );
}
