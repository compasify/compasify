import type { ReactNode } from 'react';
import { ProjectSidebar } from '@/components/shell/ProjectSidebar';
import { AppShell } from '@/layouts/AppShell';
import type { Project } from '@/types/org';

export function ProjectLayout({
    project,
    wide = false,
    children,
}: {
    project: Project;
    wide?: boolean;
    children: ReactNode;
}) {
    return (
        <AppShell fullBleed>
            <ProjectSidebar project={project} />
            <main className="flex-1 overflow-y-auto px-6 py-6">
                <div className={wide ? 'mx-auto max-w-full' : 'mx-auto max-w-5xl'}>{children}</div>
            </main>
        </AppShell>
    );
}
