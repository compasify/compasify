import { usePage } from '@inertiajs/react';
import { type ReactNode, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { GlobalCreateModal } from '@/components/shell/GlobalCreateModal';
import { KeyboardShortcutsModal } from '@/components/shell/KeyboardShortcutsModal';
import { PageSkeleton } from '@/components/shell/PageSkeleton';
import { QuickSearchModal } from '@/components/shell/QuickSearchModal';
import { TopNav } from '@/components/shell/TopNav';
import { Toaster } from '@/components/ui/sonner';
import { TooltipProvider } from '@/components/ui/tooltip';
import { useDensity } from '@/hooks/useDensity';
import { useJiraShortcuts } from '@/hooks/useJiraShortcuts';
import { useTheme } from '@/hooks/useTheme';
import type { SharedPageProps } from '@/types/auth';

export function AppShell({ children, fullBleed = false }: { children: ReactNode; fullBleed?: boolean }) {
    useTheme();
    useDensity();
    const page = usePage<SharedPageProps>();
    const flashToast = typeof page.flash?.toast === 'string' ? page.flash.toast : null;
    const status = typeof page.props.status === 'string' ? page.props.status : null;

    const [searchOpen, setSearchOpen] = useState(false);
    const [createOpen, setCreateOpen] = useState(false);
    const [shortcutsOpen, setShortcutsOpen] = useState(false);

    useEffect(() => {
        if (flashToast) {
            toast.success(flashToast);
        }
    }, [flashToast]);

    useEffect(() => {
        if (status && status !== flashToast) {
            toast.info(status);
        }
    }, [status, flashToast]);

    useJiraShortcuts({
        onOpenCommandPalette: () => setSearchOpen(true),
        onOpenCreate: () => setCreateOpen(true),
        onOpenShortcuts: () => setShortcutsOpen(true),
    });

    return (
        <TooltipProvider>
            <div className="min-h-screen flex flex-col bg-[var(--bg-canvas)] text-[var(--text-primary)]">
                <TopNav
                    onOpenSearch={() => setSearchOpen(true)}
                    onOpenCreate={() => setCreateOpen(true)}
                    onOpenShortcuts={() => setShortcutsOpen(true)}
                />
                <PageSkeleton />

                {fullBleed ? (
                    <div className="flex flex-1 min-h-0">{children}</div>
                ) : (
                    <main className="mx-auto w-full max-w-6xl flex-1 px-4 py-6 sm:px-6">{children}</main>
                )}

                <QuickSearchModal
                    open={searchOpen}
                    onOpenChange={setSearchOpen}
                    onOpenCreate={() => setCreateOpen(true)}
                    onOpenShortcuts={() => setShortcutsOpen(true)}
                />
                <GlobalCreateModal open={createOpen} onOpenChange={setCreateOpen} />
                <KeyboardShortcutsModal open={shortcutsOpen} onOpenChange={setShortcutsOpen} />
                <Toaster position="bottom-right" richColors closeButton />
            </div>
        </TooltipProvider>
    );
}
