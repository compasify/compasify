import { Minimize2 } from 'lucide-react';
import { createContext, type ReactNode, useCallback, useContext, useEffect, useRef, useState } from 'react';
import { ProjectIssuePreview } from '@/components/issues/ProjectIssuePreview';
import { ProjectTabs } from '@/components/shell/ProjectTabs';
import { getProjectBackdropStyle } from '@/components/shell/projectViews';
import { SharedFilterProvider } from '@/hooks/useSharedFilters';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { Project } from '@/types/org';
import type { CalendarViewMode } from '@/types/views';

interface ProjectFullscreenContextValue {
    isFullscreen: boolean;
    toggleFullscreen: () => void;
    exitFullscreen: () => void;
}

const ProjectFullscreenContext = createContext<ProjectFullscreenContextValue>({
    isFullscreen: false,
    toggleFullscreen: () => {},
    exitFullscreen: () => {},
});

export function useProjectFullscreen(): ProjectFullscreenContextValue {
    return useContext(ProjectFullscreenContext);
}

export function ProjectLayout({
    project,
    wide = false,
    fitViewport = false,
    flush = false,
    tabs = false,
    activeTab,
    calendarViewMode,
    children,
}: {
    project: Project;
    wide?: boolean;
    fitViewport?: boolean;
    flush?: boolean;
    tabs?: boolean;
    activeTab?: string;
    calendarViewMode?: CalendarViewMode;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    const [isFullscreen, setIsFullscreen] = useState(false);
    const nativeEnteredRef = useRef(false);

    const exitFullscreen = useCallback(() => {
        setIsFullscreen(false);
        nativeEnteredRef.current = false;
        if (typeof document !== 'undefined' && document.fullscreenElement) {
            void document.exitFullscreen?.().catch(() => {});
        }
    }, []);

    const enterFullscreen = useCallback(() => {
        setIsFullscreen(true);
        if (typeof document !== 'undefined' && document.documentElement.requestFullscreen) {
            void document.documentElement
                .requestFullscreen()
                .then(() => {
                    nativeEnteredRef.current = true;
                })
                .catch(() => {
                    nativeEnteredRef.current = false;
                });
        }
    }, []);

    const toggleFullscreen = useCallback(() => {
        if (isFullscreen) {
            exitFullscreen();
        } else {
            enterFullscreen();
        }
    }, [isFullscreen, enterFullscreen, exitFullscreen]);

    useEffect(() => {
        if (typeof document === 'undefined') return;
        const onFullscreenChange = () => {
            if (document.fullscreenElement) {
                nativeEnteredRef.current = true;
                setIsFullscreen(true);
            } else if (nativeEnteredRef.current) {
                nativeEnteredRef.current = false;
                setIsFullscreen(false);
            }
        };
        document.addEventListener('fullscreenchange', onFullscreenChange);
        return () => document.removeEventListener('fullscreenchange', onFullscreenChange);
    }, []);

    useEffect(() => {
        if (!isFullscreen || typeof window === 'undefined') return;
        const onKeyDown = (e: KeyboardEvent) => {
            if (e.key === 'Escape' && !e.defaultPrevented && !document.fullscreenElement) {
                exitFullscreen();
            }
        };
        window.addEventListener('keydown', onKeyDown);
        return () => window.removeEventListener('keydown', onKeyDown);
    }, [isFullscreen, exitFullscreen]);

    const backdropStyle = getProjectBackdropStyle(project.background, project.id);

    return (
        <ProjectFullscreenContext.Provider value={{ isFullscreen, toggleFullscreen, exitFullscreen }}>
            <SharedFilterProvider key={project.id}>
                <AppShell fullBleed="viewport" sidebarProject={isFullscreen ? null : project}>
                    <div
                        data-project-fullscreen={isFullscreen ? 'true' : 'false'}
                        data-project-background={project.background || undefined}
                        className={
                            isFullscreen
                                ? 'fixed inset-0 z-50 flex min-h-0 min-w-0 flex-1 flex-col bg-[var(--bg-canvas)]'
                                : 'flex min-h-0 min-w-0 flex-1 flex-col'
                        }
                    >
                        <main style={backdropStyle} className="relative flex min-h-0 min-w-0 flex-1 flex-col">
                            {tabs && (
                                <ProjectTabs
                                    project={project}
                                    activeTab={activeTab}
                                    calendarViewMode={calendarViewMode}
                                />
                            )}
                            {isFullscreen && !tabs && (
                                <div className="flex justify-end px-4 pt-5 sm:px-6 sm:pt-6">
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        onClick={exitFullscreen}
                                        data-testid="project-fullscreen-btn"
                                        className="gap-1.5"
                                    >
                                        <Minimize2 className="h-3.5 w-3.5" />
                                        <span>{t('projects.fullscreen.exit')}</span>
                                    </Button>
                                </div>
                            )}
                            <div
                                scroll-region=""
                                className={
                                    flush
                                        ? `relative min-h-0 flex-1 ${
                                              fitViewport ? 'flex flex-col overflow-hidden' : 'overflow-auto'
                                          }`
                                        : `relative min-h-0 flex-1 px-4 sm:px-6 ${
                                              fitViewport
                                                  ? 'flex flex-col overflow-hidden pb-3 sm:pb-4'
                                                  : 'overflow-auto pb-5 sm:pb-6'
                                          } ${tabs ? 'pt-3 sm:pt-4' : 'pt-5 sm:pt-6'}`
                                }
                            >
                                {flush ? (
                                    children
                                ) : activeTab &&
                                  [
                                      'issues',
                                      'calendar',
                                      'summary',
                                      'timeline',
                                      'development',
                                      'deployments',
                                      'attachments',
                                      'confluence',
                                      'whiteboard',
                                  ].includes(activeTab) ? (
                                    <ProjectIssuePreview
                                        key={project.id}
                                        projectId={project.id}
                                        className={fitViewport ? 'flex min-h-0 w-full flex-1 flex-col' : undefined}
                                    >
                                        {children}
                                    </ProjectIssuePreview>
                                ) : (
                                    <div
                                        className={`${tabs || wide ? 'w-full' : 'mx-auto max-w-5xl'} ${fitViewport ? 'flex min-h-0 flex-1 flex-col' : ''}`}
                                    >
                                        {children}
                                    </div>
                                )}
                            </div>
                        </main>
                    </div>
                </AppShell>
            </SharedFilterProvider>
        </ProjectFullscreenContext.Provider>
    );
}
