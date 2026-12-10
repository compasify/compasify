import { Monitor, Moon, Sun } from 'lucide-react';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';

export function ThemeToggle() {
    const { t } = useTranslation();
    const { theme, effectiveTheme, setTheme } = useTheme();

    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    aria-label={t('theme.label')}
                    data-testid="theme-toggle"
                    className="h-8 w-8"
                >
                    {effectiveTheme === 'dark' ? <Moon className="h-4 w-4" /> : <Sun className="h-4 w-4" />}
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="min-w-[140px]">
                <DropdownMenuItem onClick={() => setTheme('light')} data-testid="theme-light">
                    <Sun className="h-3.5 w-3.5" />
                    <span className="flex-1">{t('theme.light')}</span>
                    {theme === 'light' && <span className="text-xs text-[var(--accent-fg)]">●</span>}
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => setTheme('dark')} data-testid="theme-dark">
                    <Moon className="h-3.5 w-3.5" />
                    <span className="flex-1">{t('theme.dark')}</span>
                    {theme === 'dark' && <span className="text-xs text-[var(--accent-fg)]">●</span>}
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => setTheme('system')} data-testid="theme-system">
                    <Monitor className="h-3.5 w-3.5" />
                    <span className="flex-1">{t('theme.system')}</span>
                    {theme === 'system' && <span className="text-xs text-[var(--accent-fg)]">●</span>}
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
