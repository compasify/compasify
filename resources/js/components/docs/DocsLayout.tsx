import type { ReactNode } from 'react';
import { ProjectSidebar } from '@/components/shell/ProjectSidebar';
import { AppShell } from '@/layouts/AppShell';
import type { DocsSpace, PageTreeItem } from '@/types/docs';
import type { Project } from '@/types/org';
import { PageTreeSidebar } from './PageTreeSidebar';

export function DocsLayout({
    space,
    project,
    tree,
    activePageId = null,
    canCreate,
    onCreatePage,
    children,
}: {
    space: DocsSpace;
    project?: Project | null;
    tree: PageTreeItem[];
    activePageId?: number | null;
    canCreate: boolean;
    onCreatePage: (parentId: number | null) => void;
    children: ReactNode;
}) {
    const sidebarProject =
        project ?? (space.scope === 'project' && space.project ? (space.project as unknown as Project) : null);

    return (
        <AppShell fullBleed>
            {sidebarProject && (
                <div className="flex shrink-0" data-print-hidden>
                    <ProjectSidebar project={sidebarProject} />
                </div>
            )}
            <PageTreeSidebar
                space={space}
                tree={tree}
                activePageId={activePageId}
                canCreate={canCreate}
                onCreatePage={onCreatePage}
            />
            <div className="flex min-w-0 flex-1">{children}</div>
        </AppShell>
    );
}
