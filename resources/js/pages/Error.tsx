import { Head, Link, usePage } from '@inertiajs/react';
import { ArrowLeft, Home, LifeBuoy, ShieldAlert } from 'lucide-react';
import { CompasifyLogo } from '@/components/icons/JiraIcons';
import { LocaleToggle } from '@/components/shell/LocaleToggle';
import { ThemeToggle } from '@/components/shell/ThemeToggle';
import { Button } from '@/components/ui/button';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import { resolveSupportHref } from '@/lib/branding';
import type { SharedPageProps } from '@/types/auth';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

export default function Error({ error }: Props) {
    useTheme();
    const { t } = useTranslation();
    const page = usePage<SharedPageProps>();
    const supportHref = resolveSupportHref(page.props?.systemBranding);

    const title =
        error.status === 404
            ? t('errors.notFoundTitle')
            : error.status === 403
              ? t('errors.forbiddenTitle')
              : t('errors.serverErrorTitle');

    const desc =
        error.status === 404
            ? t('errors.notFoundDesc')
            : error.status === 403
              ? t('errors.forbiddenDesc')
              : t('errors.serverErrorDesc');

    return (
        <div className="flex min-h-screen flex-col bg-[var(--bg-surface)] text-[var(--text-primary)]">
            <header className="flex items-center justify-between px-6 py-4">
                <Link href="/your-work" className="inline-flex items-center">
                    <CompasifyLogo size="md" showWordmark appName={page.props?.appName || 'Compasify'} />
                </Link>
                <div className="flex items-center gap-1.5">
                    <LocaleToggle />
                    <ThemeToggle />
                </div>
            </header>

            <main className="flex flex-1 items-center justify-center px-4 py-12">
                <Head title={`${error.status} · ${title}`} />
                <div className="w-full max-w-md rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-8 text-center shadow-[var(--shadow-sm)]">
                    <div className="mx-auto mb-4 flex h-12 w-12 items-center justify-center rounded-xl bg-[var(--danger-bg)] text-[var(--danger-fg)]">
                        <ShieldAlert className="h-6 w-6" />
                    </div>
                    <p className="font-mono text-xs font-bold uppercase tracking-widest text-[var(--accent-fg)]">
                        HTTP {error.status}
                    </p>
                    <h1 className="mt-1.5 text-xl font-bold tracking-tight text-[var(--text-primary)]">{title}</h1>
                    <p className="mt-2 text-sm leading-relaxed text-[var(--text-muted)]">{error.message || desc}</p>

                    <div className="mt-6 flex flex-wrap items-center justify-center gap-2.5">
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={() => {
                                if (typeof window !== 'undefined') {
                                    window.history.back();
                                }
                            }}
                        >
                            <ArrowLeft className="h-4 w-4" />
                            <span>{t('errors.goBack')}</span>
                        </Button>
                        <Button asChild size="sm">
                            <Link href="/your-work">
                                <Home className="h-4 w-4" />
                                <span>{t('errors.backHome')}</span>
                            </Link>
                        </Button>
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
                    </div>
                </div>
            </main>
        </div>
    );
}
