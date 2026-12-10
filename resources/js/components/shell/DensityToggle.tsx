import { Rows3, Rows4 } from 'lucide-react';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useDensity } from '@/hooks/useDensity';
import { useTranslation } from '@/i18n';

export function DensityToggle() {
    const { t } = useTranslation();
    const { density, isCompact, setDensity } = useDensity();

    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    aria-label={t('density.label')}
                    title={`${t('density.label')}: ${isCompact ? t('density.compact') : t('density.comfortable')}`}
                    data-testid="density-toggle"
                    className="h-8 w-8"
                >
                    {isCompact ? <Rows4 className="h-4 w-4" /> : <Rows3 className="h-4 w-4" />}
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="min-w-[200px]">
                <DropdownMenuItem onClick={() => setDensity('comfortable')} data-testid="density-comfortable">
                    <Rows3 className="h-3.5 w-3.5 shrink-0" />
                    <div className="flex flex-1 flex-col">
                        <span className="text-xs font-medium">{t('density.comfortable')}</span>
                        <span className="text-[10px] text-[var(--text-muted)]">{t('density.comfortableDesc')}</span>
                    </div>
                    {density === 'comfortable' && <span className="text-xs text-[var(--accent-fg)]">●</span>}
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => setDensity('compact')} data-testid="density-compact">
                    <Rows4 className="h-3.5 w-3.5 shrink-0" />
                    <div className="flex flex-1 flex-col">
                        <span className="text-xs font-medium">{t('density.compact')}</span>
                        <span className="text-[10px] text-[var(--text-muted)]">{t('density.compactDesc')}</span>
                    </div>
                    {density === 'compact' && <span className="text-xs text-[var(--accent-fg)]">●</span>}
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
