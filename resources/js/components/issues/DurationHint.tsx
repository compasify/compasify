import { useTranslation } from '@/i18n';
import { formatDuration, parseEnteredDuration } from './duration';

/** Shows how a typed duration will be read, or the server's complaint about it. */
export function DurationHint({ id, value, error }: { id: string; value: string; error?: string }) {
    const { t } = useTranslation();
    const minutes = parseEnteredDuration(value);
    const isInvalid = Boolean(error) || (value.trim() !== '' && minutes === null);

    return (
        <p
            id={id}
            data-testid={id}
            aria-live="polite"
            className={`text-[11px] ${isInvalid ? 'text-[var(--danger-fg)]' : 'text-[var(--text-muted)]'}`}
        >
            {error ??
                (minutes !== null
                    ? `= ${formatDuration(minutes)}`
                    : isInvalid
                      ? t('issues.durationInvalid')
                      : t('issues.durationHint'))}
        </p>
    );
}
