import { Head, Link, useForm } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';

export default function Register() {
    const { t, locale } = useTranslation();
    const form = useForm({
        name: '',
        email: '',
        password: '',
        password_confirmation: '',
        organization_name: '',
        locale,
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/register');
    };

    return (
        <AuthLayout>
            <Head title={t('auth.registerTitle')} />
            <div className="space-y-1.5 pb-5 text-center">
                <h1 className="text-xl font-bold tracking-tight">{t('auth.registerTitle')}</h1>
                <p className="text-sm text-[var(--text-muted)]">{t('auth.registerSubtitle')}</p>
            </div>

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
                        onChange={(e) => form.setData('email', e.target.value)}
                        required
                    />
                    {form.errors.email && <p className="text-xs text-[var(--danger-fg)]">{form.errors.email}</p>}
                </div>

                <div className="space-y-1">
                    <Label htmlFor="organization_name">{t('auth.workspaceNameLabel')}</Label>
                    <Input
                        id="organization_name"
                        value={form.data.organization_name}
                        onChange={(e) => form.setData('organization_name', e.target.value)}
                        placeholder={t('auth.workspacePlaceholder')}
                    />
                    {form.errors.organization_name && (
                        <p className="text-xs text-[var(--danger-fg)]">{form.errors.organization_name}</p>
                    )}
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

            <p className="mt-5 text-center text-xs text-[var(--text-muted)]">
                {t('auth.alreadyHaveAccount')}{' '}
                <Link href="/login" className="font-semibold text-[var(--accent-fg)] hover:underline">
                    {t('auth.signInLink')}
                </Link>
            </p>
        </AuthLayout>
    );
}
