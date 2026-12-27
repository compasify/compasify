import { X } from 'lucide-react';
import type { ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';

/** The column beside the conversation; it covers the conversation where there is no room for both. */
export function SidePanel({
    title,
    subtitle,
    onClose,
    children,
}: {
    title: string;
    subtitle?: string;
    onClose: () => void;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    return (
        <aside
            aria-label={title}
            data-testid="chat-panel"
            className="absolute inset-0 z-20 flex min-h-0 flex-col border-l border-[var(--border-default)] bg-[var(--bg-canvas)] xl:static xl:w-96 xl:shrink-0"
        >
            <header className="flex h-14 shrink-0 items-center gap-2 border-b border-[var(--border-default)] px-4">
                <div className="min-w-0 flex-1">
                    <h2 className="truncate text-sm font-semibold">{title}</h2>
                    {subtitle && <p className="truncate text-xs text-[var(--text-muted)]">{subtitle}</p>}
                </div>
                <Button type="button" variant="ghost" size="icon" aria-label={t('common.close')} onClick={onClose}>
                    <X className="size-4" />
                </Button>
            </header>
            {children}
        </aside>
    );
}
