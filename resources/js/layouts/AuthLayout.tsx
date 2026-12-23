import { Link, usePage } from '@inertiajs/react';
import { BookOpen, LifeBuoy } from 'lucide-react';
import { type ReactNode, useEffect } from 'react';
import { toast } from 'sonner';
import { CompasifyLogo } from '@/components/icons/JiraIcons';
import { LocaleToggle } from '@/components/shell/LocaleToggle';
import { SystemAnnouncementBanner } from '@/components/shell/SystemAnnouncementBanner';
import { ThemeToggle } from '@/components/shell/ThemeToggle';
import { Button } from '@/components/ui/button';
import { Toaster } from '@/components/ui/sonner';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import { serverMessage } from '@/i18n/server-messages';
import { resolveSupportHref } from '@/lib/branding';
import type { SharedPageProps } from '@/types/auth';

export function AuthLayout({ children, wide = false }: { children: ReactNode; wide?: boolean }) {
    useTheme();
    const { t, locale } = useTranslation();
    const page = usePage<SharedPageProps>();
    const branding = page.props?.systemBranding;
    const guidesBase = (page.props?.guidesUrl || 'https://docs.compasify.com').replace(/\/+$/, '');
    const guidesHref = locale === 'vi' ? `${guidesBase}/vi/` : `${guidesBase}/`;
    const supportHref = resolveSupportHref(branding);
    const showPoweredBy = branding?.showPoweredBy ?? true;
    const flashToast = typeof page.flash?.toast === 'string' ? page.flash.toast : null;
    const status = typeof page.props?.status === 'string' ? page.props.status : null;

    useEffect(() => {
        if (flashToast) {
            toast.success(serverMessage(flashToast, locale));
        }
    }, [flashToast, locale]);

    useEffect(() => {
        if (status && status !== flashToast) {
            toast.info(serverMessage(status, locale));
        }
    }, [status, flashToast, locale]);

    const hasFooterContent =
        Boolean(branding?.termsUrl) || Boolean(branding?.privacyUrl) || Boolean(supportHref) || showPoweredBy;

    return (
        <div className="min-h-screen flex flex-col bg-[var(--bg-surface)] text-[var(--text-primary)]">
            <SystemAnnouncementBanner />
            <header className="flex items-center justify-between px-6 py-4">
                <Link href="/" className="inline-flex items-center">
                    <CompasifyLogo size="md" showWordmark appName={page.props?.appName || 'Compasify'} />
                </Link>
                <div className="flex items-center gap-1.5">
                    {supportHref && (
                        <Button
                            asChild
                            variant="ghost"
                            size="sm"
                            className="gap-1.5 text-xs text-[var(--text-secondary)]"
                        >
                            <a
                                href={supportHref}
                                target={supportHref.startsWith('http') ? '_blank' : undefined}
                                rel={supportHref.startsWith('http') ? 'noopener noreferrer' : undefined}
                                data-testid="auth-support-link"
                            >
                                <LifeBuoy className="size-3.5" />
                                <span className="hidden sm:inline">{t('nav.support')}</span>
                            </a>
                        </Button>
                    )}
                    <Button asChild variant="ghost" size="sm" className="gap-1.5 text-xs text-[var(--text-secondary)]">
                        <a href={guidesHref} target="_blank" rel="noopener noreferrer" data-testid="auth-guides-link">
                            <BookOpen className="size-3.5" />
                            <span>{t('nav.guides')}</span>
                        </a>
                    </Button>
                    <LocaleToggle />
                    <ThemeToggle />
                </div>
            </header>

            <main className="flex flex-1 flex-col items-center justify-center px-4 py-8">
                {branding?.tagline && (
                    <p className="mb-4 max-w-md text-center text-sm text-[var(--text-secondary)]">{branding.tagline}</p>
                )}
                <div
                    className={`w-full rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-7 shadow-[var(--shadow-sm)] ${
                        wide ? 'max-w-5xl' : 'max-w-md'
                    }`}
                >
                    {children}
                </div>
            </main>

            {hasFooterContent && (
                <footer className="flex flex-wrap items-center justify-center gap-x-4 gap-y-1 px-6 py-4 text-xs text-[var(--text-muted)]">
                    {branding?.termsUrl && (
                        <a
                            href={branding.termsUrl}
                            target={branding.termsUrl.startsWith('http') ? '_blank' : undefined}
                            rel={branding.termsUrl.startsWith('http') ? 'noopener noreferrer' : undefined}
                            className="hover:text-[var(--text-primary)] hover:underline"
                        >
                            {t('systemBanner.terms')}
                        </a>
                    )}
                    {branding?.privacyUrl && (
                        <a
                            href={branding.privacyUrl}
                            target={branding.privacyUrl.startsWith('http') ? '_blank' : undefined}
                            rel={branding.privacyUrl.startsWith('http') ? 'noopener noreferrer' : undefined}
                            className="hover:text-[var(--text-primary)] hover:underline"
                        >
                            {t('systemBanner.privacy')}
                        </a>
                    )}
                    {supportHref && (
                        <a
                            href={supportHref}
                            target={supportHref.startsWith('http') ? '_blank' : undefined}
                            rel={supportHref.startsWith('http') ? 'noopener noreferrer' : undefined}
                            className="hover:text-[var(--text-primary)] hover:underline"
                        >
                            {t('nav.support')}
                        </a>
                    )}
                    {showPoweredBy && (
                        <span data-testid="powered-by-footer" className="opacity-80">
                            {t('systemBanner.poweredBy')}
                        </span>
                    )}
                </footer>
            )}

            <Toaster position="bottom-right" richColors closeButton />
        </div>
    );
}
