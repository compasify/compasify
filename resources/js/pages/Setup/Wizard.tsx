import { Head, router, useForm, usePage } from '@inertiajs/react';
import {
    Building2,
    Check,
    Copy,
    FolderKanban,
    KeyRound,
    Link2,
    Rocket,
    ShieldCheck,
    Sparkles,
    Upload,
    UserPlus,
    Users,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { ProjectTemplateGallery } from '@/components/projects/ProjectTemplateGallery';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';
import type { Locale, SharedPageProps, ThemeMode } from '@/types/auth';
import type { Organization, ProjectTemplateBlueprintDto } from '@/types/org';

interface SetupState {
    setup_in_progress?: boolean;
    setup_step?: number;
    user_source?: 'local' | 'ldap_oidc_later';
    created_project_id?: number | null;
}

export default function SetupWizard({
    step,
    organization,
    iconUrl,
    blueprints,
    setupState,
}: {
    step: number;
    organization: Organization | null;
    iconUrl: string | null;
    blueprints: ProjectTemplateBlueprintDto[];
    setupState: SetupState;
}) {
    const { t, locale } = useTranslation();
    const { theme, setTheme } = useTheme();
    const page = usePage<SharedPageProps>();
    const errors = page.props.errors ?? {};
    const flashInviteUrl = typeof page.flash?.invite_url === 'string' ? page.flash.invite_url : null;

    // Step 1 form
    const step1Form = useForm<{
        name: string;
        email: string;
        password: string;
        password_confirmation: string;
        locale: Locale;
        theme: ThemeMode;
    }>({
        name: '',
        email: '',
        password: '',
        password_confirmation: '',
        locale,
        theme,
    });

    useEffect(() => {
        step1Form.setData('locale', locale);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [locale]);

    useEffect(() => {
        step1Form.setData('theme', theme);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [theme]);

    const handleLocalePick = (next: Locale) => {
        step1Form.setData('locale', next);
        if (typeof document !== 'undefined') {
            document.cookie = `locale=${encodeURIComponent(next)};path=/;max-age=${60 * 60 * 24 * 365};SameSite=Lax`;
        }
        router.patch('/profile/locale', { locale: next }, { preserveScroll: true, preserveState: true });
    };

    const handleThemePick = (next: ThemeMode) => {
        step1Form.setData('theme', next);
        setTheme(next);
    };

    const submitStep1 = (e: React.FormEvent) => {
        e.preventDefault();
        step1Form.post('/setup/admin');
    };

    // Step 2 state
    const [orgName, setOrgName] = useState(organization?.name ?? '');
    const [orgSlug, setOrgSlug] = useState(organization?.slug ?? '');
    const [slugTouched, setSlugTouched] = useState(false);
    const [logoFile, setLogoFile] = useState<File | null>(null);
    const [logoPreview, setLogoPreview] = useState<string | null>(iconUrl);
    const [step2Submitting, setStep2Submitting] = useState(false);

    useEffect(() => {
        if (organization) {
            setOrgName(organization.name);
            setOrgSlug(organization.slug);
        }
    }, [organization]);

    useEffect(() => {
        if (!logoFile) {
            setLogoPreview(iconUrl);
            return;
        }
        const objectUrl = URL.createObjectURL(logoFile);
        setLogoPreview(objectUrl);
        return () => URL.revokeObjectURL(objectUrl);
    }, [logoFile, iconUrl]);

    const handleOrgNameChange = (val: string) => {
        setOrgName(val);
        if (!slugTouched) {
            const generated = val
                .toLowerCase()
                .replace(/[^a-z0-9]+/g, '-')
                .replace(/^-+|-+$/g, '')
                .slice(0, 48);
            setOrgSlug(generated);
        }
    };

    const submitStep2 = (e: React.FormEvent) => {
        e.preventDefault();
        setStep2Submitting(true);
        const payload: Record<string, unknown> = {
            name: orgName,
            slug: orgSlug,
        };
        if (logoFile) {
            payload.logo = logoFile;
        }
        router.post('/setup/organization', payload as never, {
            forceFormData: true,
            onFinish: () => setStep2Submitting(false),
        });
    };

    // Step 3 state
    const [userSource, setUserSource] = useState<'local' | 'ldap_oidc_later'>(
        setupState?.user_source === 'ldap_oidc_later' ? 'ldap_oidc_later' : 'local',
    );
    const [step3Submitting, setStep3Submitting] = useState(false);

    const submitStep3 = (e: React.FormEvent) => {
        e.preventDefault();
        setStep3Submitting(true);
        router.post('/setup/directory', { user_source: userSource }, { onFinish: () => setStep3Submitting(false) });
    };

    // Step 4 skip handler
    const handleSkipProject = () => {
        router.post('/setup/project', { skip: true });
    };

    // Step 5 state
    const [emailsRaw, setEmailsRaw] = useState('');
    const [inviteUrl, setInviteUrl] = useState<string | null>(flashInviteUrl);
    const [copiedLink, setCopiedLink] = useState(false);
    const [step5Submitting, setStep5Submitting] = useState(false);

    useEffect(() => {
        if (flashInviteUrl) {
            setInviteUrl(flashInviteUrl);
        }
    }, [flashInviteUrl]);

    const parsedEmails = useMemo(
        () =>
            emailsRaw
                .split(/[\s,;]+/)
                .map((s) => s.trim())
                .filter(Boolean),
        [emailsRaw],
    );

    const submitStep5 = (opts: { createInviteLink: boolean; finish: boolean }) => {
        setStep5Submitting(true);
        router.post(
            '/setup/invite',
            {
                emails: parsedEmails,
                create_invite_link: opts.createInviteLink,
                finish: opts.finish,
            },
            {
                preserveScroll: true,
                onFinish: () => setStep5Submitting(false),
            },
        );
    };

    const copyInviteUrl = async () => {
        if (!inviteUrl || typeof navigator === 'undefined' || !navigator.clipboard) return;
        try {
            await navigator.clipboard.writeText(inviteUrl);
            setCopiedLink(true);
            setTimeout(() => setCopiedLink(false), 2000);
        } catch {
            // Clipboard fallback not needed
        }
    };

    const maxUnlockedStep = Math.max(step, setupState?.setup_step ?? step);

    const steps = [
        { num: 1, label: t('setup.steps.admin'), icon: ShieldCheck },
        { num: 2, label: t('setup.steps.organization'), icon: Building2 },
        { num: 3, label: t('setup.steps.directory'), icon: KeyRound },
        { num: 4, label: t('setup.steps.project'), icon: FolderKanban },
        { num: 5, label: t('setup.steps.invite'), icon: Rocket },
    ];

    return (
        <AuthLayout wide>
            <Head title={t('setup.title')} />

            <div className="space-y-6" data-testid="setup-wizard">
                {/* Header + Stepper */}
                <div className="space-y-4 border-b border-[var(--border-subtle)] pb-5">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div>
                            <div className="flex items-center gap-2">
                                <Badge variant="primary" className="gap-1">
                                    <Sparkles className="h-3 w-3" />
                                    <span>{t('setup.brandTagline')}</span>
                                </Badge>
                                <span className="text-xs font-medium text-[var(--text-muted)]">
                                    {t('setup.stepOf', { step, total: 5 })}
                                </span>
                            </div>
                            <h1 className="mt-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                                {t('setup.title')}
                            </h1>
                            <p className="mt-0.5 text-sm text-[var(--text-muted)]">{t('setup.subtitle')}</p>
                        </div>
                    </div>

                    <nav aria-label={t('setup.title')} className="grid grid-cols-2 gap-2 sm:grid-cols-5">
                        {steps.map((s) => {
                            const Icon = s.icon;
                            const isCurrent = s.num === step;
                            const isCompleted = s.num < step;
                            const canJump = step > 1 && s.num >= 2 && s.num <= maxUnlockedStep && s.num !== step;

                            return (
                                <button
                                    key={s.num}
                                    type="button"
                                    disabled={!canJump}
                                    onClick={() => {
                                        if (canJump) {
                                            router.get(`/setup?step=${s.num}`);
                                        }
                                    }}
                                    data-testid={`wizard-step-tab-${s.num}`}
                                    className={`flex items-center gap-2 rounded-lg border px-3 py-2 text-left transition-colors ${
                                        isCurrent
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : isCompleted
                                              ? 'border-[var(--status-done-fg)]/35 bg-[var(--status-done-bg)]/40 text-[var(--status-done-fg)]'
                                              : 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-muted)]'
                                    } ${canJump ? 'cursor-pointer hover:border-[var(--accent-primary)]' : 'cursor-default'}`}
                                >
                                    <span
                                        className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-xs font-bold ${
                                            isCurrent
                                                ? 'bg-[var(--accent-primary)] text-white'
                                                : isCompleted
                                                  ? 'bg-[var(--status-done-fg)] text-white'
                                                  : 'bg-[var(--bg-elevated)] text-[var(--text-muted)] border border-[var(--border-default)]'
                                        }`}
                                    >
                                        {isCompleted ? (
                                            <Check className="h-3.5 w-3.5" />
                                        ) : (
                                            <Icon className="h-3.5 w-3.5" />
                                        )}
                                    </span>
                                    <span className="truncate text-xs font-semibold">{s.label}</span>
                                </button>
                            );
                        })}
                    </nav>
                </div>

                {/* Step 1: Site Admin + Language + Theme */}
                {step === 1 && (
                    <form onSubmit={submitStep1} className="mx-auto max-w-xl space-y-5" data-testid="setup-step-1-form">
                        <div>
                            <h2 className="text-lg font-bold text-[var(--text-primary)]">{t('setup.step1Title')}</h2>
                            <p className="text-sm text-[var(--text-muted)]">{t('setup.step1Desc')}</p>
                        </div>

                        <div className="grid gap-4 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="setup-admin-name">{t('auth.fullNameLabel')}</Label>
                                <Input
                                    id="setup-admin-name"
                                    data-testid="setup-admin-name"
                                    value={step1Form.data.name}
                                    onChange={(e) => step1Form.setData('name', e.target.value)}
                                    placeholder="Alex Rivera"
                                    required
                                />
                                {step1Form.errors.name && (
                                    <p className="text-xs text-[var(--danger-fg)]">{step1Form.errors.name}</p>
                                )}
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="setup-admin-email">{t('auth.emailLabel')}</Label>
                                <Input
                                    id="setup-admin-email"
                                    data-testid="setup-admin-email"
                                    type="email"
                                    autoComplete="username"
                                    value={step1Form.data.email}
                                    onChange={(e) => step1Form.setData('email', e.target.value)}
                                    placeholder="admin@acme.dev"
                                    required
                                />
                                {step1Form.errors.email && (
                                    <p className="text-xs text-[var(--danger-fg)]">{step1Form.errors.email}</p>
                                )}
                            </div>
                        </div>

                        <div className="grid gap-4 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="setup-admin-password">{t('auth.passwordLabel')}</Label>
                                <Input
                                    id="setup-admin-password"
                                    data-testid="setup-admin-password"
                                    type="password"
                                    autoComplete="new-password"
                                    value={step1Form.data.password}
                                    onChange={(e) => step1Form.setData('password', e.target.value)}
                                    required
                                />
                                {step1Form.errors.password && (
                                    <p className="text-xs text-[var(--danger-fg)]">{step1Form.errors.password}</p>
                                )}
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="setup-admin-password-confirm">{t('auth.confirmPasswordLabel')}</Label>
                                <Input
                                    id="setup-admin-password-confirm"
                                    data-testid="setup-admin-password-confirm"
                                    type="password"
                                    autoComplete="new-password"
                                    value={step1Form.data.password_confirmation}
                                    onChange={(e) => step1Form.setData('password_confirmation', e.target.value)}
                                    required
                                />
                            </div>
                        </div>

                        <div className="grid gap-4 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4 sm:grid-cols-2">
                            <div className="space-y-2">
                                <Label>{t('locale.label')}</Label>
                                <div className="grid grid-cols-2 gap-2">
                                    {(['en', 'vi'] as const).map((loc) => (
                                        <button
                                            key={loc}
                                            type="button"
                                            data-testid={`setup-locale-${loc}`}
                                            onClick={() => handleLocalePick(loc)}
                                            className={`rounded-md border px-3 py-2 text-xs font-semibold transition-colors cursor-pointer ${
                                                step1Form.data.locale === loc
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                            }`}
                                        >
                                            {loc === 'en' ? t('locale.en') : t('locale.vi')}
                                        </button>
                                    ))}
                                </div>
                            </div>

                            <div className="space-y-2">
                                <Label>{t('theme.label')}</Label>
                                <div className="grid grid-cols-3 gap-1.5">
                                    {(['light', 'dark', 'system'] as const).map((mode) => (
                                        <button
                                            key={mode}
                                            type="button"
                                            data-testid={`setup-theme-${mode}`}
                                            onClick={() => handleThemePick(mode)}
                                            className={`rounded-md border px-2 py-2 text-xs font-semibold transition-colors cursor-pointer ${
                                                step1Form.data.theme === mode
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                            }`}
                                        >
                                            {t(`theme.${mode}`)}
                                        </button>
                                    ))}
                                </div>
                            </div>
                        </div>

                        <div className="flex justify-end pt-2">
                            <Button type="submit" disabled={step1Form.processing} data-testid="setup-step-1-submit">
                                {step1Form.processing ? t('common.saving') : t('common.next')}
                            </Button>
                        </div>
                    </form>
                )}

                {/* Step 2: Organization & Logo */}
                {step === 2 && (
                    <form onSubmit={submitStep2} className="mx-auto max-w-xl space-y-5" data-testid="setup-step-2-form">
                        <div>
                            <h2 className="text-lg font-bold text-[var(--text-primary)]">{t('setup.step2Title')}</h2>
                            <p className="text-sm text-[var(--text-muted)]">{t('setup.step2Desc')}</p>
                        </div>

                        <div className="grid gap-4 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="setup-org-name">{t('orgs.orgNameLabel')}</Label>
                                <Input
                                    id="setup-org-name"
                                    data-testid="setup-org-name"
                                    value={orgName}
                                    onChange={(e) => handleOrgNameChange(e.target.value)}
                                    placeholder="Acme Engineering"
                                    required
                                />
                                {errors.name && <p className="text-xs text-[var(--danger-fg)]">{errors.name}</p>}
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="setup-org-slug">{t('orgs.orgSlugLabel')}</Label>
                                <Input
                                    id="setup-org-slug"
                                    data-testid="setup-org-slug"
                                    value={orgSlug}
                                    onChange={(e) => {
                                        setSlugTouched(true);
                                        setOrgSlug(e.target.value.toLowerCase());
                                    }}
                                    placeholder="acme-engineering"
                                />
                                {errors.slug && <p className="text-xs text-[var(--danger-fg)]">{errors.slug}</p>}
                            </div>
                        </div>

                        <div className="space-y-2">
                            <Label htmlFor="setup-org-logo">{t('setup.orgLogoLabel')}</Label>
                            <div className="flex items-center gap-4 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] p-4">
                                <div className="flex h-14 w-14 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)]">
                                    {logoPreview ? (
                                        <img
                                            src={logoPreview}
                                            alt={orgName || 'Organization logo'}
                                            className="h-full w-full object-cover"
                                        />
                                    ) : (
                                        <Building2 className="h-6 w-6 text-[var(--text-muted)]" />
                                    )}
                                </div>
                                <div className="min-w-0 flex-1 space-y-1.5">
                                    <div className="flex flex-wrap items-center gap-2">
                                        <label
                                            htmlFor="setup-org-logo"
                                            className="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                                        >
                                            <Upload className="h-3.5 w-3.5" />
                                            <span>{t('common.upload')}</span>
                                        </label>
                                        <input
                                            id="setup-org-logo"
                                            type="file"
                                            accept="image/png,image/jpeg,image/webp,image/svg+xml"
                                            className="sr-only"
                                            data-testid="setup-org-logo-input"
                                            onChange={(e) => setLogoFile(e.target.files?.[0] ?? null)}
                                        />
                                        {logoFile && (
                                            <span className="truncate text-xs text-[var(--text-secondary)]">
                                                {logoFile.name}
                                            </span>
                                        )}
                                    </div>
                                    <p className="text-xs text-[var(--text-muted)]">{t('setup.orgLogoHint')}</p>
                                    {errors.logo && <p className="text-xs text-[var(--danger-fg)]">{errors.logo}</p>}
                                </div>
                            </div>
                        </div>

                        <div className="flex justify-end pt-2">
                            <Button type="submit" disabled={step2Submitting} data-testid="setup-step-2-submit">
                                {step2Submitting ? t('common.saving') : t('common.next')}
                            </Button>
                        </div>
                    </form>
                )}

                {/* Step 3: User Source Choice */}
                {step === 3 && (
                    <form onSubmit={submitStep3} className="mx-auto max-w-xl space-y-5" data-testid="setup-step-3-form">
                        <div>
                            <h2 className="text-lg font-bold text-[var(--text-primary)]">{t('setup.step3Title')}</h2>
                            <p className="text-sm text-[var(--text-muted)]">{t('setup.step3Desc')}</p>
                        </div>

                        <div className="grid gap-3">
                            <button
                                type="button"
                                data-testid="setup-source-local"
                                onClick={() => setUserSource('local')}
                                className={`flex items-start gap-3.5 rounded-xl border p-4 text-left transition-all cursor-pointer ${
                                    userSource === 'local'
                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/40 shadow-[var(--shadow-sm)]'
                                        : 'border-[var(--border-default)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]'
                                }`}
                            >
                                <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                                    <Users className="h-5 w-5" />
                                </span>
                                <div className="flex-1">
                                    <div className="flex items-center justify-between gap-2">
                                        <p className="text-sm font-semibold text-[var(--text-primary)]">
                                            {t('setup.sourceLocalTitle')}
                                        </p>
                                        {userSource === 'local' && (
                                            <span className="flex h-5 w-5 items-center justify-center rounded-full bg-[var(--accent-primary)] text-white">
                                                <Check className="h-3 w-3" />
                                            </span>
                                        )}
                                    </div>
                                    <p className="mt-1 text-xs leading-relaxed text-[var(--text-muted)]">
                                        {t('setup.sourceLocalDesc')}
                                    </p>
                                </div>
                            </button>

                            <button
                                type="button"
                                data-testid="setup-source-ldap_oidc_later"
                                onClick={() => setUserSource('ldap_oidc_later')}
                                className={`flex items-start gap-3.5 rounded-xl border p-4 text-left transition-all cursor-pointer ${
                                    userSource === 'ldap_oidc_later'
                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/40 shadow-[var(--shadow-sm)]'
                                        : 'border-[var(--border-default)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]'
                                }`}
                            >
                                <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-[var(--bg-elevated)] text-[var(--text-secondary)] border border-[var(--border-default)]">
                                    <KeyRound className="h-5 w-5" />
                                </span>
                                <div className="flex-1">
                                    <div className="flex items-center justify-between gap-2">
                                        <p className="text-sm font-semibold text-[var(--text-primary)]">
                                            {t('setup.sourceSsoLaterTitle')}
                                        </p>
                                        {userSource === 'ldap_oidc_later' && (
                                            <span className="flex h-5 w-5 items-center justify-center rounded-full bg-[var(--accent-primary)] text-white">
                                                <Check className="h-3 w-3" />
                                            </span>
                                        )}
                                    </div>
                                    <p className="mt-1 text-xs leading-relaxed text-[var(--text-muted)]">
                                        {t('setup.sourceSsoLaterDesc')}
                                    </p>
                                </div>
                            </button>
                        </div>

                        <div className="flex items-center justify-between pt-2">
                            <Button type="button" variant="ghost" onClick={() => router.get('/setup?step=2')}>
                                {t('common.back')}
                            </Button>
                            <Button type="submit" disabled={step3Submitting} data-testid="setup-step-3-submit">
                                {step3Submitting ? t('common.saving') : t('common.next')}
                            </Button>
                        </div>
                    </form>
                )}

                {/* Step 4: First Project via ProjectTemplateGallery */}
                {step === 4 && (
                    <div className="space-y-4" data-testid="setup-step-4">
                        <div>
                            <h2 className="text-lg font-bold text-[var(--text-primary)]">{t('setup.step4Title')}</h2>
                            <p className="text-sm text-[var(--text-muted)]">{t('setup.step4Desc')}</p>
                        </div>

                        <ProjectTemplateGallery
                            blueprints={blueprints}
                            mode="wizard"
                            submitUrl="/setup/project"
                            onSkip={handleSkipProject}
                            errors={errors}
                        />
                    </div>
                )}

                {/* Step 5: Invite Teammates & Launch */}
                {step === 5 && (
                    <div className="mx-auto max-w-xl space-y-5" data-testid="setup-step-5">
                        <div>
                            <h2 className="text-lg font-bold text-[var(--text-primary)]">{t('setup.step5Title')}</h2>
                            <p className="text-sm text-[var(--text-muted)]">{t('setup.step5Desc')}</p>
                        </div>

                        <div className="space-y-2">
                            <Label htmlFor="setup-invite-emails">{t('setup.inviteEmailsLabel')}</Label>
                            <Textarea
                                id="setup-invite-emails"
                                data-testid="setup-invite-emails"
                                value={emailsRaw}
                                onChange={(e) => setEmailsRaw(e.target.value)}
                                placeholder={t('setup.inviteEmailsPlaceholder')}
                                rows={3}
                            />
                            {errors.emails && <p className="text-xs text-[var(--danger-fg)]">{errors.emails}</p>}
                        </div>

                        <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4 space-y-3">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <span className="flex items-center gap-2 text-xs font-semibold text-[var(--text-primary)]">
                                    <Link2 className="h-4 w-4 text-[var(--accent-fg)]" />
                                    <span>{t('setup.shareableLinkLabel')}</span>
                                </span>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    disabled={step5Submitting}
                                    data-testid="setup-generate-link-btn"
                                    onClick={() => submitStep5({ createInviteLink: true, finish: false })}
                                >
                                    <UserPlus className="h-3.5 w-3.5" />
                                    <span>{t('setup.generateInviteLink')}</span>
                                </Button>
                            </div>

                            {inviteUrl && (
                                <div
                                    data-testid="setup-invite-url-box"
                                    className="flex items-center gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] p-2"
                                >
                                    <Input
                                        readOnly
                                        value={inviteUrl}
                                        className="h-8 font-mono text-xs"
                                        data-testid="setup-invite-url-input"
                                    />
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="secondary"
                                        onClick={copyInviteUrl}
                                        data-testid="setup-copy-invite-url-btn"
                                    >
                                        {copiedLink ? (
                                            <Check className="h-3.5 w-3.5" />
                                        ) : (
                                            <Copy className="h-3.5 w-3.5" />
                                        )}
                                        <span>{copiedLink ? t('common.copied') : t('common.copy')}</span>
                                    </Button>
                                </div>
                            )}
                        </div>

                        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border-subtle)] pt-4">
                            <Button type="button" variant="ghost" onClick={() => router.get('/setup?step=4')}>
                                {t('common.back')}
                            </Button>

                            <div className="flex items-center gap-2">
                                <Button
                                    type="button"
                                    disabled={step5Submitting}
                                    data-testid="setup-launch-btn"
                                    onClick={() => submitStep5({ createInviteLink: false, finish: true })}
                                >
                                    <Rocket className="h-4 w-4" />
                                    <span>
                                        {parsedEmails.length > 0 ? t('setup.launchButton') : t('setup.skipAndLaunch')}
                                    </span>
                                </Button>
                            </div>
                        </div>
                    </div>
                )}
            </div>
        </AuthLayout>
    );
}
