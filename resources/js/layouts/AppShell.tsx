import { usePage } from '@inertiajs/react';
import { type ReactNode, useEffect, useState } from 'react';
import { GlobalCreateModal } from '@/components/shell/GlobalCreateModal';
import { QuickSearchModal } from '@/components/shell/QuickSearchModal';
import { TopNav } from '@/components/shell/TopNav';
import { TooltipProvider } from '@/components/ui/tooltip';
import { useTheme } from '@/hooks/useTheme';
import type { SharedPageProps } from '@/types/auth';

export function AppShell({ children, fullBleed = false }: { children: ReactNode; fullBleed?: boolean }) {
    useTheme();
    const page = usePage<SharedPageProps>();
    const toast = typeof page.flash?.toast === 'string' ? page.flash.toast : null;
    const status = page.props.status;
    const banner = toast || status;

    const [searchOpen, setSearchOpen] = useState(false);
    const [createOpen, setCreateOpen] = useState(false);

    useEffect(() => {
        const handleKeyDown = (e: KeyboardEvent) => {
            if (e.key !== '/' || e.metaKey || e.ctrlKey || e.altKey) return;
            const target = e.target as HTMLElement | null;
            const tag = target?.tagName?.toLowerCase();
            if (tag === 'input' || tag === 'textarea' || tag === 'select' || target?.isContentEditable) {
                return;
            }
            e.preventDefault();
            setSearchOpen(true);
        };
        window.addEventListener('keydown', handleKeyDown);
        return () => window.removeEventListener('keydown', handleKeyDown);
    }, []);

    return (
        <TooltipProvider>
            <div className="min-h-screen flex flex-col bg-[var(--bg-canvas)] text-[var(--text-primary)]">
                <TopNav onOpenSearch={() => setSearchOpen(true)} onOpenCreate={() => setCreateOpen(true)} />

                {banner && (
                    <div
                        role="status"
                        data-testid="flash-banner"
                        className="border-b border-[var(--border-default)] bg-[var(--accent-subtle)] px-4 py-2 text-center text-xs font-medium text-[var(--accent-fg)]"
                    >
                        {banner}
                    </div>
                )}

                {fullBleed ? (
                    <div className="flex flex-1 min-h-0">{children}</div>
                ) : (
                    <main className="mx-auto w-full max-w-6xl flex-1 px-4 py-6 sm:px-6">{children}</main>
                )}

                <QuickSearchModal open={searchOpen} onOpenChange={setSearchOpen} />
                <GlobalCreateModal open={createOpen} onOpenChange={setCreateOpen} />
            </div>
        </TooltipProvider>
    );
}
