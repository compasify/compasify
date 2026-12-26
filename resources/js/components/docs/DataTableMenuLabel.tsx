import { useTranslation } from '@/i18n';

/** The data table entry of a create menu; its name alone does not say what it is for. */
export function DataTableMenuLabel() {
    const { t } = useTranslation();
    return (
        <span className="min-w-0">
            <span className="block">{t('docs.createTypes.database')}</span>
            <span className="block text-xs text-[var(--text-muted)]">{t('docs.createTypes.databaseDesc')}</span>
        </span>
    );
}
