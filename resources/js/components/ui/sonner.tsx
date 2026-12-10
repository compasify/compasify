import { Toaster as SonnerToaster, type ToasterProps } from 'sonner';
import { useTheme } from '@/hooks/useTheme';

export function Toaster(props: ToasterProps) {
    const { effectiveTheme } = useTheme();

    return (
        <SonnerToaster
            theme={effectiveTheme}
            position="bottom-right"
            richColors
            closeButton
            toastOptions={{
                classNames: {
                    toast: 'border border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-[var(--shadow-md)] font-sans text-xs',
                    title: 'font-semibold text-[var(--text-primary)]',
                    description: 'text-[var(--text-secondary)]',
                    closeButton:
                        'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-muted)] hover:text-[var(--text-primary)]',
                },
            }}
            {...props}
        />
    );
}
