import { Minimize2 } from 'lucide-react';
import { createContext, type ReactNode, useCallback, useContext, useEffect, useRef, useState } from 'react';
import { ProjectSidebar } from '@/components/shell/ProjectSidebar';
import { ProjectTabs } from '@/components/shell/ProjectTabs';
import { getProjectBackdropStyle } from '@/components/shell/projectViews';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { Project } from '@/types/org';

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
    tabs = false,
    activeTab,
    children,
}: {
    project: Project;
    wide?: boolean;
    tabs?: boolean;
    activeTab?: string;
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
            if (e.key === 'Escape' && !document.fullscreenElement) {
                exitFullscreen();
            }
        };
        window.addEventListener('keydown', onKeyDown);
        return () => window.removeEventListener('keydown', onKeyDown);
    }, [isFullscreen, exitFullscreen]);

    const backdropStyle = getProjectBackdropStyle(project.background);

    return (
        <ProjectFullscreenContext.Provider value={{ isFullscreen, toggleFullscreen, exitFullscreen }}>
            <AppShell fullBleed>
                {!isFullscreen && <ProjectSidebar project={project} />}
                <div
                    data-project-fullscreen={isFullscreen ? 'true' : 'false'}
                    data-project-background={project.background || undefined}
                    className={
                        isFullscreen
                            ? 'fixed inset-0 z-50 flex min-w-0 flex-1 flex-col bg-[var(--bg-canvas)]'
                            : 'flex min-w-0 flex-1 flex-col'
                    }
                >
                    <main
                        style={backdropStyle}
                        className="relative min-w-0 flex-1 overflow-y-auto px-4 py-5 sm:px-6 sm:py-6"
                    >
                        {isFullscreen && !tabs && (
                            <div className="mb-3 flex justify-end">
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
                        <div className={wide ? 'mx-auto max-w-full' : 'mx-auto max-w-5xl'}>
                            {tabs && <ProjectTabs project={project} activeTab={activeTab} />}
                            {children}
                        </div>
                    </main>
                </div>
            </AppShell>
        </ProjectFullscreenContext.Provider>
    );
}
