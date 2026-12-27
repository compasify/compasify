import { Head, Link, usePage } from '@inertiajs/react';
import {
    ArrowRight,
    BookOpen,
    Bot,
    CalendarRange,
    CheckCircle2,
    Cloud,
    GanttChart,
    GitBranch,
    KanbanSquare,
    Layers,
    Link2,
    Search,
    Server,
    ShieldCheck,
    Sparkles,
    Terminal,
} from 'lucide-react';
import { useState } from 'react';
import { CompasifyLogo, IssueTypeIcon } from '@/components/icons/JiraIcons';
import { LocaleToggle } from '@/components/shell/LocaleToggle';
import { SystemAnnouncementBanner } from '@/components/shell/SystemAnnouncementBanner';
import { ThemeToggle } from '@/components/shell/ThemeToggle';
import { resolveSupportHref } from '@/lib/branding';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import { shortcutLabel } from '@/lib/utils';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

type ShowcaseTab = 'board' | 'timeline' | 'docs' | 'agents';

export default function HomeIndex() {
    useTheme();
    const { t, locale } = useTranslation();
    const { props } = usePage<SharedPageProps>();
    const [activeTab, setActiveTab] = useState<ShowcaseTab>('board');

    const appName = props.appName || 'Compasify';
    const isAuthenticated = Boolean(props.auth?.user);
    const normalizedBase = (props.guidesUrl || 'https://docs.compasify.com').replace(/\/+$/, '');
    const guidesRootHref = locale === 'vi' ? `${normalizedBase}/vi/` : `${normalizedBase}/`;

    function guideHref(slug: string): string {
        const cleanSlug = slug.replace(/^\/+/, '');
        return `${guidesRootHref}${cleanSlug}`;
    }

    const showcaseTabs: { id: ShowcaseTab; label: string; icon: typeof KanbanSquare }[] = [
        { id: 'board', label: t('home.showcase.tabBoard'), icon: KanbanSquare },
        { id: 'timeline', label: t('home.showcase.tabTimeline'), icon: GanttChart },
        { id: 'docs', label: t('home.showcase.tabDocs'), icon: DocsLineIcon },
        { id: 'agents', label: t('home.showcase.tabAgents'), icon: Bot },
    ];

    const pillars = [
        {
            icon: KanbanSquare,
            title: t('home.pillars.agileTitle'),
            description: t('home.pillars.agileDesc'),
            guideSlug: 'work-management/agile-boards/',
        },
        {
            icon: CalendarRange,
            title: t('home.pillars.multiLensTitle'),
            description: t('home.pillars.multiLensDesc'),
            guideSlug: 'planning-and-views/multi-lens-views/',
        },
        {
            icon: GanttChart,
            title: t('home.pillars.schedulingTitle'),
            description: t('home.pillars.schedulingDesc'),
            guideSlug: 'planning-and-views/timeline-gantt/',
        },
        {
            icon: DocsLineIcon,
            title: t('home.pillars.docsTitle'),
            description: t('home.pillars.docsDesc'),
            guideSlug: 'native-docs/knowledge-base/',
        },
        {
            icon: Bot,
            title: t('home.pillars.agentsTitle'),
            description: t('home.pillars.agentsDesc'),
            guideSlug: 'automation-and-ai/ai-agents-mcp/',
        },
        {
            icon: ShieldCheck,
            title: t('home.pillars.enterpriseTitle'),
            description: t('home.pillars.enterpriseDesc'),
            guideSlug: 'integrations/redmine-jira-sync/',
        },
    ];

    const roleGuides = [
        {
            icon: Layers,
            title: t('home.guidesSection.card1Title'),
            description: t('home.guidesSection.card1Desc'),
            href: guideHref('getting-started/quick-start/'),
        },
        {
            icon: GanttChart,
            title: t('home.guidesSection.card2Title'),
            description: t('home.guidesSection.card2Desc'),
            href: guideHref('planning-and-views/timeline-gantt/'),
        },
        {
            icon: Terminal,
            title: t('home.guidesSection.card3Title'),
            description: t('home.guidesSection.card3Desc'),
            href: guideHref('automation-and-ai/ai-agents-mcp/'),
        },
        {
            icon: Server,
            title: t('home.guidesSection.card4Title'),
            description: t('home.guidesSection.card4Desc'),
            href: guideHref('administration/self-hosted-deployment/'),
        },
    ];

    return (
        <div className="min-h-screen flex flex-col bg-[var(--bg-canvas)] text-[var(--text-primary)]">
            <Head title={t('home.pageTitle')} />
            <SystemAnnouncementBanner />

            {/* Sticky Public Header */}
            <header className="sticky top-0 z-40 border-b border-[var(--border-default)] bg-[var(--bg-elevated)]/90 backdrop-blur-md">
                <div className="mx-auto flex h-16 max-w-7xl items-center justify-between gap-4 px-4 sm:px-6 lg:px-8">
                    <div className="flex items-center gap-8">
                        <Link href="/" className="flex items-center gap-2 focus:outline-none">
                            <CompasifyLogo size="md" showWordmark appName={appName} />
                        </Link>
                        <nav
                            aria-label="Primary navigation"
                            className="hidden items-center gap-6 text-sm font-medium text-[var(--text-secondary)] md:flex"
                        >
                            <a href="#features" className="transition-colors hover:text-[var(--text-primary)]">
                                {t('home.nav.features')}
                            </a>
                            <a href="#deployment" className="transition-colors hover:text-[var(--text-primary)]">
                                {t('home.nav.deployment')}
                            </a>
                            <a
                                href={guidesRootHref}
                                target="_blank"
                                rel="noopener noreferrer"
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
                {/* Hero Section */}
                <section className="relative overflow-hidden border-b border-[var(--border-subtle)] bg-[var(--bg-surface)]/70">
                    <div
                        aria-hidden="true"
                        className="pointer-events-none absolute inset-x-0 top-0 h-80 opacity-60 dark:opacity-35"
                        style={{
                            background:
                                'radial-gradient(60% 100% at 50% 0%, rgba(12, 102, 228, 0.14) 0%, rgba(12, 102, 228, 0) 75%)',
                        }}
                    />

                    <div className="relative mx-auto max-w-7xl px-4 pb-16 pt-14 sm:px-6 sm:pt-20 lg:px-8">
                        <div className="mx-auto max-w-3xl text-center">
                            <Badge
                                variant="outline"
                                className="mb-5 inline-flex items-center gap-1.5 rounded-full border-[var(--brand-500)]/30 bg-[var(--accent-subtle)] px-3.5 py-1 text-xs font-medium text-[var(--accent-fg)]"
                            >
                                <Sparkles className="size-3.5" />
                                <span>{t('home.hero.badge')}</span>
                            </Badge>

                            <h1 className="text-3xl font-bold tracking-tight text-[var(--text-primary)] sm:text-5xl sm:leading-[1.12]">
                                {t('home.hero.title')}
                            </h1>

                            <p className="mt-5 text-base leading-relaxed text-[var(--text-secondary)] sm:text-lg">
                                {t('home.hero.subtitle')}
                            </p>

                            <div className="mt-8 flex flex-wrap items-center justify-center gap-3">
                                {isAuthenticated ? (
                                    <Button asChild size="lg" className="gap-2 px-6">
                                        <Link href="/your-work">
                                            <span>{t('home.hero.workspaceCta')}</span>
                                            <ArrowRight className="size-4" />
                                        </Link>
                                    </Button>
                                ) : (
                                    <Button asChild size="lg" className="gap-2 px-6">
                                        <Link href="/register">
                                            <span>{t('home.hero.primaryCta')}</span>
                                            <ArrowRight className="size-4" />
                                        </Link>
                                    </Button>
                                )}

                                <Button asChild size="lg" variant="outline" className="gap-2 px-6">
                                    <a
                                        href={guidesRootHref}
                                        target="_blank"
                                        rel="noopener noreferrer"
                                        data-testid="home-hero-guides"
                                    >
                                        <BookOpen className="size-4" />
                                        <span>{t('home.hero.secondaryCta')}</span>
                                    </a>
                                </Button>
                            </div>

                            <div className="mt-7 flex flex-wrap items-center justify-center gap-x-6 gap-y-2 text-xs font-medium text-[var(--text-muted)]">
                                <span className="inline-flex items-center gap-1.5">
                                    <CheckCircle2 className="size-3.5 text-[var(--success-fg)]" />
                                    {t('home.hero.proofCql')}
                                </span>
                                <span className="inline-flex items-center gap-1.5">
                                    <CheckCircle2 className="size-3.5 text-[var(--success-fg)]" />
                                    {t('home.hero.proofParity')}
                                </span>
                                <span className="inline-flex items-center gap-1.5">
                                    <CheckCircle2 className="size-3.5 text-[var(--success-fg)]" />
                                    {t('home.hero.proofAgents')}
                                </span>
                            </div>
                        </div>

                        {/* Interactive Product Showcase */}
                        <div className="mx-auto mt-12 max-w-5xl">
                            <div
                                role="tablist"
                                aria-label="Product views preview"
                                className="mb-3 flex flex-wrap items-center justify-center gap-2"
                            >
                                {showcaseTabs.map((tab) => {
                                    const Icon = tab.icon;
                                    const selected = activeTab === tab.id;
                                    return (
                                        <button
                                            key={tab.id}
                                            type="button"
                                            role="tab"
                                            aria-selected={selected}
                                            onClick={() => setActiveTab(tab.id)}
                                            className={`inline-flex cursor-pointer items-center gap-2 rounded-lg border px-3.5 py-2 text-xs font-semibold transition-colors sm:text-sm ${
                                                selected
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                            }`}
                                        >
                                            <Icon className="size-4" />
                                            <span>{tab.label}</span>
                                        </button>
                                    );
                                })}
                            </div>

                            <div className="overflow-hidden rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] shadow-[var(--shadow-md)]">
                                {/* Window Chrome */}
                                <div className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-2.5 text-xs text-[var(--text-muted)]">
                                    <div className="flex items-center gap-2">
                                        <span className="inline-block size-2.5 rounded-full bg-[var(--border-strong)]" />
                                        <span className="inline-block size-2.5 rounded-full bg-[var(--border-strong)]" />
                                        <span className="inline-block size-2.5 rounded-full bg-[var(--border-strong)]" />
                                        <span className="ml-2 font-mono text-[11px] font-medium text-[var(--text-secondary)]">
                                            ENG · Platform Core
                                        </span>
                                    </div>
                                    <span className="font-mono text-[11px]">{shortcutLabel('K')}</span>
                                </div>

                                <div className="p-4 sm:p-6">
                                    {activeTab === 'board' && (
                                        <div className="space-y-4">
                                            <div className="flex flex-wrap items-center justify-between gap-2">
                                                <div className="flex min-w-0 flex-1 items-center gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-1.5 font-mono text-xs text-[var(--text-secondary)]">
                                                    <Search className="size-3.5 shrink-0 text-[var(--accent-fg)]" />
                                                    <span className="truncate">
                                                        {t('home.showcase.boardCqlSample')}
                                                    </span>
                                                </div>
                                                <Badge variant="outline" className="font-mono text-[11px]">
                                                    {t('home.showcase.boardSprintLabel')}
                                                </Badge>
                                            </div>
                                            <div className="grid gap-3 md:grid-cols-3">
                                                <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                                                    <div className="mb-2.5 flex items-center justify-between text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                                        <span>{t('home.showcase.colTodo')}</span>
                                                        <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px]">
                                                            1
                                                        </span>
                                                    </div>
                                                    <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 shadow-[var(--shadow-sm)]">
                                                        <p className="text-sm font-medium text-[var(--text-primary)]">
                                                            {t('home.showcase.boardIssue1')}
                                                        </p>
                                                        <div className="mt-2.5 flex items-center justify-between text-xs text-[var(--text-muted)]">
                                                            <span className="inline-flex items-center gap-1.5 font-mono">
                                                                <IssueTypeIcon slug="story" className="size-3.5" />
                                                                ENG-142
                                                            </span>
                                                            <Badge variant="default" className="text-[10px]">
                                                                SSO
                                                            </Badge>
                                                        </div>
                                                    </div>
                                                </div>

                                                <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                                                    <div className="mb-2.5 flex items-center justify-between text-xs font-semibold uppercase tracking-wide text-[var(--accent-fg)]">
                                                        <span>{t('home.showcase.colInProgress')}</span>
                                                        <span className="rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 font-mono text-[11px]">
                                                            2
                                                        </span>
                                                    </div>
                                                    <div className="space-y-2.5">
                                                        <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 shadow-[var(--shadow-sm)]">
                                                            <p className="text-sm font-medium text-[var(--text-primary)]">
                                                                {t('home.showcase.boardIssue2')}
                                                            </p>
                                                            <div className="mt-2 flex items-center justify-between text-xs text-[var(--text-muted)]">
                                                                <span className="inline-flex items-center gap-1.5 font-mono">
                                                                    <IssueTypeIcon slug="task" className="size-3.5" />
                                                                    ENG-148
                                                                </span>
                                                                <Badge variant="outline" className="text-[10px]">
                                                                    WASM
                                                                </Badge>
                                                            </div>
                                                        </div>
                                                        <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 shadow-[var(--shadow-sm)]">
                                                            <p className="text-sm font-medium text-[var(--text-primary)]">
                                                                {t('home.showcase.boardIssue3')}
                                                            </p>
                                                            <div className="mt-2 flex items-center justify-between text-xs text-[var(--text-muted)]">
                                                                <span className="inline-flex items-center gap-1.5 font-mono">
                                                                    <IssueTypeIcon slug="story" className="size-3.5" />
                                                                    ENG-151
                                                                </span>
                                                                <Badge variant="outline" className="text-[10px]">
                                                                    Docs
                                                                </Badge>
                                                            </div>
                                                        </div>
                                                    </div>
                                                </div>

                                                <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                                                    <div className="mb-2.5 flex items-center justify-between text-xs font-semibold uppercase tracking-wide text-[var(--success-fg)]">
                                                        <span>{t('home.showcase.colDone')}</span>
                                                        <span className="rounded bg-[var(--success-bg)] px-1.5 py-0.5 font-mono text-[11px]">
                                                            1
                                                        </span>
                                                    </div>
                                                    <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 shadow-[var(--shadow-sm)]">
                                                        <p className="text-sm font-medium text-[var(--text-primary)]">
                                                            {t('home.showcase.boardIssue4')}
                                                        </p>
                                                        <div className="mt-2.5 flex items-center justify-between text-xs text-[var(--text-muted)]">
                                                            <span className="inline-flex items-center gap-1.5 font-mono">
                                                                <IssueTypeIcon slug="bug" className="size-3.5" />
                                                                ENG-139
                                                            </span>
                                                            <Badge className="bg-[var(--success-bg)] text-[var(--success-fg)] hover:bg-[var(--success-bg)] text-[10px]">
                                                                2FA
                                                            </Badge>
                                                        </div>
                                                    </div>
                                                </div>
                                            </div>
                                        </div>
                                    )}

                                    {activeTab === 'timeline' && (
                                        <div className="space-y-4">
                                            <div className="flex flex-wrap items-center justify-between gap-2">
                                                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                                                    {t('home.showcase.timelineTitle')}
                                                </h3>
                                                <Badge
                                                    variant="outline"
                                                    className="border-[var(--brand-500)]/30 bg-[var(--accent-subtle)] font-mono text-[11px] text-[var(--accent-fg)]"
                                                >
                                                    {t('home.showcase.timelineBadge')}
                                                </Badge>
                                            </div>
                                            <div className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                                                {[
                                                    {
                                                        key: 'ENG-110',
                                                        label: t('home.showcase.timelineTask1'),
                                                        left: '4%',
                                                        width: '34%',
                                                        critical: true,
                                                    },
                                                    {
                                                        key: 'ENG-124',
                                                        label: t('home.showcase.timelineTask2'),
                                                        left: '36%',
                                                        width: '38%',
                                                        critical: true,
                                                    },
                                                    {
                                                        key: 'ENG-156',
                                                        label: t('home.showcase.timelineTask3'),
                                                        left: '58%',
                                                        width: '34%',
                                                        critical: false,
                                                    },
                                                ].map((row) => (
                                                    <div
                                                        key={row.key}
                                                        className="grid items-center gap-3 sm:grid-cols-12"
                                                    >
                                                        <div className="flex items-center gap-2 text-xs sm:col-span-4">
                                                            <span className="font-mono text-[var(--text-muted)]">
                                                                {row.key}
                                                            </span>
                                                            <span className="truncate font-medium text-[var(--text-primary)]">
                                                                {row.label}
                                                            </span>
                                                        </div>
                                                        <div className="relative h-7 rounded bg-[var(--bg-subtle)] sm:col-span-8">
                                                            <div
                                                                className={`absolute top-1.5 h-4 rounded-sm ${
                                                                    row.critical
                                                                        ? 'bg-[var(--brand-500)]'
                                                                        : 'bg-[var(--success-fg)]/80'
                                                                }`}
                                                                style={{ left: row.left, width: row.width }}
                                                            />
                                                        </div>
                                                    </div>
                                                ))}
                                            </div>
                                            <p className="text-xs text-[var(--text-muted)]">
                                                {t('home.showcase.timelineFootnote')}
                                            </p>
                                        </div>
                                    )}

                                    {activeTab === 'docs' && (
                                        <div className="grid gap-4 md:grid-cols-12">
                                            <div className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 md:col-span-8">
                                                <div className="flex flex-wrap items-center justify-between gap-2">
                                                    <h3 className="text-base font-semibold text-[var(--text-primary)]">
                                                        {t('home.showcase.docsTitle')}
                                                    </h3>
                                                    <Badge variant="outline" className="font-mono text-[11px]">
                                                        {t('home.showcase.docsStatus')}
                                                    </Badge>
                                                </div>
                                                <p className="text-sm leading-relaxed text-[var(--text-secondary)]">
                                                    {t('home.showcase.docsExcerpt')}
                                                </p>
                                                <div className="rounded-md border border-[var(--brand-500)]/30 bg-[var(--bg-elevated)] p-3">
                                                    <div className="mb-1 flex items-center justify-between text-[11px] font-medium text-[var(--text-muted)]">
                                                        <span className="inline-flex items-center gap-1">
                                                            <Link2 className="size-3.5 text-[var(--accent-fg)]" />
                                                            {t('home.showcase.docsLinkedLabel')}
                                                        </span>
                                                        <span className="rounded bg-[var(--status-in-progress-bg)] px-1.5 py-0.5 font-semibold text-[var(--status-in-progress-fg)]">
                                                            {t('home.showcase.colInProgress')}
                                                        </span>
                                                    </div>
                                                    <div className="flex items-center gap-2 text-sm font-medium">
                                                        <IssueTypeIcon slug="task" className="size-4" />
                                                        <span className="font-mono text-xs text-[var(--text-muted)]">
                                                            ENG-148
                                                        </span>
                                                        <span>{t('home.showcase.boardIssue2')}</span>
                                                    </div>
                                                </div>
                                            </div>
                                            <div className="flex flex-col justify-between rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-xs text-[var(--text-secondary)] md:col-span-4">
                                                <div className="space-y-2">
                                                    <p className="font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                                        Outline
                                                    </p>
                                                    <p className="border-l-2 border-[var(--accent-primary)] pl-2 font-medium text-[var(--accent-fg)]">
                                                        1. Policy Matrix
                                                    </p>
                                                    <p className="pl-2.5">2. Evidence & Diffs</p>
                                                    <p className="pl-2.5">3. Continuation Resume</p>
                                                </div>
                                                <p className="mt-4 border-t border-[var(--border-subtle)] pt-3 text-[11px] text-[var(--text-muted)]">
                                                    {t('home.showcase.docsBacklinks')}
                                                </p>
                                            </div>
                                        </div>
                                    )}

                                    {activeTab === 'agents' && (
                                        <div className="space-y-4">
                                            <div className="flex flex-wrap items-center justify-between gap-2">
                                                <div className="flex items-center gap-2">
                                                    <Bot className="size-4 text-[var(--accent-fg)]" />
                                                    <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                                                        {t('home.showcase.agentsTitle')}
                                                    </h3>
                                                </div>
                                                <Badge className="bg-[var(--warning-bg)] text-[var(--warning-fg)] hover:bg-[var(--warning-bg)] text-[11px]">
                                                    {t('home.showcase.agentsStatus')}
                                                </Badge>
                                            </div>

                                            <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5 text-xs">
                                                <p className="font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                                    {t('home.showcase.agentsMemoryLabel')}
                                                </p>
                                                <p className="mt-1.5 text-sm text-[var(--text-secondary)]">
                                                    {t('home.showcase.agentsMemoryItem')}
                                                </p>
                                            </div>

                                            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--brand-500)]/30 bg-[var(--accent-subtle)]/40 p-3.5">
                                                <div className="flex items-center gap-2 text-sm font-medium text-[var(--text-primary)]">
                                                    <GitBranch className="size-4 text-[var(--accent-fg)]" />
                                                    <span>{t('home.showcase.agentsActionLabel')}</span>
                                                </div>
                                                <div className="flex items-center gap-2">
                                                    <span className="rounded-md bg-[var(--accent-primary)] px-3 py-1.5 text-xs font-semibold text-white">
                                                        {t('home.showcase.agentsApprove')}
                                                    </span>
                                                    <span className="rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-secondary)]">
                                                        {t('home.showcase.agentsReject')}
                                                    </span>
                                                </div>
                                            </div>
                                        </div>
                                    )}
                                </div>
                            </div>
                        </div>
                    </div>
                </section>

                {/* Core Pillars Bento Grid */}
                <section id="features" className="mx-auto max-w-7xl px-4 py-16 sm:px-6 lg:px-8">
                    <div className="mx-auto max-w-2xl text-center">
                        <p className="text-xs font-semibold uppercase tracking-wider text-[var(--accent-fg)]">
                            {t('home.pillars.eyebrow')}
                        </p>
                        <h2 className="mt-2 text-2xl font-bold tracking-tight sm:text-3xl">
                            {t('home.pillars.title')}
                        </h2>
                        <p className="mt-3 text-sm leading-relaxed text-[var(--text-secondary)] sm:text-base">
                            {t('home.pillars.subtitle')}
                        </p>
                    </div>

                    <div className="mt-10 grid gap-5 md:grid-cols-2 lg:grid-cols-3">
                        {pillars.map((pillar) => {
                            const Icon = pillar.icon;
                            return (
                                <a
                                    key={pillar.title}
                                    href={guideHref(pillar.guideSlug)}
                                    target="_blank"
                                    rel="noopener noreferrer"
                                    className="group flex flex-col justify-between rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-6 transition-colors hover:border-[var(--accent-primary)]/50 hover:bg-[var(--bg-surface)]"
                                >
                                    <div>
                                        <div className="mb-4 inline-flex size-10 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                                            <Icon className="size-5" />
                                        </div>
                                        <h3 className="text-base font-semibold text-[var(--text-primary)]">
                                            {pillar.title}
                                        </h3>
                                        <p className="mt-2 text-sm leading-relaxed text-[var(--text-secondary)]">
                                            {pillar.description}
                                        </p>
                                    </div>
                                    <span className="mt-5 inline-flex items-center gap-1 text-xs font-semibold text-[var(--accent-fg)] group-hover:underline">
                                        <span>{t('home.nav.guides')}</span>
                                        <ArrowRight className="size-3.5 transition-transform group-hover:translate-x-0.5" />
                                    </span>
                                </a>
                            );
                        })}
                    </div>
                </section>

                {/* SaaS & Self-Hosted Parity */}
                <section
                    id="deployment"
                    className="border-y border-[var(--border-subtle)] bg-[var(--bg-surface)]/80 py-16"
                >
                    <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
                        <div className="mx-auto max-w-2xl text-center">
                            <p className="text-xs font-semibold uppercase tracking-wider text-[var(--accent-fg)]">
                                {t('home.deployment.eyebrow')}
                            </p>
                            <h2 className="mt-2 text-2xl font-bold tracking-tight sm:text-3xl">
                                {t('home.deployment.title')}
                            </h2>
                            <p className="mt-3 text-sm leading-relaxed text-[var(--text-secondary)] sm:text-base">
                                {t('home.deployment.subtitle')}
                            </p>
                        </div>

                        <div className="mt-10 grid gap-6 lg:grid-cols-2">
                            <div className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-6 shadow-[var(--shadow-sm)]">
                                <div className="flex items-center gap-3">
                                    <div className="inline-flex size-10 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                                        <Cloud className="size-5" />
                                    </div>
                                    <div>
                                        <h3 className="text-base font-semibold">{t('home.deployment.saasTitle')}</h3>
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('home.deployment.saasDesc')}
                                        </p>
                                    </div>
                                </div>
                                <ul className="mt-5 space-y-2.5 text-sm text-[var(--text-secondary)]">
                                    {[
                                        t('home.deployment.saasPoint1'),
                                        t('home.deployment.saasPoint2'),
                                        t('home.deployment.saasPoint3'),
                                    ].map((point) => (
                                        <li key={point} className="flex items-start gap-2.5">
                                            <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-[var(--success-fg)]" />
                                            <span>{point}</span>
                                        </li>
                                    ))}
                                </ul>
                            </div>

                            <div className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-6 shadow-[var(--shadow-sm)]">
                                <div className="flex items-center gap-3">
                                    <div className="inline-flex size-10 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                                        <Server className="size-5" />
                                    </div>
                                    <div>
                                        <h3 className="text-base font-semibold">
                                            {t('home.deployment.selfHostedTitle')}
                                        </h3>
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('home.deployment.selfHostedDesc')}
                                        </p>
                                    </div>
                                </div>
                                <ul className="mt-5 space-y-2.5 text-sm text-[var(--text-secondary)]">
                                    {[
                                        t('home.deployment.selfHostedPoint1'),
                                        t('home.deployment.selfHostedPoint2'),
                                        t('home.deployment.selfHostedPoint3'),
                                    ].map((point) => (
                                        <li key={point} className="flex items-start gap-2.5">
                                            <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-[var(--success-fg)]" />
                                            <span>{point}</span>
                                        </li>
                                    ))}
                                </ul>
                            </div>
                        </div>
                    </div>
                </section>

                {/* Guides Quickstart Hub */}
                <section className="mx-auto max-w-7xl px-4 py-16 sm:px-6 lg:px-8">
                    <div className="flex flex-wrap items-end justify-between gap-4">
                        <div className="max-w-2xl">
                            <p className="text-xs font-semibold uppercase tracking-wider text-[var(--accent-fg)]">
                                {t('home.guidesSection.eyebrow')}
                            </p>
                            <h2 className="mt-2 text-2xl font-bold tracking-tight sm:text-3xl">
                                {t('home.guidesSection.title')}
                            </h2>
                            <p className="mt-2 text-sm leading-relaxed text-[var(--text-secondary)] sm:text-base">
                                {t('home.guidesSection.subtitle')}
                            </p>
                        </div>
                        <Button asChild variant="outline">
                            <a
                                href={guidesRootHref}
                                target="_blank"
                                rel="noopener noreferrer"
                                className="inline-flex items-center gap-2"
                            >
                                <BookOpen className="size-4" />
                                <span>{t('home.guidesSection.browseAll')}</span>
                                <ArrowRight className="size-4" />
                            </a>
                        </Button>
                    </div>

                    <div className="mt-8 grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                        {roleGuides.map((card) => {
                            const Icon = card.icon;
                            return (
                                <a
                                    key={card.title}
                                    href={card.href}
                                    target="_blank"
                                    rel="noopener noreferrer"
                                    className="group rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-5 transition-colors hover:border-[var(--accent-primary)]/50 hover:bg-[var(--bg-surface)]"
                                >
                                    <Icon className="mb-3 size-5 text-[var(--accent-fg)]" />
                                    <h3 className="text-sm font-semibold text-[var(--text-primary)] group-hover:text-[var(--accent-fg)]">
                                        {card.title}
                                    </h3>
                                    <p className="mt-1.5 text-xs leading-relaxed text-[var(--text-secondary)]">
                                        {card.description}
                                    </p>
                                </a>
                            );
                        })}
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
                        <a
                            href={guidesRootHref}
                            target="_blank"
                            rel="noopener noreferrer"
                            className="hover:text-[var(--accent-fg)]"
                        >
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
