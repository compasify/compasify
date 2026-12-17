import { Head, Link, usePage } from '@inertiajs/react';
import { LifeBuoy, LogIn, Wrench } from 'lucide-react';
import { useEffect } from 'react';
import { CompasifyLogo } from '@/components/icons/JiraIcons';
import { LocaleToggle } from '@/components/shell/LocaleToggle';
import { ThemeToggle } from '@/components/shell/ThemeToggle';
import { Button } from '@/components/ui/button';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import { applySystemBranding, resolveSupportHref } from '@/lib/branding';
import type { SharedPageProps } from '@/types/auth';

export default function Maintenance({ maintenanceMessage }: { maintenanceMessage?: string | null }) {
    useTheme();
    const { t } = useTranslation();
    const page = usePage<SharedPageProps>();
    const branding = page.props?.systemBranding;
    const supportHref = resolveSupportHref(branding);
    const message = maintenanceMessage || branding?.maintenanceMessage || t('maintenance.defaultMessage');

    useEffect(() => {
        applySystemBranding(branding, page.props?.appName);
    }, [branding, page.props?.appName]);

    return (
        <div className="flex min-h-screen flex-col bg-[var(--bg-surface)] text-[var(--text-primary)]">
            <Head title={t('maintenance.title')} />

            <header className="flex items-center justify-between px-6 py-4">
                <CompasifyLogo size="md" showWordmark appName={page.props?.appName || 'Compasify'} />
                <div className="flex items-center gap-1.5">
                    <LocaleToggle />
                    <ThemeToggle />
                </div>
            </header>

            <main className="flex flex-1 items-center justify-center px-4 py-12">
                <div
                    data-testid="maintenance-card"
                    className="w-full max-w-md rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-8 text-center shadow-[var(--shadow-sm)]"
                >
                    <div className="mx-auto mb-4 flex h-12 w-12 items-center justify-center rounded-xl bg-[var(--warning-bg)] text-[var(--warning-fg)]">
                        <Wrench className="h-6 w-6" />
                    </div>
                    <p className="font-mono text-xs font-bold uppercase tracking-widest text-[var(--warning-fg)]">
                        HTTP 503
                    </p>
                    <h1 className="mt-1.5 text-xl font-bold tracking-tight text-[var(--text-primary)]">
                        {t('maintenance.title')}
                    </h1>
                    <p className="mt-2 whitespace-pre-line text-sm leading-relaxed text-[var(--text-muted)]">
                        {message}
                    </p>

                    <div className="mt-6 flex flex-wrap items-center justify-center gap-2.5">
                        {supportHref && (
                            <Button asChild variant="outline" size="sm">
                                <a
                                    href={supportHref}
                                    target={supportHref.startsWith('http') ? '_blank' : undefined}
                                    rel={supportHref.startsWith('http') ? 'noopener noreferrer' : undefined}
                                >
                                    <LifeBuoy className="h-4 w-4" />
                                    <span>{t('nav.support')}</span>
                                </a>
                            </Button>
                        )}
                        <Button asChild variant="ghost" size="sm">
                            <Link href="/login">
                                <LogIn className="h-4 w-4" />
                                <span>{t('maintenance.adminSignIn')}</span>
                            </Link>
                        </Button>
                    </div>
                </div>
            </main>
        </div>
    );
}
