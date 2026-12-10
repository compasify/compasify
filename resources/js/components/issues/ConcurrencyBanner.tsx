import { AlertTriangle, RefreshCw, Upload } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { DescriptionConflictPayload } from '@/types/issue';

export function ConcurrencyBanner({
    conflict,
    onReloadLatest,
    onOverwrite,
    saving,
}: {
    conflict: DescriptionConflictPayload;
    onReloadLatest: () => void;
    onOverwrite: () => void;
    saving: boolean;
}) {
    const { t } = useTranslation();

    return (
        <div
            data-testid="concurrency-conflict-banner"
            className="rounded-md border border-[var(--warning-fg)]/40 bg-[var(--warning-bg)] p-3 text-xs text-[var(--text-primary)] space-y-2"
        >
            <div className="flex items-start gap-2">
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-[var(--warning-fg)]" />
                <div className="space-y-0.5">
                    <p className="font-semibold text-[var(--warning-fg)]">{t('issues.conflictTitle')}</p>
                    <p className="text-[var(--text-secondary)]">
                        {t('issues.conflictDescription', { version: String(conflict.current_description_version) })}
                        {conflict.updated_by && ` · ${t('issues.conflictUpdatedBy', { user: conflict.updated_by })}`}
                    </p>
                </div>
            </div>
            <div className="flex flex-wrap gap-2 pl-6">
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={onReloadLatest}
                    data-testid="conflict-reload-btn"
                    className="h-7 gap-1 text-xs"
                >
                    <RefreshCw className="h-3 w-3" />
                    <span>{t('issues.conflictReload')}</span>
                </Button>
                <Button
                    type="button"
                    size="sm"
                    disabled={saving}
                    onClick={onOverwrite}
                    data-testid="conflict-overwrite-btn"
                    className="h-7 gap-1 text-xs"
                >
                    <Upload className="h-3 w-3" />
                    <span>{t('issues.conflictOverwrite')}</span>
                </Button>
            </div>
        </div>
    );
}
