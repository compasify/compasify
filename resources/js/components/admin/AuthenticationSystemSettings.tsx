import { useForm } from '@inertiajs/react';
import { Check, KeyRound, LayoutGrid, ShieldCheck } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

type OidcDisplayMode = 'sso_button' | 'direct_buttons';

export function AuthenticationSystemSettings({ oidcLoginDisplayMode }: { oidcLoginDisplayMode: OidcDisplayMode }) {
    const { t } = useTranslation();
    const form = useForm({
        oidc_login_display_mode: oidcLoginDisplayMode,
    });

    const isDirty = form.data.oidc_login_display_mode !== oidcLoginDisplayMode;

    function handleSubmit(event: React.FormEvent) {
        event.preventDefault();
        form.patch('/admin/system-settings', {
            preserveScroll: true,
            preserveState: true,
        });
    }

    const options: {
        value: OidcDisplayMode;
        title: string;
        description: string;
        badge: string;
        badgeVariant: 'primary' | 'default';
        icon: typeof ShieldCheck;
    }[] = [
        {
            value: 'sso_button',
            title: t('systemSettings.auth.ssoButtonTitle'),
            description: t('systemSettings.auth.ssoButtonDesc'),
            badge: t('systemSettings.auth.ssoButtonBadge'),
            badgeVariant: 'primary',
            icon: ShieldCheck,
        },
        {
            value: 'direct_buttons',
            title: t('systemSettings.auth.directButtonsTitle'),
            description: t('systemSettings.auth.directButtonsDesc'),
            badge: t('systemSettings.auth.directButtonsBadge'),
            badgeVariant: 'default',
            icon: LayoutGrid,
        },
    ];

    return (
        <form onSubmit={handleSubmit} className="space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <KeyRound className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.auth.oidcCardTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.auth.oidcCardDesc')}</CardDescription>
                </CardHeader>

                <CardContent className="space-y-3">
                    <div
                        role="radiogroup"
                        aria-label={t('systemSocial.oidcDisplayModeLabel')}
                        className="grid gap-3 sm:grid-cols-2"
                    >
                        {options.map((opt) => {
                            const Icon = opt.icon;
                            const selected = form.data.oidc_login_display_mode === opt.value;
                            return (
                                <button
                                    key={opt.value}
                                    type="button"
                                    role="radio"
                                    aria-checked={selected}
                                    data-testid={`oidc-display-mode-${opt.value}`}
                                    onClick={() => form.setData('oidc_login_display_mode', opt.value)}
                                    className={cn(
                                        'group relative flex flex-col items-start gap-2.5 rounded-lg border p-4 text-left transition-all cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]',
                                        selected
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/60 ring-1 ring-[var(--accent-primary)]/30'
                                            : 'border-[var(--border-default)] bg-[var(--bg-surface)]/50 hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]/40',
                                    )}
                                >
                                    <div className="flex w-full items-center justify-between gap-2">
                                        <div className="flex items-center gap-2">
                                            <div
                                                className={cn(
                                                    'flex size-7 items-center justify-center rounded-md',
                                                    selected
                                                        ? 'bg-[var(--accent-primary)] text-white'
                                                        : 'bg-[var(--bg-subtle)] text-[var(--text-muted)]',
                                                )}
                                            >
                                                <Icon className="size-4" />
                                            </div>
                                            <Badge variant={opt.badgeVariant}>{opt.badge}</Badge>
                                        </div>
                                        <span
                                            className={cn(
                                                'flex size-4 items-center justify-center rounded-full border transition-colors',
                                                selected
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-primary)] text-white'
                                                    : 'border-[var(--border-strong)] bg-[var(--bg-canvas)]',
                                            )}
                                        >
                                            {selected && <Check className="size-2.5 stroke-[3]" />}
                                        </span>
                                    </div>
                                    <div className="space-y-1">
                                        <p className="text-sm font-semibold text-[var(--text-primary)]">{opt.title}</p>
                                        <p className="text-xs leading-relaxed text-[var(--text-muted)]">
                                            {opt.description}
                                        </p>
                                    </div>
                                </button>
                            );
                        })}
                    </div>

                    {form.errors.oidc_login_display_mode && (
                        <p role="alert" className="text-xs text-[var(--danger-fg)]">
                            {form.errors.oidc_login_display_mode}
                        </p>
                    )}
                </CardContent>

                <div className="flex flex-wrap items-center justify-between gap-3 rounded-b-lg border-t border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-5 py-3">
                    <span className="text-xs text-[var(--text-muted)]">
                        {isDirty ? t('systemSettings.actions.unsavedHint') : '\u00A0'}
                    </span>
                    <div className="flex items-center gap-2">
                        {isDirty && (
                            <Button
                                type="button"
                                size="sm"
                                variant="ghost"
                                onClick={() => form.setData('oidc_login_display_mode', oidcLoginDisplayMode)}
                                disabled={form.processing}
                            >
                                {t('systemSettings.actions.discard')}
                            </Button>
                        )}
                        <Button type="submit" size="sm" disabled={form.processing || !isDirty}>
                            {form.processing ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </div>
            </Card>
        </form>
    );
}
