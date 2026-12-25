import { useTranslation } from '@/i18n';
import { formatNumber } from './reportData';

/** Change against the previous period. `better` says which direction is good news. */
export function Delta({
    current,
    previous,
    better,
    unit = '',
}: {
    current: number | null;
    previous: number | null;
    better?: 'up' | 'down';
    unit?: string;
}) {
    const { t, locale } = useTranslation();
    if (current === null || previous === null) return <>{t('agile.reports.noComparison')}</>;
    const change = current - previous;
    if (Math.abs(change) < 0.05) return <>{t('agile.reports.sameAsBefore')}</>;
    const good = better && change > 0 === (better === 'up');
    const tone = !better
        ? 'text-[var(--text-secondary)]'
        : good
          ? 'text-[var(--success-fg)]'
          : 'text-[var(--danger-fg)]';
    return (
        <>
            <span className={`font-semibold ${tone}`}>
                {change > 0 ? '▲' : '▼'} {formatNumber(Math.abs(change), locale)}
                {unit}
            </span>{' '}
            {t('agile.reports.vsPrevious')}
        </>
    );
}
