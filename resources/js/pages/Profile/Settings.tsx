import { Head, router, useForm, usePage } from '@inertiajs/react';
import { Clock, FolderLock, Key, Link2, Lock, LockOpen, ShieldCheck, Trash2, Unlink, Upload } from 'lucide-react';
import { useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { SocialProviderIcon } from '@/components/auth/SocialLoginButtons';
import { AssistantKeyTools } from '@/components/profile/AssistantToolPicker';
import { ConnectAiAssistant } from '@/components/profile/ConnectAiAssistant';
import { SessionManager } from '@/components/profile/SessionManager';
import { TwoFactorSettings } from '@/components/profile/TwoFactorSettings';
import { AgentRuntimePreference, type AgentRuntimeSetting } from '@/components/settings/AgentRuntimePreference';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
    AlertDialogTrigger,
} from '@/components/ui/alert-dialog';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Combobox } from '@/components/ui/combobox';
import { CopyableText } from '@/components/ui/copyable-text';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { cn, getInitials } from '@/lib/utils';
import type {
    ConnectedSocialAccountDto,
    Locale,
    SharedPageProps,
    SocialProviderName,
    ThemeMode,
    UserSummary,
} from '@/types/auth';
import type {
    ActiveSessionRow,
    AssistantTool,
    PersonalApiToken,
    TokenScopeProjectOption,
    TwoFactorStatusDto,
} from '@/types/org';

const DEFAULT_TWO_FACTOR: TwoFactorStatusDto = {
    enabled: false,
    pending_confirmation: false,
    confirmed_at: null,
    recovery_codes_remaining: 0,
    required_by_org: false,
};

const PROFILE_TABS = ['profile', 'security', 'ai'] as const;
type ProfileTab = (typeof PROFILE_TABS)[number];

const TOKEN_LIFETIME_DAYS = ['7', '30', '90', '180', '365'];
const DEFAULT_TOKEN_LIFETIME = '90';
const NO_EXPIRY = 'never';

function tabFromUrl(): ProfileTab {
    if (typeof window === 'undefined') return 'profile';
    const param = new URLSearchParams(window.location.search).get('tab');
    return PROFILE_TABS.find((tab) => tab === param) ?? 'profile';
}

export default function ProfileSettings({
    profile,
    workHoursConfig,
    sessions,
    apiTokens,
    twoFactor = DEFAULT_TWO_FACTOR,
    availableProjects = [],
    availableTokenScopes = [],
    agentRuntime,
    connectedSocialAccounts = [],
    canDisconnectSocial = true,
    mcpUrl = null,
    assistantTools = [],
}: {
    profile: UserSummary;
    workHoursConfig?: UserSummary['work_hours_config'];
    sessions: ActiveSessionRow[];
    apiTokens: PersonalApiToken[];
    twoFactor?: TwoFactorStatusDto;
    availableProjects?: TokenScopeProjectOption[];
    availableTokenScopes?: string[];
    agentRuntime?: AgentRuntimeSetting;
    connectedSocialAccounts?: ConnectedSocialAccountDto[];
    canDisconnectSocial?: boolean;
    mcpUrl?: string | null;
    assistantTools?: AssistantTool[];
}) {
    const { t, locale } = useTranslation();
    const { theme, setTheme } = useTheme();
    const page = usePage<SharedPageProps>();
    const { oauthProviders } = page.props;
    const newApiToken = typeof page.flash?.new_api_token === 'string' ? page.flash.new_api_token : null;
    const avatarInput = useRef<HTMLInputElement>(null);
    const [tab, setTab] = useState<ProfileTab>(() => {
        if (newApiToken) return 'ai';
        if (twoFactor.required_by_org && !twoFactor.enabled) return 'security';
        return tabFromUrl();
    });
    const selectTab = (next: string) => {
        setTab(next as ProfileTab);
        const url = new URL(window.location.href);
        url.searchParams.set('tab', next);
        window.history.replaceState(window.history.state, '', url.toString());
    };
    const [projectScopeMode, setProjectScopeMode] = useState<'all' | 'specific'>('all');

    const projectMap = useMemo(() => {
        const map = new Map<number, TokenScopeProjectOption>();
        for (const p of availableProjects) {
            map.set(p.id, p);
        }
        return map;
    }, [availableProjects]);

    const profileForm = useForm({
        name: profile.name,
        email: profile.email,
        job_title: profile.job_title ?? '',
        department: profile.department ?? '',
        timezone: profile.timezone || 'UTC',
    });

    const timezoneOptions = useMemo(
        () =>
            [...new Set(['UTC', profile.timezone || 'UTC', ...Intl.supportedValuesOf('timeZone')])].map((zone) => ({
                value: zone,
                label: zone,
            })),
        [profile.timezone],
    );

    const avatarForm = useForm<{ avatar: File | null }>({
        avatar: null,
    });

    const passwordForm = useForm({
        current_password: '',
        password: '',
        password_confirmation: '',
    });

    const initialWorkCfg = workHoursConfig ?? profile.work_hours_config ?? {};
    const availabilityForm = useForm({
        work_can_wait_enabled: Boolean(initialWorkCfg.enabled),
        start_hour: String(initialWorkCfg.start_hour ?? 9),
        end_hour: String(initialWorkCfg.end_hour ?? 17),
        ooo_until: profile.ooo_until ? profile.ooo_until.slice(0, 16) : '',
        ooo_message: profile.ooo_message ?? '',
    });

    const submitAvailability = (e: React.FormEvent) => {
        e.preventDefault();
        availabilityForm.transform((data) => ({
            work_hours_config: {
                enabled: data.work_can_wait_enabled,
                start_hour: Number.parseInt(data.start_hour, 10) || 9,
                end_hour: Number.parseInt(data.end_hour, 10) || 17,
                days: [1, 2, 3, 4, 5],
            },
            ooo_until: data.ooo_until ? new Date(data.ooo_until).toISOString() : null,
            ooo_message: data.ooo_message.trim() || null,
        }));
        availabilityForm.put('/profile/availability', {
            preserveScroll: true,
            onSuccess: () => toast.success(t('availability.savedToast')),
        });
    };

    const tokenForm = useForm<{
        name: string;
        scopes: string[];
        project_ids: number[];
        expires_in_days: string;
    }>({
        name: '',
        scopes: [],
        project_ids: [],
        expires_in_days: DEFAULT_TOKEN_LIFETIME,
    });

    const submitProfile = (e: React.FormEvent) => {
        e.preventDefault();
        profileForm.patch('/profile');
    };

    const uploadAvatar = (file: File | undefined) => {
        if (!file) return;
        avatarForm.transform(() => ({ avatar: file }));
        avatarForm.post('/profile/avatar', { forceFormData: true, preserveScroll: true });
    };

    const submitPassword = (e: React.FormEvent) => {
        e.preventDefault();
        passwordForm.put('/profile/password', {
            onSuccess: () => passwordForm.reset(),
        });
    };

    const toggleTokenScope = (scope: string) => {
        const exists = tokenForm.data.scopes.includes(scope);
        tokenForm.setData(
            'scopes',
            exists ? tokenForm.data.scopes.filter((s) => s !== scope) : [...tokenForm.data.scopes, scope],
        );
    };

    const toggleTokenProject = (projectId: number) => {
        const exists = tokenForm.data.project_ids.includes(projectId);
        tokenForm.setData(
            'project_ids',
            exists
                ? tokenForm.data.project_ids.filter((id) => id !== projectId)
                : [...tokenForm.data.project_ids, projectId],
        );
    };

    const toggleTokenLock = (token: PersonalApiToken) => {
        const url = `/profile/api-tokens/${token.id}/suspend`;
        if (token.disabled_at) {
            router.delete(url, { preserveScroll: true });
        } else {
            router.post(url, {}, { preserveScroll: true });
        }
    };

    const submitToken = (e: React.FormEvent) => {
        e.preventDefault();
        tokenForm.transform((data) => ({
            name: data.name,
            scopes: data.scopes,
            project_ids: projectScopeMode === 'specific' && data.project_ids.length > 0 ? data.project_ids : null,
            expires_in_days: data.expires_in_days === NO_EXPIRY ? null : Number(data.expires_in_days),
        }));
        tokenForm.post('/profile/api-tokens', {
            preserveScroll: true,
            onSuccess: () => {
                tokenForm.reset();
                setProjectScopeMode('all');
            },
        });
    };

    return (
        <AppShell>
            <Head title={t('profile.title')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('profile.title')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('profile.subtitle')}</p>
                </div>

                <Tabs value={tab} onValueChange={selectTab}>
                    <TabsList>
                        <TabsTrigger value="profile">{t('profile.tabs.profile')}</TabsTrigger>
                        <TabsTrigger value="security">{t('profile.tabs.security')}</TabsTrigger>
                        <TabsTrigger value="ai">{t('profile.tabs.ai')}</TabsTrigger>
                    </TabsList>

                    <TabsContent value="profile" className="grid items-start gap-6 lg:grid-cols-3">
                        <div className="min-w-0 space-y-6 lg:col-span-2">
                            <Card>
                                <CardHeader>
                                    <CardTitle>{t('profile.detailsTitle')}</CardTitle>
                                </CardHeader>
                                <CardContent className="space-y-5">
                                    <div className="flex flex-wrap items-center gap-4 border-b border-[var(--border-subtle)] pb-5">
                                        <Avatar className="h-16 w-16">
                                            {profile.avatar_url && (
                                                <AvatarImage src={profile.avatar_url} alt={profile.name} />
                                            )}
                                            <AvatarFallback className="text-lg">
                                                {getInitials(profile.name)}
                                            </AvatarFallback>
                                        </Avatar>
                                        <div className="min-w-0 flex-1 space-y-1">
                                            <p className="truncate font-semibold">{profile.name}</p>
                                            <Badge variant={profile.email_verified_at ? 'success' : 'warning'}>
                                                {profile.email_verified_at
                                                    ? t('common.verified')
                                                    : t('common.unverified')}
                                            </Badge>
                                        </div>
                                        <input
                                            ref={avatarInput}
                                            type="file"
                                            accept="image/*"
                                            className="hidden"
                                            aria-label={t('profile.uploadAvatar')}
                                            onChange={(e) => {
                                                uploadAvatar(e.target.files?.[0]);
                                                e.target.value = '';
                                            }}
                                        />
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            disabled={avatarForm.processing}
                                            onClick={() => avatarInput.current?.click()}
                                        >
                                            <Upload className="h-3.5 w-3.5" />
                                            <span>{t('profile.uploadAvatar')}</span>
                                        </Button>
                                        {avatarForm.errors.avatar && (
                                            <p className="w-full text-xs text-[var(--danger-fg)]">
                                                {avatarForm.errors.avatar}
                                            </p>
                                        )}
                                    </div>
                                    <form onSubmit={submitProfile} className="space-y-4">
                                        <div className="grid gap-4 sm:grid-cols-2">
                                            <div className="space-y-1.5">
                                                <Label htmlFor="prof-name">{t('auth.fullNameLabel')}</Label>
                                                <Input
                                                    id="prof-name"
                                                    value={profileForm.data.name}
                                                    onChange={(e) => profileForm.setData('name', e.target.value)}
                                                    required
                                                />
                                                {profileForm.errors.name && (
                                                    <p className="text-xs text-[var(--danger-fg)]">
                                                        {profileForm.errors.name}
                                                    </p>
                                                )}
                                            </div>
                                            <div className="space-y-1.5">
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
                                            <div className="space-y-1.5">
                                                <Label htmlFor="prof-job">{t('profile.jobTitleLabel')}</Label>
                                                <Input
                                                    id="prof-job"
                                                    value={profileForm.data.job_title}
                                                    onChange={(e) => profileForm.setData('job_title', e.target.value)}
                                                />
                                            </div>
                                            <div className="space-y-1.5">
                                                <Label htmlFor="prof-dept">{t('profile.departmentLabel')}</Label>
                                                <Input
                                                    id="prof-dept"
                                                    value={profileForm.data.department}
                                                    onChange={(e) => profileForm.setData('department', e.target.value)}
                                                />
                                            </div>
                                            <div className="space-y-1.5">
                                                <Label>{t('profile.timezoneLabel')}</Label>
                                                <Combobox
                                                    options={timezoneOptions}
                                                    value={profileForm.data.timezone}
                                                    onValueChange={(next) => profileForm.setData('timezone', next)}
                                                    aria-label={`${t('profile.timezoneLabel')}: ${profileForm.data.timezone}`}
                                                />
                                                {profileForm.errors.timezone && (
                                                    <p className="text-xs text-[var(--danger-fg)]">
                                                        {profileForm.errors.timezone}
                                                    </p>
                                                )}
                                            </div>
                                        </div>
                                        <Button type="submit" size="sm" disabled={profileForm.processing}>
                                            {profileForm.processing ? t('common.saving') : t('common.save')}
                                        </Button>
                                    </form>
                                </CardContent>
                            </Card>

                            <Card>
                                <CardHeader>
                                    <CardTitle className="flex items-center gap-2">
                                        <Clock className="h-4 w-4 text-[var(--accent-fg)]" />
                                        <span>{t('availability.title')}</span>
                                    </CardTitle>
                                    <CardDescription>{t('availability.description')}</CardDescription>
                                </CardHeader>
                                <CardContent>
                                    <form onSubmit={submitAvailability} className="space-y-4">
                                        <label className="flex items-center justify-between gap-3 text-sm cursor-pointer">
                                            <span>{t('availability.workCanWaitLabel')}</span>
                                            <Switch
                                                checked={availabilityForm.data.work_can_wait_enabled}
                                                onCheckedChange={(checked) =>
                                                    availabilityForm.setData('work_can_wait_enabled', checked)
                                                }
                                                data-testid="work-can-wait-switch"
                                            />
                                        </label>
                                        {availabilityForm.data.work_can_wait_enabled && (
                                            <div className="grid gap-3 sm:grid-cols-2">
                                                <div className="space-y-1.5">
                                                    <Label htmlFor="work-start-hour">
                                                        {t('availability.workStartHour')}
                                                    </Label>
                                                    <Input
                                                        id="work-start-hour"
                                                        type="number"
                                                        min={0}
                                                        max={23}
                                                        value={availabilityForm.data.start_hour}
                                                        onChange={(e) =>
                                                            availabilityForm.setData('start_hour', e.target.value)
                                                        }
                                                    />
                                                </div>
                                                <div className="space-y-1.5">
                                                    <Label htmlFor="work-end-hour">
                                                        {t('availability.workEndHour')}
                                                    </Label>
                                                    <Input
                                                        id="work-end-hour"
                                                        type="number"
                                                        min={0}
                                                        max={23}
                                                        value={availabilityForm.data.end_hour}
                                                        onChange={(e) =>
                                                            availabilityForm.setData('end_hour', e.target.value)
                                                        }
                                                    />
                                                </div>
                                            </div>
                                        )}
                                        <div className="grid gap-3 sm:grid-cols-2">
                                            <div className="space-y-1.5">
                                                <Label htmlFor="ooo-until">{t('availability.oooUntil')}</Label>
                                                <Input
                                                    id="ooo-until"
                                                    type="datetime-local"
                                                    value={availabilityForm.data.ooo_until}
                                                    onChange={(e) =>
                                                        availabilityForm.setData('ooo_until', e.target.value)
                                                    }
                                                />
                                            </div>
                                            <div className="space-y-1.5">
                                                <Label htmlFor="ooo-msg">{t('availability.oooMessage')}</Label>
                                                <Input
                                                    id="ooo-msg"
                                                    value={availabilityForm.data.ooo_message}
                                                    onChange={(e) =>
                                                        availabilityForm.setData('ooo_message', e.target.value)
                                                    }
                                                    placeholder={t('availability.oooPlaceholder')}
                                                />
                                            </div>
                                        </div>
                                        <Button type="submit" size="sm" disabled={availabilityForm.processing}>
                                            {availabilityForm.processing ? t('common.saving') : t('common.save')}
                                        </Button>
                                    </form>
                                </CardContent>
                            </Card>
                        </div>

                        <Card>
                            <CardHeader>
                                <CardTitle>{t('profile.preferencesTitle')}</CardTitle>
                            </CardHeader>
                            <CardContent className="grid gap-4 sm:grid-cols-2 lg:grid-cols-1">
                                <div className="space-y-1.5">
                                    <Label htmlFor="prof-locale">{t('locale.label')}</Label>
                                    <Select
                                        value={locale}
                                        onValueChange={(next: Locale) => {
                                            router.patch('/profile/locale', { locale: next }, { preserveScroll: true });
                                        }}
                                    >
                                        <SelectTrigger id="prof-locale">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="en">{t('locale.en')}</SelectItem>
                                            <SelectItem value="vi">{t('locale.vi')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1.5">
                                    <Label htmlFor="prof-theme">{t('theme.label')}</Label>
                                    <Select value={theme} onValueChange={(next: ThemeMode) => setTheme(next)}>
                                        <SelectTrigger id="prof-theme">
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
                    </TabsContent>

                    <TabsContent value="security" className="space-y-6">
                        <div className="grid items-start gap-6 lg:grid-cols-2">
                            <div className="min-w-0 space-y-6">
                                <Card>
                                    <CardHeader>
                                        <CardTitle className="flex items-center gap-2">
                                            <ShieldCheck className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{t('profile.passwordTitle')}</span>
                                        </CardTitle>
                                    </CardHeader>
                                    <CardContent>
                                        <form onSubmit={submitPassword} className="space-y-4">
                                            {profile.has_password && (
                                                <div className="space-y-1.5">
                                                    <Label htmlFor="cur-pw">{t('profile.currentPasswordLabel')}</Label>
                                                    <Input
                                                        id="cur-pw"
                                                        type="password"
                                                        value={passwordForm.data.current_password}
                                                        onChange={(e) =>
                                                            passwordForm.setData('current_password', e.target.value)
                                                        }
                                                    />
                                                    {passwordForm.errors.current_password && (
                                                        <p className="text-xs text-[var(--danger-fg)]">
                                                            {passwordForm.errors.current_password}
                                                        </p>
                                                    )}
                                                </div>
                                            )}
                                            <div className="grid gap-3 sm:grid-cols-2">
                                                <div className="space-y-1.5">
                                                    <Label htmlFor="new-pw">{t('profile.newPasswordLabel')}</Label>
                                                    <Input
                                                        id="new-pw"
                                                        type="password"
                                                        value={passwordForm.data.password}
                                                        onChange={(e) =>
                                                            passwordForm.setData('password', e.target.value)
                                                        }
                                                        required
                                                    />
                                                    {passwordForm.errors.password && (
                                                        <p className="text-xs text-[var(--danger-fg)]">
                                                            {passwordForm.errors.password}
                                                        </p>
                                                    )}
                                                </div>
                                                <div className="space-y-1.5">
                                                    <Label htmlFor="conf-pw">{t('auth.confirmPasswordLabel')}</Label>
                                                    <Input
                                                        id="conf-pw"
                                                        type="password"
                                                        value={passwordForm.data.password_confirmation}
                                                        onChange={(e) =>
                                                            passwordForm.setData(
                                                                'password_confirmation',
                                                                e.target.value,
                                                            )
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

                                <TwoFactorSettings twoFactor={twoFactor} hasPassword={profile.has_password} />
                            </div>

                            <Card data-testid="connected-social-accounts-card">
                                <CardHeader>
                                    <CardTitle className="flex items-center gap-2">
                                        <Link2 className="h-4 w-4 text-[var(--accent-fg)]" />
                                        <span>{t('profile.connectedAccountsTitle')}</span>
                                    </CardTitle>
                                    <CardDescription>{t('profile.connectedAccountsSubtitle')}</CardDescription>
                                </CardHeader>
                                <CardContent className="space-y-3">
                                    {(['google', 'microsoft', 'github'] as SocialProviderName[]).map((provider) => {
                                        const account = connectedSocialAccounts.find((a) => a.provider === provider);
                                        const providerEnabled =
                                            oauthProviders.providers?.[provider]?.enabled ?? oauthProviders[provider];
                                        const label =
                                            provider === 'google'
                                                ? 'Google'
                                                : provider === 'microsoft'
                                                  ? 'Microsoft'
                                                  : 'GitHub';

                                        if (!account && !providerEnabled) {
                                            return null;
                                        }

                                        return (
                                            <div
                                                key={provider}
                                                className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5"
                                                data-testid={`connected-social-row-${provider}`}
                                            >
                                                <div className="flex min-w-0 items-center gap-3">
                                                    <SocialProviderIcon provider={provider} className="h-5 w-5" />
                                                    <div className="min-w-0">
                                                        <div className="flex flex-wrap items-center gap-1.5">
                                                            <span className="text-sm font-medium">{label}</span>
                                                            {account && (
                                                                <Badge variant="success" className="text-[10px]">
                                                                    {t('profile.connectedBadge')}
                                                                </Badge>
                                                            )}
                                                            {account?.account_type === 'organization' && (
                                                                <Badge variant="outline" className="text-[10px]">
                                                                    {t('auth.accountTypeOrganization')}
                                                                </Badge>
                                                            )}
                                                            {account?.account_type === 'personal' &&
                                                                provider === 'microsoft' && (
                                                                    <Badge variant="outline" className="text-[10px]">
                                                                        {t('auth.accountTypePersonal')}
                                                                    </Badge>
                                                                )}
                                                        </div>
                                                        <p className="truncate text-xs text-[var(--text-muted)]">
                                                            {account
                                                                ? account.email ||
                                                                  account.nickname ||
                                                                  t('profile.connectedBadge')
                                                                : t('profile.notConnected')}
                                                        </p>
                                                    </div>
                                                </div>

                                                {account ? (
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        disabled={!canDisconnectSocial}
                                                        title={
                                                            !canDisconnectSocial
                                                                ? t('profile.cannotDisconnectLastMethod')
                                                                : undefined
                                                        }
                                                        onClick={() =>
                                                            router.delete(`/profile/social/${provider}`, {
                                                                preserveScroll: true,
                                                            })
                                                        }
                                                        data-testid={`disconnect-social-${provider}`}
                                                    >
                                                        <Unlink className="h-3.5 w-3.5" />
                                                        <span>{t('profile.disconnectAccount')}</span>
                                                    </Button>
                                                ) : (
                                                    <Button asChild size="sm" variant="outline">
                                                        <a
                                                            href={`/profile/social/${provider}/connect`}
                                                            data-testid={`connect-social-${provider}`}
                                                        >
                                                            <Link2 className="h-3.5 w-3.5" />
                                                            <span>{t('profile.connectAccount')}</span>
                                                        </a>
                                                    </Button>
                                                )}
                                            </div>
                                        );
                                    })}
                                    {!canDisconnectSocial && (
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('profile.cannotDisconnectLastMethod')}
                                        </p>
                                    )}
                                </CardContent>
                            </Card>
                        </div>

                        <SessionManager sessions={sessions} hasPassword={profile.has_password} />
                    </TabsContent>

                    <TabsContent value="ai" className="space-y-6">
                        <ConnectAiAssistant url={mcpUrl} token={newApiToken} tools={assistantTools} />

                        <Card data-testid="api-tokens-card">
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
                                        <CopyableText text={newApiToken} label={t('profile.apiTokensTitle')} />
                                    </div>
                                )}

                                <form
                                    onSubmit={submitToken}
                                    className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5"
                                >
                                    <div className="grid gap-2.5 sm:grid-cols-3">
                                        <div className="space-y-1.5 sm:col-span-2">
                                            <Label htmlFor="token-name" className="text-xs">
                                                {t('common.name')}
                                            </Label>
                                            <Input
                                                id="token-name"
                                                value={tokenForm.data.name}
                                                onChange={(e) => tokenForm.setData('name', e.target.value)}
                                                placeholder={t('profile.tokenNamePlaceholder')}
                                                required
                                            />
                                        </div>
                                        <div className="space-y-1.5">
                                            <Label htmlFor="token-expires" className="text-xs">
                                                {t('profile.tokenExpiresLabel')}
                                            </Label>
                                            <Select
                                                value={tokenForm.data.expires_in_days}
                                                onValueChange={(next) => tokenForm.setData('expires_in_days', next)}
                                            >
                                                <SelectTrigger id="token-expires">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {TOKEN_LIFETIME_DAYS.map((days) => (
                                                        <SelectItem key={days} value={days}>
                                                            {t('profile.tokenExpiresDays', { days })}
                                                        </SelectItem>
                                                    ))}
                                                    <SelectItem value={NO_EXPIRY}>
                                                        {t('profile.tokenExpiresNever')}
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    </div>

                                    {availableProjects.length > 0 && (
                                        <div className="space-y-2">
                                            <Label className="text-xs">{t('profile.tokenProjectScopeLabel')}</Label>
                                            <Select
                                                value={projectScopeMode}
                                                onValueChange={(next: 'all' | 'specific') => {
                                                    setProjectScopeMode(next);
                                                    if (next === 'all') {
                                                        tokenForm.setData('project_ids', []);
                                                    }
                                                }}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="all">{t('profile.tokenAllProjects')}</SelectItem>
                                                    <SelectItem value="specific">
                                                        {t('profile.tokenSpecificProjects')}
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>

                                            {projectScopeMode === 'specific' && (
                                                <div className="grid max-h-32 grid-cols-1 gap-1.5 overflow-y-auto rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-2 sm:grid-cols-2">
                                                    {availableProjects.map((project) => (
                                                        <label
                                                            key={project.id}
                                                            className="flex cursor-pointer items-center gap-2 text-xs"
                                                        >
                                                            <Checkbox
                                                                checked={tokenForm.data.project_ids.includes(
                                                                    project.id,
                                                                )}
                                                                onCheckedChange={() => toggleTokenProject(project.id)}
                                                            />
                                                            <span className="font-mono font-semibold text-[var(--accent-fg)]">
                                                                {project.key}
                                                            </span>
                                                            <span className="truncate text-[var(--text-secondary)]">
                                                                {project.name}
                                                            </span>
                                                        </label>
                                                    ))}
                                                </div>
                                            )}
                                            {tokenForm.errors.project_ids && (
                                                <p className="text-xs text-[var(--danger-fg)]">
                                                    {tokenForm.errors.project_ids}
                                                </p>
                                            )}
                                        </div>
                                    )}

                                    {availableTokenScopes.length > 0 && (
                                        <div className="space-y-1.5">
                                            <Label className="text-xs">{t('profile.tokenScopesLabel')}</Label>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('profile.tokenScopesHint')}
                                            </p>
                                            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4">
                                                {availableTokenScopes.map((scope) => (
                                                    <label
                                                        key={scope}
                                                        className="flex cursor-pointer items-center gap-1.5 text-[11px]"
                                                    >
                                                        <Checkbox
                                                            checked={tokenForm.data.scopes.includes(scope)}
                                                            onCheckedChange={() => toggleTokenScope(scope)}
                                                        />
                                                        <span className="font-mono">{scope}</span>
                                                    </label>
                                                ))}
                                            </div>
                                            {tokenForm.errors.scopes && (
                                                <p className="text-xs text-[var(--danger-fg)]">
                                                    {tokenForm.errors.scopes}
                                                </p>
                                            )}
                                        </div>
                                    )}

                                    <Button type="submit" size="sm" disabled={tokenForm.processing}>
                                        {t('profile.createToken')}
                                    </Button>
                                </form>

                                <div className="divide-y divide-[var(--border-subtle)]">
                                    {apiTokens.map((tok) => {
                                        const scopedIds = tok.project_ids ?? [];
                                        const lockLabel = t(
                                            tok.disabled_at ? 'profile.unlockToken' : 'profile.lockToken',
                                        );
                                        return (
                                            <div
                                                key={tok.id}
                                                className="flex items-start justify-between gap-2 py-2.5 text-xs"
                                            >
                                                <div
                                                    className={cn('min-w-0 space-y-1', tok.disabled_at && 'opacity-60')}
                                                >
                                                    <div className="flex flex-wrap items-center gap-1.5">
                                                        <p className="font-semibold">{tok.name}</p>
                                                        {tok.disabled_at && (
                                                            <Badge variant="warning" className="text-[10px]">
                                                                {t('profile.tokenLocked')}
                                                            </Badge>
                                                        )}
                                                        {scopedIds.length > 0 ? (
                                                            <Badge variant="outline" className="gap-1 text-[10px]">
                                                                <FolderLock className="h-3 w-3" />
                                                                <span>
                                                                    {scopedIds
                                                                        .map(
                                                                            (id) => projectMap.get(id)?.key ?? `#${id}`,
                                                                        )
                                                                        .join(', ')}
                                                                </span>
                                                            </Badge>
                                                        ) : (
                                                            <Badge variant="outline" className="text-[10px]">
                                                                {t('profile.tokenAllProjects')}
                                                            </Badge>
                                                        )}
                                                    </div>
                                                    <p className="font-mono text-[var(--text-muted)]">
                                                        {tok.token_prefix}•••••••• ·{' '}
                                                        {tok.last_used_at
                                                            ? `${t('profile.lastUsed')}: ${tok.last_used_at.slice(0, 10)}`
                                                            : t('profile.neverUsed')}
                                                    </p>
                                                    {tok.scopes.length > 0 && (
                                                        <div className="flex flex-wrap gap-1 pt-0.5">
                                                            {tok.scopes.map((scope) => (
                                                                <Badge
                                                                    key={scope}
                                                                    variant="outline"
                                                                    className="font-mono text-[10px]"
                                                                >
                                                                    {scope}
                                                                </Badge>
                                                            ))}
                                                        </div>
                                                    )}
                                                </div>
                                                <div className="flex shrink-0 items-center">
                                                    {mcpUrl !== null && (
                                                        <AssistantKeyTools token={tok} tools={assistantTools} />
                                                    )}
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        aria-label={`${lockLabel}: ${tok.name}`}
                                                        title={lockLabel}
                                                        onClick={() => toggleTokenLock(tok)}
                                                    >
                                                        {tok.disabled_at ? (
                                                            <LockOpen className="h-4 w-4" />
                                                        ) : (
                                                            <Lock className="h-4 w-4" />
                                                        )}
                                                    </Button>
                                                    <AlertDialog>
                                                        <AlertDialogTrigger asChild>
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                aria-label={`${t('common.delete')}: ${tok.name}`}
                                                            >
                                                                <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
                                                            </Button>
                                                        </AlertDialogTrigger>
                                                        <AlertDialogContent>
                                                            <AlertDialogHeader>
                                                                <AlertDialogTitle>
                                                                    {t('profile.deleteTokenTitle', { name: tok.name })}
                                                                </AlertDialogTitle>
                                                                <AlertDialogDescription>
                                                                    {t('profile.deleteTokenDescription')}
                                                                </AlertDialogDescription>
                                                            </AlertDialogHeader>
                                                            <AlertDialogFooter>
                                                                <AlertDialogCancel>
                                                                    {t('common.cancel')}
                                                                </AlertDialogCancel>
                                                                <AlertDialogAction
                                                                    variant="destructive"
                                                                    onClick={() =>
                                                                        router.delete(`/profile/api-tokens/${tok.id}`, {
                                                                            preserveScroll: true,
                                                                        })
                                                                    }
                                                                >
                                                                    {t('common.delete')}
                                                                </AlertDialogAction>
                                                            </AlertDialogFooter>
                                                        </AlertDialogContent>
                                                    </AlertDialog>
                                                </div>
                                            </div>
                                        );
                                    })}
                                </div>
                            </CardContent>
                        </Card>

                        {agentRuntime && (
                            <AgentRuntimePreference
                                key={String(agentRuntime.enabled)}
                                setting={agentRuntime}
                                scope="user"
                                endpoint="/profile/agent-runtime"
                            />
                        )}
                    </TabsContent>
                </Tabs>
            </div>
        </AppShell>
    );
}
