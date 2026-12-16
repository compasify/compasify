import { Link, usePage } from '@inertiajs/react';
import { BookOpen } from 'lucide-react';
import { type ReactNode, useEffect } from 'react';
import { toast } from 'sonner';
import { CompasifyLogo } from '@/components/icons/JiraIcons';
import { LocaleToggle } from '@/components/shell/LocaleToggle';
import { ThemeToggle } from '@/components/shell/ThemeToggle';
import { Button } from '@/components/ui/button';
import { Toaster } from '@/components/ui/sonner';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';

export function AuthLayout({ children, wide = false }: { children: ReactNode; wide?: boolean }) {
    useTheme();
    const { t, locale } = useTranslation();
    const page = usePage<SharedPageProps>();
    const guidesBase = (page.props?.guidesUrl || 'https://docs.compasify.com').replace(/\/+$/, '');
    const guidesHref = locale === 'vi' ? `${guidesBase}/vi/` : `${guidesBase}/`;
    const flashToast = typeof page.flash?.toast === 'string' ? page.flash.toast : null;
    const status = typeof page.props?.status === 'string' ? page.props.status : null;

    useEffect(() => {
        if (flashToast) {
            toast.success(flashToast);
        }
    }, [flashToast]);

    useEffect(() => {
        if (status && status !== flashToast) {
            toast.info(status);
        }
    }, [status, flashToast]);

    return (
        <div className="min-h-screen flex flex-col bg-[var(--bg-surface)] text-[var(--text-primary)]">
            <header className="flex items-center justify-between px-6 py-4">
                <Link href="/" className="inline-flex items-center">
                    <CompasifyLogo size="md" showWordmark appName={page.props?.appName || 'Compasify'} />
                </Link>
                <div className="flex items-center gap-1.5">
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

            <main className="flex flex-1 items-center justify-center px-4 py-8">
                <div
                    className={`w-full rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-7 shadow-[var(--shadow-sm)] ${
                        wide ? 'max-w-5xl' : 'max-w-md'
                    }`}
                >
                    {children}
                </div>
            </main>

            <Toaster position="bottom-right" richColors closeButton />
        </div>
    );
}
