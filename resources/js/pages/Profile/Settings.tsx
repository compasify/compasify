import { Head, router, useForm, usePage } from '@inertiajs/react';
import { Copy, Key, Monitor, ShieldCheck, Trash2, Upload } from 'lucide-react';
import { useState } from 'react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { getInitials } from '@/lib/utils';
import type { Locale, SharedPageProps, ThemeMode, UserSummary } from '@/types/auth';
import type { ActiveSessionRow, PersonalApiToken } from '@/types/org';

export default function ProfileSettings({
    profile,
    sessions,
    apiTokens,
}: {
    profile: UserSummary;
    sessions: ActiveSessionRow[];
    apiTokens: PersonalApiToken[];
}) {
    const { t, locale } = useTranslation();
    const { theme, setTheme } = useTheme();
    const page = usePage<SharedPageProps>();
    const newApiToken = typeof page.flash?.new_api_token === 'string' ? page.flash.new_api_token : null;
    const [copied, setCopied] = useState(false);

    const profileForm = useForm({
        name: profile.name,
        email: profile.email,
        job_title: profile.job_title ?? '',
        department: profile.department ?? '',
        timezone: profile.timezone || 'UTC',
    });

    const avatarForm = useForm<{ avatar: File | null }>({
        avatar: null,
    });

    const passwordForm = useForm({
        current_password: '',
        password: '',
        password_confirmation: '',
    });

    const logoutDevicesForm = useForm({
        password: '',
    });

    const tokenForm = useForm({
        name: '',
    });

    const submitProfile = (e: React.FormEvent) => {
        e.preventDefault();
        profileForm.patch('/profile');
    };

    const submitAvatar = (e: React.FormEvent) => {
        e.preventDefault();
        if (!avatarForm.data.avatar) return;
        avatarForm.post('/profile/avatar', { forceFormData: true });
    };

    const submitPassword = (e: React.FormEvent) => {
        e.preventDefault();
        passwordForm.put('/profile/password', {
            onSuccess: () => passwordForm.reset(),
        });
    };

    const submitToken = (e: React.FormEvent) => {
        e.preventDefault();
        tokenForm.post('/profile/api-tokens', {
            onSuccess: () => tokenForm.reset(),
        });
    };

    const copyToken = async (text: string) => {
        await navigator.clipboard.writeText(text);
        setCopied(true);
        setTimeout(() => setCopied(false), 1500);
    };

    return (
        <AppShell>
            <Head title={t('profile.title')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('profile.title')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('profile.subtitle')}</p>
                </div>

                <div className="grid gap-6 lg:grid-cols-3">
                    <Card>
                        <CardHeader>
                            <CardTitle>{t('profile.avatarTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            <div className="flex items-center gap-4">
                                <Avatar className="h-16 w-16">
                                    {profile.avatar_url && <AvatarImage src={profile.avatar_url} alt={profile.name} />}
                                    <AvatarFallback className="text-lg">{getInitials(profile.name)}</AvatarFallback>
                                </Avatar>
                                <div className="min-w-0">
                                    <p className="truncate font-semibold">{profile.name}</p>
                                    <Badge variant={profile.email_verified_at ? 'success' : 'warning'}>
                                        {profile.email_verified_at ? t('common.verified') : t('common.unverified')}
                                    </Badge>
                                </div>
                            </div>

                            <form onSubmit={submitAvatar} className="space-y-2.5">
                                <Input
                                    type="file"
                                    accept="image/*"
                                    onChange={(e) => avatarForm.setData('avatar', e.target.files?.[0] ?? null)}
                                />
                                {avatarForm.errors.avatar && (
                                    <p className="text-xs text-[var(--danger-fg)]">{avatarForm.errors.avatar}</p>
                                )}
                                <Button
                                    type="submit"
                                    size="sm"
                                    variant="outline"
                                    disabled={avatarForm.processing || !avatarForm.data.avatar}
                                >
                                    <Upload className="h-3.5 w-3.5" />
                                    <span>{t('profile.uploadAvatar')}</span>
                                </Button>
                            </form>
                        </CardContent>
                    </Card>

                    <Card className="lg:col-span-2">
                        <CardHeader>
                            <CardTitle>{t('profile.detailsTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={submitProfile} className="space-y-4">
                                <div className="grid gap-4 sm:grid-cols-2">
                                    <div className="space-y-1">
                                        <Label htmlFor="prof-name">{t('auth.fullNameLabel')}</Label>
                                        <Input
                                            id="prof-name"
                                            value={profileForm.data.name}
                                            onChange={(e) => profileForm.setData('name', e.target.value)}
                                            required
                                        />
                                        {profileForm.errors.name && (
                                            <p className="text-xs text-[var(--danger-fg)]">{profileForm.errors.name}</p>
                                        )}
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="prof-email">{t('common.email')}</Label>
                                        <Input
                                            id="prof-email"
                                            type="email"
                                            value={profileForm.data.email}
                                            onChange={(e) => profileForm.setData('email', e.target.value)}
                                            required
                                        />
                                        {profileForm.errors.email && (
                                            <p className="text-xs text-[var(--danger-fg)]">
                                                {profileForm.errors.email}
                                            </p>
                                        )}
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="prof-job">{t('profile.jobTitleLabel')}</Label>
                                        <Input
                                            id="prof-job"
                                            value={profileForm.data.job_title}
                                            onChange={(e) => profileForm.setData('job_title', e.target.value)}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="prof-dept">{t('profile.departmentLabel')}</Label>
                                        <Input
                                            id="prof-dept"
                                            value={profileForm.data.department}
                                            onChange={(e) => profileForm.setData('department', e.target.value)}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="prof-tz">{t('profile.timezoneLabel')}</Label>
                                        <Input
                                            id="prof-tz"
                                            value={profileForm.data.timezone}
                                            onChange={(e) => profileForm.setData('timezone', e.target.value)}
                                        />
                                    </div>
                                </div>
                                <Button type="submit" disabled={profileForm.processing}>
                                    {profileForm.processing ? t('common.saving') : t('common.save')}
                                </Button>
                            </form>
                        </CardContent>
                    </Card>
                </div>

                <div className="grid gap-6 lg:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle>{t('profile.preferencesTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="grid gap-4 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label>{t('locale.label')}</Label>
                                <Select
                                    value={locale}
                                    onValueChange={(next: Locale) => {
                                        router.patch('/profile/locale', { locale: next }, { preserveScroll: true });
                                    }}
                                >
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="en">{t('locale.en')}</SelectItem>
                                        <SelectItem value="vi">{t('locale.vi')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>

                            <div className="space-y-1.5">
                                <Label>{t('theme.label')}</Label>
                                <Select value={theme} onValueChange={(next: ThemeMode) => setTheme(next)}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="light">{t('theme.light')}</SelectItem>
                                        <SelectItem value="dark">{t('theme.dark')}</SelectItem>
                                        <SelectItem value="system">{t('theme.system')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2">
                                <ShieldCheck className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('profile.passwordTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={submitPassword} className="space-y-3">
                                {profile.has_password && (
                                    <div className="space-y-1">
                                        <Label htmlFor="cur-pw">{t('profile.currentPasswordLabel')}</Label>
                                        <Input
                                            id="cur-pw"
                                            type="password"
                                            value={passwordForm.data.current_password}
                                            onChange={(e) => passwordForm.setData('current_password', e.target.value)}
                                        />
                                        {passwordForm.errors.current_password && (
                                            <p className="text-xs text-[var(--danger-fg)]">
                                                {passwordForm.errors.current_password}
                                            </p>
                                        )}
                                    </div>
                                )}
                                <div className="grid gap-3 sm:grid-cols-2">
                                    <div className="space-y-1">
                                        <Label htmlFor="new-pw">{t('profile.newPasswordLabel')}</Label>
                                        <Input
                                            id="new-pw"
                                            type="password"
                                            value={passwordForm.data.password}
                                            onChange={(e) => passwordForm.setData('password', e.target.value)}
                                            required
                                        />
                                        {passwordForm.errors.password && (
                                            <p className="text-xs text-[var(--danger-fg)]">
                                                {passwordForm.errors.password}
                                            </p>
                                        )}
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="conf-pw">{t('auth.confirmPasswordLabel')}</Label>
                                        <Input
                                            id="conf-pw"
                                            type="password"
                                            value={passwordForm.data.password_confirmation}
                                            onChange={(e) =>
                                                passwordForm.setData('password_confirmation', e.target.value)
                                            }
                                            required
                                        />
                                    </div>
                                </div>
                                <Button type="submit" size="sm" disabled={passwordForm.processing}>
                                    {t('profile.updatePassword')}
                                </Button>
                            </form>
                        </CardContent>
                    </Card>
                </div>

                <div className="grid gap-6 lg:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2">
                                <Monitor className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('profile.sessionsTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('profile.sessionsSubtitle')}</CardDescription>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            {sessions.length === 0 ? (
                                <p className="text-xs text-[var(--text-muted)]">{t('common.noResults')}</p>
                            ) : (
                                <div className="divide-y divide-[var(--border-subtle)]">
                                    {sessions.map((s) => (
                                        <div key={s.id} className="flex items-center justify-between py-2.5 text-xs">
                                            <div className="min-w-0 pr-3">
                                                <p className="truncate font-mono font-medium">
                                                    {s.ip_address || '127.0.0.1'}
                                                </p>
                                                <p className="truncate text-[var(--text-muted)]">
                                                    {s.user_agent || t('ui.browserSession')}
                                                </p>
                                            </div>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                onClick={() => router.delete(`/profile/sessions/${s.id}`)}
                                            >
                                                {t('profile.revokeSession')}
                                            </Button>
                                        </div>
                                    ))}
                                </div>
                            )}

                            {profile.has_password && (
                                <form
                                    onSubmit={(e) => {
                                        e.preventDefault();
                                        logoutDevicesForm.post('/profile/logout-other-devices', {
                                            onSuccess: () => logoutDevicesForm.reset(),
                                        });
                                    }}
                                    className="flex items-center gap-2 border-t border-[var(--border-subtle)] pt-3"
                                >
                                    <Input
                                        type="password"
                                        placeholder={t('profile.currentPasswordLabel')}
                                        value={logoutDevicesForm.data.password}
                                        onChange={(e) => logoutDevicesForm.setData('password', e.target.value)}
                                        required
                                    />
                                    <Button
                                        type="submit"
                                        size="sm"
                                        variant="outline"
                                        disabled={logoutDevicesForm.processing}
                                    >
                                        {t('profile.logoutOtherDevices')}
                                    </Button>
                                </form>
                            )}
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2">
                                <Key className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('profile.apiTokensTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('profile.apiTokensSubtitle')}</CardDescription>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            {newApiToken && (
                                <div className="rounded-md border border-[var(--border-default)] bg-[var(--status-done-bg)] p-3 text-xs text-[var(--status-done-fg)] space-y-2">
                                    <p className="font-semibold">{t('profile.newTokenWarning')}</p>
                                    <div className="flex items-center gap-2">
                                        <code className="flex-1 break-all rounded bg-black/10 px-2 py-1 font-mono">
                                            {newApiToken}
                                        </code>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => void copyToken(newApiToken)}
                                        >
                                            <Copy className="h-3.5 w-3.5" />
                                            <span>{copied ? t('common.copied') : t('common.copy')}</span>
                                        </Button>
                                    </div>
                                </div>
                            )}

                            <form onSubmit={submitToken} className="flex items-center gap-2">
                                <Input
                                    value={tokenForm.data.name}
                                    onChange={(e) => tokenForm.setData('name', e.target.value)}
                                    placeholder={t('profile.tokenNamePlaceholder')}
                                    required
                                />
                                <Button type="submit" size="sm" disabled={tokenForm.processing}>
                                    {t('profile.createToken')}
                                </Button>
                            </form>

                            <div className="divide-y divide-[var(--border-subtle)]">
                                {apiTokens.map((tok) => (
                                    <div key={tok.id} className="flex items-center justify-between py-2 text-xs">
                                        <div>
                                            <p className="font-semibold">{tok.name}</p>
                                            <p className="font-mono text-[var(--text-muted)]">
                                                {tok.token_prefix}•••••••• ·{' '}
                                                {tok.last_used_at
                                                    ? `${t('profile.lastUsed')}: ${tok.last_used_at.slice(0, 10)}`
                                                    : t('profile.neverUsed')}
                                            </p>
                                        </div>
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            onClick={() => router.delete(`/profile/api-tokens/${tok.id}`)}
                                            aria-label={t('common.delete')}
                                        >
                                            <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
                                        </Button>
                                    </div>
                                ))}
                            </div>
                        </CardContent>
                    </Card>
                </div>
            </div>
        </AppShell>
    );
}
