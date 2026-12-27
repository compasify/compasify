import { usePage } from '@inertiajs/react';
import { lazy, type ReactNode, Suspense, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { PageSkeleton } from '@/components/shell/PageSkeleton';
import { ChatListener } from '@/components/chat/ChatListener';
import { AppNavigation } from '@/components/shell/AppNavigation';
import { SystemAnnouncementBanner } from '@/components/shell/SystemAnnouncementBanner';
import { TopNav } from '@/components/shell/TopNav';
import { Toaster } from '@/components/ui/sonner';
import { TooltipProvider } from '@/components/ui/tooltip';
import { useDensity } from '@/hooks/useDensity';
import { useJiraShortcuts } from '@/hooks/useJiraShortcuts';
import { useTheme } from '@/hooks/useTheme';
import { useTranslation } from '@/i18n';
import { serverMessage } from '@/i18n/server-messages';
import { flushOfflineQueue } from '@/lib/offlineQueue';
import type { SharedPageProps } from '@/types/auth';
import type { Project } from '@/types/org';

const GlobalCreateModal = lazy(() =>
    import('@/components/shell/GlobalCreateModal').then((m) => ({ default: m.GlobalCreateModal })),
);
const QuickSearchModal = lazy(() =>
    import('@/components/shell/QuickSearchModal').then((m) => ({ default: m.QuickSearchModal })),
);
const KeyboardShortcutsModal = lazy(() =>
    import('@/components/shell/KeyboardShortcutsModal').then((m) => ({ default: m.KeyboardShortcutsModal })),
);

export interface IssueCreateDraft {
    projectId?: number;
    lockProject?: boolean;
    issue_type_id?: number;
    summary?: string;
    description_json?: Record<string, unknown>;
    sprint_id?: number | null;
    status_id?: number;
    epic_id?: number | null;
    epic_option?: { id: number; key: string; summary: string };
    parent_id?: number | null;
    parent_option?: { id: number; key: string; summary: string };
    start_date?: string | null;
    due_date?: string | null;
    priority_id?: number | null;
    assignee_id?: number | null;
    fix_version_ids?: number[];
    redirect_back?: boolean;
    onCreated?: (issueId: number | null) => void;
}

export function openIssueCreate(draft: IssueCreateDraft) {
    window.dispatchEvent(new CustomEvent('compasify:create-issue', { detail: draft }));
}

export function AppShell({
    children,
    fullBleed = false,
    hideSidebar = false,
    sidebarProject,
}: {
    children: ReactNode;
    fullBleed?: boolean | 'viewport';
    hideSidebar?: boolean;
    sidebarProject?: Project | null;
}) {
    useTheme();
    useDensity();
    const { t, locale } = useTranslation();
    const page = usePage<SharedPageProps>();
    const flashToast = typeof page.flash?.toast === 'string' ? page.flash.toast : null;
    const status = typeof page.props.status === 'string' ? page.props.status : null;

    const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
    useEffect(() => {
        try {
            setSidebarCollapsed(localStorage.getItem('compasify.sidebar.hidden') === 'true');
        } catch {
            // Storage may be disabled in private browsing.
        }
    }, []);
    const [searchOpen, setSearchOpen] = useState(false);
    const [createDraft, setCreateDraft] = useState<IssueCreateDraft>();
    const openCreate = () => setCreateDraft((current) => current ?? { projectId: sidebarProject?.id });
    const [shortcutsOpen, setShortcutsOpen] = useState(false);

    useEffect(() => {
        function showCreate(event: Event) {
            const draft = (event as CustomEvent<IssueCreateDraft>).detail;
            setCreateDraft((current) => current ?? draft);
        }
        window.addEventListener('compasify:create-issue', showCreate);
        return () => window.removeEventListener('compasify:create-issue', showCreate);
    }, []);

    useEffect(() => {
        if (flashToast) {
            toast.success(serverMessage(flashToast, locale));
        }
    }, [flashToast, locale]);

    useEffect(() => {
        if (status && status !== flashToast) {
            toast.info(serverMessage(status, locale));
        }
    }, [status, flashToast, locale]);

    useEffect(() => {
        const syncOffline = () => {
            void flushOfflineQueue()
                .then((count) => {
                    if (count > 0) {
                        toast.success(t('workspaceNav.offlineSynced', { count }));
                    }
                })
                .catch(() => {
                    // Keep queued items for the next reconnect event.
                });
        };
        syncOffline();
        window.addEventListener('online', syncOffline);
        return () => window.removeEventListener('online', syncOffline);
    }, [t]);

    useJiraShortcuts({
        onOpenCommandPalette: () => setSearchOpen(true),
        onOpenCreate: openCreate,
        onOpenShortcuts: () => setShortcutsOpen(true),
    });

    return (
        <TooltipProvider>
            <div
                className={`flex flex-col bg-[var(--bg-canvas)] text-[var(--text-primary)] ${fullBleed === 'viewport' ? 'h-dvh overflow-hidden' : 'min-h-screen'}`}
            >
                <ChatListener />
                <SystemAnnouncementBanner />
                <TopNav
                    project={sidebarProject}
                    sidebarCollapsed={hideSidebar ? undefined : sidebarCollapsed}
                    onToggleSidebar={
                        hideSidebar
                            ? undefined
                            : () => {
                                  setSidebarCollapsed(!sidebarCollapsed);
                                  try {
                                      localStorage.setItem('compasify.sidebar.hidden', String(!sidebarCollapsed));
                                  } catch {
                                      // The toggle still works without persistence.
                                  }
                              }
                    }
                    onOpenSearch={() => setSearchOpen(true)}
                    onOpenCreate={openCreate}
                    onOpenShortcuts={() => setShortcutsOpen(true)}
                />
                <PageSkeleton />

                <div className="flex flex-1 min-h-0">
                    {!hideSidebar && (
                        <aside
                            id="project-sidebar"
                            data-testid="project-sidebar"
                            data-print-hidden
                            className={`sticky top-14 h-[calc(100dvh-3.5rem)] w-60 shrink-0 overflow-y-auto border-r border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 hidden ${sidebarCollapsed ? '' : 'md:block'} max-[1439px]:in-data-[docs-pane=open]:hidden!`}
                        >
                            <AppNavigation project={sidebarProject} />
                        </aside>
                    )}
                    {fullBleed ? (
                        children
                    ) : (
                        <main className="mx-auto min-w-0 w-full max-w-6xl flex-1 px-4 py-6 sm:px-6">{children}</main>
                    )}
                </div>

                {searchOpen && (
                    <Suspense fallback={null}>
                        <QuickSearchModal
                            open={searchOpen}
                            onOpenChange={setSearchOpen}
                            onOpenCreate={openCreate}
                            onOpenShortcuts={() => setShortcutsOpen(true)}
                        />
                    </Suspense>
                )}
                {createDraft && (
                    <Suspense fallback={null}>
                        <GlobalCreateModal
                            open
                            draft={createDraft}
                            onOpenChange={(open) => {
                                if (!open) setCreateDraft((current) => (current === createDraft ? undefined : current));
                            }}
                        />
                    </Suspense>
                )}
                {shortcutsOpen && (
                    <Suspense fallback={null}>
                        <KeyboardShortcutsModal open={shortcutsOpen} onOpenChange={setShortcutsOpen} />
                    </Suspense>
                )}
                <Toaster position="bottom-right" richColors closeButton />
            </div>
        </TooltipProvider>
    );
}
