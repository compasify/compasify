import { ClipboardCheck, type LucideIcon, Laptop, Plus, ShieldAlert, Truck } from 'lucide-react';
import { type TranslationKey, useTranslation } from '@/i18n';
import { DATABASE_TEMPLATES, type DatabaseTemplate } from '@/lib/databaseTemplates';

const ICONS: Record<DatabaseTemplate['key'], LucideIcon> = {
    blank: Plus,
    suppliers: Truck,
    assets: Laptop,
    decisions: ClipboardCheck,
    risks: ShieldAlert,
};

/** What a table without columns shows: what it is for, and templates to start from. */
export function DatabaseStart({ busy, onPick }: { busy: boolean; onPick: (template: DatabaseTemplate) => void }) {
    const { t } = useTranslation();
    return (
        <div className="space-y-4 p-4" data-testid="database-start">
            <div className="max-w-2xl space-y-1">
                <p className="text-sm font-semibold text-[var(--text-primary)]">{t('docs.database.startTitle')}</p>
                <p className="text-xs text-[var(--text-secondary)]">{t('docs.database.startDesc')}</p>
            </div>
            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                {DATABASE_TEMPLATES.map((template) => {
                    const Icon = ICONS[template.key];
                    return (
                        <button
                            key={template.key}
                            type="button"
                            disabled={busy}
                            onClick={() => onPick(template)}
                            data-testid={`database-template-${template.key}`}
                            className="flex cursor-pointer items-start gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 text-left hover:border-[var(--accent-fg)] hover:bg-[var(--bg-hover)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] disabled:opacity-60"
                        >
                            <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                                <Icon className="h-4 w-4" />
                            </span>
                            <span className="min-w-0 space-y-0.5">
                                <span className="block text-sm font-medium text-[var(--text-primary)]">
                                    {t(`docs.database.templates.${template.key}`)}
                                </span>
                                <span className="block text-xs text-[var(--text-secondary)]">
                                    {template.key === 'blank'
                                        ? t('docs.database.templates.blankDesc')
                                        : template.columns
                                              .map((c) =>
                                                  t(`docs.database.templates.columns.${c.id}` as TranslationKey),
                                              )
                                              .join(', ')}
                                </span>
                            </span>
                        </button>
                    );
                })}
            </div>
        </div>
    );
}
