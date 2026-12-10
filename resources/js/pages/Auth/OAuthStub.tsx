import { Head, Link, useForm } from '@inertiajs/react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';

export default function OAuthStub({ provider, state }: { provider: string; state: string }) {
    const { t } = useTranslation();
    const providerLabel = provider.charAt(0).toUpperCase() + provider.slice(1);
    const form = useForm({
        name: `${providerLabel} Demo User`,
        email: `${provider}-user@example.com`,
        provider_id: `${provider}-stub-1001`,
        verified: true,
        state,
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post(`/auth/${provider}/stub`);
    };

    return (
        <AuthLayout>
            <Head title={t('auth.oauthStubTitle', { provider: providerLabel })} />
            <div className="space-y-2 pb-5 text-center">
                <Badge variant="primary">{t('auth.stubBadge')}</Badge>
                <h1 className="text-xl font-bold">{t('auth.oauthStubTitle', { provider: providerLabel })}</h1>
                <p className="text-xs text-[var(--text-muted)]">{t('auth.oauthStubSubtitle')}</p>
            </div>

            <form onSubmit={submit} className="space-y-3.5">
                <div className="space-y-1">
                    <Label htmlFor="stub-name">{t('auth.fullNameLabel')}</Label>
                    <Input
                        id="stub-name"
                        value={form.data.name}
                        onChange={(e) => form.setData('name', e.target.value)}
                        required
                    />
                </div>

                <div className="space-y-1">
                    <Label htmlFor="stub-email">{t('auth.emailLabel')}</Label>
                    <Input
                        id="stub-email"
                        type="email"
                        value={form.data.email}
                        onChange={(e) => form.setData('email', e.target.value)}
                        required
                    />
                </div>

                <div className="space-y-1">
                    <Label htmlFor="stub-pid">{t('auth.oauthProviderId')}</Label>
                    <Input
                        id="stub-pid"
                        value={form.data.provider_id}
                        onChange={(e) => form.setData('provider_id', e.target.value)}
                        required
                    />
                </div>

                <div className="flex items-center gap-2 pt-1">
                    <Checkbox
                        id="stub-verified"
                        checked={form.data.verified}
                        onCheckedChange={(v) => form.setData('verified', Boolean(v))}
                    />
                    <Label htmlFor="stub-verified" className="text-xs font-normal cursor-pointer">
                        {t('auth.oauthVerifiedEmail')}
                    </Label>
                </div>

                <Button type="submit" className="w-full" disabled={form.processing} data-testid="oauth-stub-submit">
                    {t('auth.oauthAuthorizeButton')}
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
