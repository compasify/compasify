import { Head, Link, usePage } from '@inertiajs/react';
import { ArrowRight, ArrowUpRight, BookOpen } from 'lucide-react';
import allInOneImage from '../../../images/home/all-in-one.svg';
import allInOneViImage from '../../../images/home/all-in-one.vi.svg';
import approvalImage from '../../../images/home/art-approval.webp';
import { HomeHero } from '@/components/home/HomeHero';
import { HomeStory } from '@/components/home/HomeStory';
import { HomeTools } from '@/components/home/HomeTools';
import { CompasifyLogo } from '@/components/icons/JiraIcons';
import { LocaleToggle } from '@/components/shell/LocaleToggle';
import { SystemAnnouncementBanner } from '@/components/shell/SystemAnnouncementBanner';
import { ThemeToggle } from '@/components/shell/ThemeToggle';
import { Button } from '@/components/ui/button';
import { useTheme } from '@/hooks/useTheme';
import { guideLink } from '@/lib/guides';
import { useTranslation } from '@/i18n';
import { resolveSupportHref } from '@/lib/branding';
import type { SharedPageProps } from '@/types/auth';

const REPLACED_TOOLS = ['Jira', 'Confluence', 'Notion', 'Canva', 'Figma', 'Slack', 'Word', 'Excel', 'PowerPoint'];

export default function HomeIndex() {
    useTheme();
    const { t, locale } = useTranslation();
    const { props } = usePage<SharedPageProps>();

    const appName = props.appName || 'Compasify';
    const isAuthenticated = Boolean(props.auth?.user);
    const guideProps = (slug = '') => guideLink(props.guidesUrl, locale, slug);

    const agentPoints = [
        { title: t('home.agents.toolsTitle'), text: t('home.agents.toolsText') },
        { title: t('home.agents.accessTitle'), text: t('home.agents.accessText') },
        { title: t('home.agents.choiceTitle'), text: t('home.agents.choiceText') },
    ];

    const ownership = [
        {
            title: t('home.deployment.codeTitle'),
            text: t('home.deployment.codeText'),
            link: t('home.deployment.codeLink'),
            linkProps: {
                href: 'https://github.com/compasify/compasify',
                target: '_blank',
                rel: 'noopener noreferrer',
            },
        },
        {
            title: t('home.deployment.dataTitle'),
            text: t('home.deployment.dataText'),
            link: t('home.deployment.dataLink'),
            linkProps: guideProps('administration/self-hosted-deployment/'),
        },
        {
            title: t('home.deployment.accessTitle'),
            text: t('home.deployment.accessText'),
            link: t('home.deployment.accessLink'),
            linkProps: guideProps('administration/identity-ldap-and-sso/'),
        },
    ];

    const primaryAction = (
        <Button
            asChild
            size="lg"
            className="h-12 bg-white px-6 text-base font-semibold text-[var(--brand-600)] hover:bg-white/90 focus-visible:ring-white focus-visible:ring-offset-[var(--brand-500)]"
        >
            <Link href={isAuthenticated ? '/your-work' : '/register'}>
                {t(isAuthenticated ? 'home.nav.openWorkspace' : 'home.nav.getStarted')}
                <ArrowRight aria-hidden="true" className="size-4" />
            </Link>
        </Button>
    );

    return (
        <div className="min-h-screen flex flex-col bg-[var(--bg-canvas)] text-[var(--text-primary)]">
            <Head title={t('home.pageTitle')} />
            <SystemAnnouncementBanner />

            {/* Sticky Public Header */}
            <header className="sticky top-0 z-40 border-b border-[var(--border-default)] bg-[var(--bg-elevated)]/90 backdrop-blur-md">
                <div className="mx-auto flex h-16 max-w-7xl items-center justify-between gap-4 px-4 sm:px-6 lg:px-8">
                    <div className="flex items-center gap-8">
                        <Link
                            href="/"
                            className="flex items-center gap-2 rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:ring-offset-2"
                        >
                            <CompasifyLogo size="md" appName={appName} className="sm:hidden" />
                            <CompasifyLogo size="md" showWordmark appName={appName} className="hidden sm:inline-flex" />
                        </Link>
                        <nav
                            aria-label={t('home.nav.label')}
                            className="hidden items-center gap-6 text-sm font-medium text-[var(--text-secondary)] md:flex"
                        >
                            <a href="#story" className="transition-colors hover:text-[var(--text-primary)]">
                                {t('home.nav.story')}
                            </a>
                            <a href="#tools" className="transition-colors hover:text-[var(--text-primary)]">
                                {t('home.nav.tools')}
                            </a>
                            <a href="#deployment" className="transition-colors hover:text-[var(--text-primary)]">
                                {t('home.nav.deployment')}
                            </a>
                            <a
                                {...guideProps()}
                                data-testid="home-nav-guides"
                                className="inline-flex items-center gap-1.5 transition-colors hover:text-[var(--accent-fg)]"
                            >
                                <BookOpen className="size-4" />
                                <span>{t('home.nav.guides')}</span>
                            </a>
                        </nav>
                    </div>

                    <div className="flex items-center gap-2">
                        <div className="flex items-center gap-0.5">
                            <LocaleToggle />
                            <ThemeToggle />
                        </div>
                        {isAuthenticated ? (
                            <Button asChild size="sm" data-testid="home-open-workspace">
                                <Link href="/your-work">
                                    <span>{t('home.nav.openWorkspace')}</span>
                                    <ArrowRight className="ml-1.5 size-4" />
                                </Link>
                            </Button>
                        ) : (
                            <div className="flex items-center gap-2">
                                <Button asChild variant="ghost" size="sm" data-testid="home-login-link">
                                    <Link href="/login">{t('home.nav.login')}</Link>
                                </Button>
                                <Button asChild size="sm" data-testid="home-register-link">
                                    <Link href="/register">{t('home.nav.getStarted')}</Link>
                                </Button>
                            </div>
                        )}
                    </div>
                </div>
            </header>

            <main className="flex-1">
                <HomeHero
                    appName={appName}
                    actions={
                        <>
                            {primaryAction}
                            <Button
                                asChild
                                size="lg"
                                variant="ghost"
                                className="h-12 border border-white/60 px-6 text-base font-semibold text-white hover:bg-white/15 hover:text-white focus-visible:ring-white focus-visible:ring-offset-[var(--brand-500)]"
                            >
                                <a {...guideProps()} data-testid="home-hero-guides">
                                    {t('home.hero.guides')}
                                </a>
                            </Button>
                        </>
                    }
                />

                <section className="mx-auto max-w-7xl px-4 pt-20 sm:px-6 sm:pt-28 lg:px-8">
                    <h2 className="max-w-4xl text-balance text-4xl font-bold leading-[1.14] tracking-[-0.03em] sm:text-6xl sm:leading-[1.14]">
                        {t('home.together.title')}
                    </h2>
                    <p className="mt-5 max-w-2xl text-pretty text-lg leading-relaxed text-[var(--text-secondary)]">
                        {t('home.together.subtitle')}
                    </p>
                    <img
                        src={locale === 'vi' ? allInOneViImage : allInOneImage}
                        alt={t('home.together.imageAlt')}
                        width={1280}
                        height={610}
                        loading="lazy"
                        className="mt-12 hidden h-auto w-full md:block"
                    />
                    {/* The picture's labels are too small to read on a phone. */}
                    <ul className="mt-8 flex flex-wrap gap-2 md:hidden">
                        {REPLACED_TOOLS.map((name) => (
                            <li
                                key={name}
                                className="rounded-lg bg-[var(--accent-subtle)] px-3.5 py-2 text-base font-semibold"
                            >
                                {name}
                            </li>
                        ))}
                    </ul>
                </section>

                <HomeStory appName={appName} />
                <HomeTools appName={appName} guideProps={guideProps} />

                <section id="agents" className="scroll-mt-16 bg-[var(--home-night)] text-white">
                    <div className="mx-auto max-w-7xl px-4 py-20 sm:px-6 sm:py-28 lg:px-8">
                        <div className="grid items-center gap-12 lg:grid-cols-12">
                            <div className="lg:col-span-5">
                                <h2 className="text-balance text-4xl font-bold leading-[1.14] tracking-[-0.03em] sm:text-5xl sm:leading-[1.14]">
                                    {t('home.agents.title')}
                                </h2>
                                <p className="mt-5 text-pretty text-lg leading-relaxed text-white/85">
                                    {t('home.agents.subtitle')}
                                </p>
                                <a
                                    {...guideProps('automation-and-ai/ai-agents-platform/')}
                                    className="mt-6 inline-flex min-h-11 items-center gap-1 font-semibold text-[var(--home-sun)] underline-offset-4 hover:underline"
                                >
                                    {t('home.agents.guide')}
                                    <ArrowUpRight aria-hidden="true" className="size-4" />
                                </a>
                            </div>
                            <img
                                src={approvalImage}
                                alt={t('home.agents.imageAlt')}
                                width={1500}
                                height={765}
                                loading="lazy"
                                className="h-auto w-full rounded-xl shadow-[var(--home-shadow)] lg:col-span-7"
                            />
                        </div>
                        <dl className="mt-16 grid gap-8 border-t border-white/20 pt-10 md:grid-cols-3 md:gap-10">
                            {agentPoints.map((point) => (
                                <div key={point.title}>
                                    <dt className="text-xl font-semibold tracking-[-0.01em]">{point.title}</dt>
                                    <dd className="mt-2 text-pretty text-base leading-relaxed text-white/85">
                                        {point.text}
                                    </dd>
                                </div>
                            ))}
                        </dl>
                    </div>
                </section>

                <section id="deployment" className="mx-auto max-w-7xl scroll-mt-16 px-4 py-20 sm:px-6 sm:py-28 lg:px-8">
                    <h2 className="max-w-5xl text-balance text-4xl font-bold leading-[1.14] tracking-[-0.03em] sm:text-6xl sm:leading-[1.14]">
                        {t('home.deployment.title')}
                    </h2>
                    <div className="mt-14 grid gap-10 md:grid-cols-3">
                        {ownership.map((item) => (
                            <div key={item.title} className="flex flex-col items-start">
                                <h3 className="text-2xl font-semibold tracking-[-0.02em]">{item.title}</h3>
                                <p className="mt-3 text-pretty text-base leading-relaxed text-[var(--text-secondary)]">
                                    {item.text}
                                </p>
                                <a
                                    {...item.linkProps}
                                    className="mt-3 inline-flex min-h-11 items-center gap-1 font-semibold text-[var(--accent-fg)] underline-offset-4 hover:underline"
                                >
                                    {item.link}
                                    <ArrowUpRight aria-hidden="true" className="size-4" />
                                </a>
                            </div>
                        ))}
                    </div>
                </section>

                <section className="bg-[var(--brand-500)] text-white">
                    <div className="mx-auto flex max-w-7xl flex-col items-start gap-8 px-4 py-20 sm:px-6 sm:py-24 lg:flex-row lg:items-end lg:justify-between lg:px-8">
                        <div>
                            <h2 className="max-w-3xl text-balance text-4xl font-bold leading-[1.12] tracking-[-0.035em] sm:text-7xl sm:leading-[1.12]">
                                {t('home.closing.title')}
                            </h2>
                            <p className="mt-5 text-lg leading-relaxed sm:text-xl">{t('home.closing.subtitle')}</p>
                        </div>
                        {primaryAction}
                    </div>
                </section>
            </main>

            {/* Footer */}
            <footer className="border-t border-[var(--border-default)] bg-[var(--bg-surface)]">
                <div className="mx-auto flex max-w-7xl flex-col items-start justify-between gap-6 px-4 py-8 sm:flex-row sm:items-center sm:px-6 lg:px-8">
                    <div className="space-y-2">
                        <CompasifyLogo size="sm" showWordmark appName={appName} />
                        <p className="max-w-md text-xs text-[var(--text-muted)]">
                            {props.systemBranding?.tagline || t('home.footer.tagline')}
                        </p>
                    </div>
                    <div className="flex flex-wrap items-center gap-5 text-xs font-medium text-[var(--text-secondary)]">
                        <a {...guideProps()} className="hover:text-[var(--accent-fg)]">
                            {t('home.footer.guides')}
                        </a>
                        <a href="/api/v1/docs" className="hover:text-[var(--accent-fg)]">
                            {t('home.footer.apiDocs')}
                        </a>
                        {resolveSupportHref(props.systemBranding) && (
                            <a
                                href={resolveSupportHref(props.systemBranding)!}
                                target={
                                    resolveSupportHref(props.systemBranding)!.startsWith('http') ? '_blank' : undefined
                                }
                                rel={
                                    resolveSupportHref(props.systemBranding)!.startsWith('http')
                                        ? 'noopener noreferrer'
                                        : undefined
                                }
                                className="hover:text-[var(--accent-fg)]"
                            >
                                {t('nav.support')}
                            </a>
                        )}
                        {props.systemBranding?.termsUrl && (
                            <a
                                href={props.systemBranding.termsUrl}
                                target={props.systemBranding.termsUrl.startsWith('http') ? '_blank' : undefined}
                                rel={
                                    props.systemBranding.termsUrl.startsWith('http') ? 'noopener noreferrer' : undefined
                                }
                                className="hover:text-[var(--accent-fg)]"
                            >
                                {t('systemBanner.terms')}
                            </a>
                        )}
                        {props.systemBranding?.privacyUrl && (
                            <a
                                href={props.systemBranding.privacyUrl}
                                target={props.systemBranding.privacyUrl.startsWith('http') ? '_blank' : undefined}
                                rel={
                                    props.systemBranding.privacyUrl.startsWith('http')
                                        ? 'noopener noreferrer'
                                        : undefined
                                }
                                className="hover:text-[var(--accent-fg)]"
                            >
                                {t('systemBanner.privacy')}
                            </a>
                        )}
                        {isAuthenticated ? (
                            <Link href="/your-work" className="hover:text-[var(--accent-fg)]">
                                {t('home.footer.workspace')}
                            </Link>
                        ) : (
                            <Link href="/login" className="hover:text-[var(--accent-fg)]">
                                {t('home.footer.signIn')}
                            </Link>
                        )}
                    </div>
                </div>
            </footer>
        </div>
    );
}
