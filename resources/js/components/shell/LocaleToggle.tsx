import { router } from '@inertiajs/react';
import { Globe } from 'lucide-react';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import type { Locale } from '@/types/auth';

export function LocaleToggle() {
    const { t, locale } = useTranslation();

    const changeLocale = (next: Locale) => {
        if (typeof document !== 'undefined') {
            document.cookie = `locale=${encodeURIComponent(next)};path=/;max-age=${60 * 60 * 24 * 365};SameSite=Lax`;
        }
        router.patch(
            '/profile/locale',
            { locale: next },
            {
                preserveScroll: true,
                preserveState: true,
            },
        );
    };

    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-label={t('locale.label')}
                    data-testid="locale-toggle"
                    className="h-8 gap-1.5 px-2 text-xs font-semibold uppercase"
                >
                    <Globe className="h-3.5 w-3.5" />
                    <span>{locale}</span>
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="min-w-[140px]">
                <DropdownMenuItem onClick={() => changeLocale('en')} data-testid="locale-en">
                    <span className="flex-1">{t('locale.en')}</span>
                    {locale === 'en' && <span className="text-xs text-[var(--accent-fg)]">●</span>}
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => changeLocale('vi')} data-testid="locale-vi">
                    <span className="flex-1">{t('locale.vi')}</span>
                    {locale === 'vi' && <span className="text-xs text-[var(--accent-fg)]">●</span>}
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
