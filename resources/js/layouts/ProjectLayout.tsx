import type { ReactNode } from 'react';
import { ProjectSidebar } from '@/components/shell/ProjectSidebar';
import { ProjectTabs } from '@/components/shell/ProjectTabs';
import { AppShell } from '@/layouts/AppShell';
import type { Project } from '@/types/org';

export function ProjectLayout({
    project,
    wide = false,
    tabs = false,
    children,
}: {
    project: Project;
    wide?: boolean;
    tabs?: boolean;
    children: ReactNode;
}) {
    return (
        <AppShell fullBleed>
            <ProjectSidebar project={project} />
            <main className="min-w-0 flex-1 overflow-y-auto px-4 py-5 sm:px-6 sm:py-6">
                <div className={wide ? 'mx-auto max-w-full' : 'mx-auto max-w-5xl'}>
                    {tabs && <ProjectTabs project={project} />}
                    {children}
                </div>
            </main>
        </AppShell>
    );
}
