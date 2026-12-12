import { Head, Link, useForm, usePage } from '@inertiajs/react';
import { Globe, ShieldCheck } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Separator } from '@/components/ui/separator';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';
import type { SharedPageProps } from '@/types/auth';
import type { OidcPublicProviderDto } from '@/types/integrations';

export default function Login({
    oidcProviders = [],
    ldapEnabled = false,
}: {
    oidcProviders?: OidcPublicProviderDto[];
    ldapEnabled?: boolean;
}) {
    const { t } = useTranslation();
    const { oauthProviders } = usePage<SharedPageProps>().props;
    const form = useForm({
        email: '',
        password: '',
        remember: false,
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/login');
    };

    return (
        <AuthLayout>
            <Head title={t('auth.loginTitle')} />
            <div className="space-y-1.5 pb-5 text-center">
                <h1 className="text-xl font-bold tracking-tight">{t('auth.loginTitle')}</h1>
                <p className="text-sm text-[var(--text-muted)]">{t('auth.loginSubtitle')}</p>
            </div>

            <form onSubmit={submit} className="space-y-4">
                <div className="space-y-1.5">
                    <Label htmlFor="email">{ldapEnabled ? t('auth.emailOrUsernameLabel') : t('auth.emailLabel')}</Label>
                    <Input
                        id="email"
                        type="text"
                        autoComplete="username"
                        value={form.data.email}
                        onChange={(e) => form.setData('email', e.target.value)}
                        placeholder={ldapEnabled ? t('auth.emailOrUsernamePlaceholder') : undefined}
                        required
                    />
                    {ldapEnabled && (
                        <p className="flex items-center gap-1 text-[11px] text-[var(--text-muted)]">
                            <ShieldCheck className="h-3.5 w-3.5 text-[var(--accent-fg)] shrink-0" />
                            <span>{t('auth.ldapEnabledHint')}</span>
                        </p>
                    )}
                    {form.errors.email && <p className="text-xs text-[var(--danger-fg)]">{form.errors.email}</p>}
                </div>

                <div className="space-y-1.5">
                    <div className="flex items-center justify-between">
                        <Label htmlFor="password">{t('auth.passwordLabel')}</Label>
                        <Link href="/forgot-password" className="text-xs text-[var(--accent-fg)] hover:underline">
                            {t('auth.forgotPassword')}
                        </Link>
                    </div>
                    <Input
                        id="password"
                        type="password"
                        autoComplete="current-password"
                        value={form.data.password}
                        onChange={(e) => form.setData('password', e.target.value)}
                        required
                    />
                    {form.errors.password && <p className="text-xs text-[var(--danger-fg)]">{form.errors.password}</p>}
                </div>

                <div className="flex items-center gap-2">
                    <Checkbox
                        id="remember"
                        checked={form.data.remember}
                        onCheckedChange={(checked) => form.setData('remember', Boolean(checked))}
                    />
                    <Label htmlFor="remember" className="font-normal text-xs cursor-pointer">
                        {t('auth.rememberMe')}
                    </Label>
                </div>

                <Button type="submit" className="w-full" disabled={form.processing} data-testid="login-submit">
                    {t('auth.loginButton')}
                </Button>
            </form>

            {oidcProviders.length > 0 && (
                <div className="mt-5 space-y-2" data-testid="oidc-sso-section">
                    <div className="flex items-center gap-3">
                        <Separator className="flex-1" />
                        <span className="text-xs uppercase text-[var(--text-muted)]">{t('auth.ssoSectionTitle')}</span>
                        <Separator className="flex-1" />
                    </div>
                    <div className="space-y-2">
                        {oidcProviders.map((provider) => (
                            <Button key={provider.slug} asChild variant="outline" className="w-full justify-between">
                                <a
                                    href={`/auth/oidc/${provider.slug}/redirect`}
                                    data-testid={`oidc-sso-${provider.slug}`}
                                >
                                    <span className="flex items-center gap-2">
                                        <Globe className="h-4 w-4 text-[var(--accent-fg)]" />
                                        <span>{t('auth.continueWithOidc', { name: provider.name })}</span>
                                    </span>
                                    <Badge variant="outline" className="text-[10px] uppercase">
                                        {provider.provider_preset}
                                    </Badge>
                                </a>
                            </Button>
                        ))}
                    </div>
                </div>
            )}

            <div className="my-5 flex items-center gap-3">
                <Separator className="flex-1" />
                <span className="text-xs uppercase text-[var(--text-muted)]">{t('auth.orContinueWith')}</span>
                <Separator className="flex-1" />
            </div>

            <div className="space-y-2">
                <Button asChild variant="outline" className="w-full justify-between">
                    <a href="/auth/google/redirect" data-testid="oauth-google">
                        <span>{t('auth.continueWithGoogle')}</span>
                        {oauthProviders.stubMode && <Badge variant="default">{t('auth.stubBadge')}</Badge>}
                    </a>
                </Button>
                <Button asChild variant="outline" className="w-full justify-between">
                    <a href="/auth/github/redirect" data-testid="oauth-github">
                        <span>{t('auth.continueWithGithub')}</span>
                        {oauthProviders.stubMode && <Badge variant="default">{t('auth.stubBadge')}</Badge>}
                    </a>
                </Button>
                <Button asChild variant="outline" className="w-full justify-between">
                    <a href="/auth/microsoft/redirect" data-testid="oauth-microsoft">
                        <span>{t('auth.continueWithMicrosoft')}</span>
                        {oauthProviders.stubMode && <Badge variant="default">{t('auth.stubBadge')}</Badge>}
                    </a>
                </Button>
            </div>

            <p className="mt-6 text-center text-xs text-[var(--text-muted)]">
                {t('auth.noAccount')}{' '}
                <Link href="/register" className="font-semibold text-[var(--accent-fg)] hover:underline">
                    {t('auth.createAccount')}
                </Link>
            </p>
        </AuthLayout>
    );
}
