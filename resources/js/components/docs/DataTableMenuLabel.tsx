import { useTranslation } from '@/i18n';

/** The entry of a create menu for a kind of table; the names alone do not tell the two apart. */
export function DataTableMenuLabel({ type = 'database' }: { type?: 'database' | 'spreadsheet' }) {
    const { t } = useTranslation();
    return (
        <span className="min-w-0">
            <span className="block">{t(`docs.createTypes.${type}`)}</span>
            <span className="block text-xs text-[var(--text-muted)]">{t(`docs.createTypes.${type}Desc`)}</span>
        </span>
    );
}
