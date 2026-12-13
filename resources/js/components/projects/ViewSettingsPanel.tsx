import { RotateCcw, SlidersHorizontal } from 'lucide-react';
import type { ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';

interface ViewSettingsPanelProps {
    title?: string;
    buttonLabel?: string;
    onReset?: () => void;
    testId?: string;
    children: ReactNode;
    widthClass?: string;
}

export function ViewSettingsPanel({
    title,
    buttonLabel,
    onReset,
    testId = 'view-settings-btn',
    children,
    widthClass = 'w-72',
}: ViewSettingsPanelProps) {
    const { t } = useTranslation();

    return (
        <Popover>
            <PopoverTrigger asChild>
                <Button type="button" variant="outline" size="sm" data-testid={testId} className="h-8 gap-1.5 text-xs">
                    <SlidersHorizontal className="h-3.5 w-3.5" />
                    <span>{buttonLabel ?? t('agile.board.viewSettings')}</span>
                </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className={`${widthClass} p-0`}>
                <div className="flex items-center justify-between border-b border-[var(--border-default)] px-3.5 py-2.5">
                    <div className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                        <SlidersHorizontal className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                        <span>{title ?? t('agile.board.viewSettings')}</span>
                    </div>
                    {onReset && (
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            onClick={onReset}
                            className="h-6 gap-1 px-1.5 text-[11px] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                        >
                            <RotateCcw className="h-3 w-3" />
                            <span>{t('agile.board.resetView')}</span>
                        </Button>
                    )}
                </div>
                <div className="max-h-[70vh] space-y-3 overflow-y-auto p-3.5 text-xs">{children}</div>
            </PopoverContent>
        </Popover>
    );
}
