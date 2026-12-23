import { Head, Link, useForm } from '@inertiajs/react';
import { Building2, Globe, Info, KeyRound, Lock, ShieldCheck } from 'lucide-react';
import { useState } from 'react';
import { SocialLoginButtons } from '@/components/auth/SocialLoginButtons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Separator } from '@/components/ui/separator';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';
import type { OidcPublicProviderDto } from '@/types/integrations';

interface OrgLoginContext {
    slug: string;
    name: string;
    icon_url: string | null;
}

export default function Login({
    oidcProviders = [],
    hasSsoProviders = false,
    ldapEnabled = false,
    allowPasswordLogin = true,
    allowPublicRegistration = true,
    loginWelcomeMessage = null,
    orgContext = null,
    prefillEmail = null,
}: {
    oidcProviders?: OidcPublicProviderDto[];
    hasSsoProviders?: boolean;
    ldapEnabled?: boolean;
    allowPasswordLogin?: boolean;
    allowPublicRegistration?: boolean;
    loginWelcomeMessage?: string | null;
    orgContext?: OrgLoginContext | null;
    prefillEmail?: string | null;
}) {
    const { t } = useTranslation();
    const [showAdminBreakGlass, setShowAdminBreakGlass] = useState(false);
    const form = useForm({
        email: prefillEmail ?? '',
        password: '',
        remember: false,
        org_slug: orgContext?.slug ?? '',
    });

    const showPasswordForm = allowPasswordLogin || ldapEnabled || showAdminBreakGlass;

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/login');
    };

    return (
        <AuthLayout>
            <Head title={orgContext ? `${orgContext.name} — ${t('auth.loginTitle')}` : t('auth.loginTitle')} />
            <div className="space-y-1.5 pb-5 text-center">
                {orgContext && (
                    <div
                        className="mb-3 flex items-center justify-between rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-left text-xs"
                        data-testid="org-login-banner"
                    >
                        <span className="flex items-center gap-2 font-medium text-[var(--text-primary)]">
                            <Building2 className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{orgContext.name}</span>
                        </span>
                        <Link href="/login" className="text-[var(--accent-fg)] hover:underline">
                            {t('auth.switchToStandardLogin')}
                        </Link>
                    </div>
                )}
                <h1 className="text-xl font-bold tracking-tight">{t('auth.loginTitle')}</h1>
                <p className="text-sm text-[var(--text-muted)]">{t('auth.loginSubtitle')}</p>
            </div>

            {loginWelcomeMessage && (
                <div
                    data-testid="login-welcome-message"
                    className="mb-4 flex items-start gap-2 rounded-lg border border-[var(--info-fg)]/20 bg-[var(--info-bg)] px-3.5 py-2.5 text-xs leading-relaxed text-[var(--info-fg)]"
                >
                    <Info className="mt-0.5 size-4 shrink-0" />
                    <span className="whitespace-pre-line">{loginWelcomeMessage}</span>
                </div>
            )}

            {!allowPasswordLogin && !ldapEnabled && (
                <div
                    data-testid="password-login-disabled-notice"
                    className="mb-4 flex items-start gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-subtle)] px-3.5 py-2.5 text-xs text-[var(--text-secondary)]"
                >
                    <Lock className="mt-0.5 size-4 shrink-0 text-[var(--text-muted)]" />
                    <span>{t('auth.passwordLoginDisabledNotice')}</span>
                </div>
            )}

            {showPasswordForm && (
                <form onSubmit={submit} className="space-y-4">
                    <div className="space-y-1.5">
                        <Label htmlFor="email">
                            {ldapEnabled ? t('auth.emailOrUsernameLabel') : t('auth.emailLabel')}
                        </Label>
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

                    <div className="grid grid-cols-[1fr_auto] items-center gap-y-1.5">
                        <Label htmlFor="password" className="justify-self-start">
                            {t('auth.passwordLabel')}
                        </Label>
                        <Input
                            id="password"
                            type="password"
                            autoComplete="current-password"
                            value={form.data.password}
                            onChange={(e) => form.setData('password', e.target.value)}
                            className="col-span-2 row-start-2"
                            required
                        />
                        {/* After the input in the DOM so Tab goes from email straight to password. */}
                        <Link
                            href="/forgot-password"
                            className="col-start-2 row-start-1 text-xs text-[var(--accent-fg)] hover:underline"
                        >
                            {t('auth.forgotPassword')}
                        </Link>
                        {form.errors.password && (
                            <p className="col-span-2 text-xs text-[var(--danger-fg)]">{form.errors.password}</p>
                        )}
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
            )}

            {oidcProviders.length > 0 ? (
                <div className="mt-5 space-y-2" data-testid="oidc-sso-section">
                    {showPasswordForm && (
                        <div className="flex items-center gap-3">
                            <Separator className="flex-1" />
                            <span className="text-xs uppercase text-[var(--text-muted)]">
                                {t('auth.ssoSectionTitle')}
                            </span>
                            <Separator className="flex-1" />
                        </div>
                    )}
                    <div className="space-y-2">
                        {oidcProviders.map((provider) => (
                            <Button key={provider.slug} asChild variant="outline" className="w-full justify-between">
                                <a
                                    href={`/auth/oidc/${provider.slug}/redirect${
                                        form.data.email.includes('@')
                                            ? `?login_hint=${encodeURIComponent(form.data.email.trim())}`
                                            : ''
                                    }`}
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
            ) : (
                hasSsoProviders && (
                    <div className="mt-5 space-y-2" data-testid="sso-discovery-section">
                        {showPasswordForm && (
                            <div className="flex items-center gap-3">
                                <Separator className="flex-1" />
                                <span className="text-xs uppercase text-[var(--text-muted)]">
                                    {t('auth.ssoSectionTitle')}
                                </span>
                                <Separator className="flex-1" />
                            </div>
                        )}
                        <Button asChild variant="outline" className="w-full justify-start">
                            <Link href="/login/sso" data-testid="sso-login-button">
                                <KeyRound className="mr-2 h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('auth.continueWithSso')}</span>
                            </Link>
                        </Button>
                    </div>
                )
            )}

            <SocialLoginButtons />

            {!allowPasswordLogin && !ldapEnabled && !showAdminBreakGlass && (
                <div className="mt-5 text-center">
                    <button
                        type="button"
                        onClick={() => setShowAdminBreakGlass(true)}
                        data-testid="admin-break-glass-toggle"
                        className="text-xs text-[var(--text-muted)] underline-offset-2 hover:text-[var(--text-primary)] hover:underline cursor-pointer"
                    >
                        {t('auth.adminPasswordSignIn')}
                    </button>
                </div>
            )}

            {allowPublicRegistration && (
                <p className="mt-6 text-center text-xs text-[var(--text-muted)]">
                    {t('auth.noAccount')}{' '}
                    <Link href="/register" className="font-semibold text-[var(--accent-fg)] hover:underline">
                        {t('auth.createAccount')}
                    </Link>
                </p>
            )}
        </AuthLayout>
    );
}
