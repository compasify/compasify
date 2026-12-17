import { Head, usePage } from '@inertiajs/react';
import { FormRenderer } from '@/components/forms/FormRenderer';
import { CompasifyLogo } from '@/components/icons/JiraIcons';
import { LocaleToggle } from '@/components/shell/LocaleToggle';
import { ThemeToggle } from '@/components/shell/ThemeToggle';
import { Toaster } from '@/components/ui/sonner';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { PublicFormPageProps } from '@/types/views';

export default function PublicFormSubmit({ form, project, issueType, metadata, submitUrl }: PublicFormPageProps) {
    useTheme();
    const { t } = useTranslation();
    const page = usePage<SharedPageProps>();
    const showPoweredBy = page.props?.systemBranding?.showPoweredBy ?? true;

    return (
        <div className="min-h-screen flex flex-col bg-[var(--bg-surface)] text-[var(--text-primary)]">
            <Head title={`${project.name} · ${form.title}`} />

            <header className="flex items-center justify-between px-6 py-4">
                <CompasifyLogo size="md" showWordmark appName={page.props?.appName || 'Compasify'} />
                <div className="flex items-center gap-1.5">
                    <LocaleToggle />
                    <ThemeToggle />
                </div>
            </header>

            <main className="flex flex-1 items-start justify-center px-4 py-8">
                <div
                    className="w-full max-w-2xl rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-6 sm:p-8 shadow-[var(--shadow-sm)]"
                    data-testid="public-form-card"
                >
                    <FormRenderer
                        formTitle={form.title}
                        formDescription={form.description}
                        allowAttachments={form.allow_attachments}
                        confirmationMessage={form.confirmation_message}
                        fieldsConfig={form.fields_config}
                        issueType={issueType}
                        projectInfo={project}
                        channel="public"
                        submitUrl={submitUrl}
                        metadata={metadata}
                    />
                </div>
            </main>

            {showPoweredBy && (
                <footer className="px-6 py-4 text-center text-xs text-[var(--text-muted)]">
                    <span data-testid="powered-by-footer">{t('systemBanner.poweredBy')}</span>
                </footer>
            )}

            <Toaster position="bottom-right" richColors closeButton />
        </div>
    );
}
