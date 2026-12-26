import { useEffect, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssuePreview } from '@/components/issues/ProjectIssuePreview';
import { Skeleton } from '@/components/ui/skeleton';
import { WhiteboardCanvas } from '@/components/whiteboard/WhiteboardCanvas';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import { useWhiteboard } from '@/lib/whiteboard/useWhiteboard';
import type { Project } from '@/types/org';
import type { WhiteboardIssue, WhiteboardPayload } from '@/types/whiteboard';

interface Props {
    pageId: number;
    editable: boolean;
    title: string;
    /** The bars of the page, which float on the board. */
    header: React.ReactNode;
    /** The project of the page's space, whose layout already shows issues beside the page. */
    project: Project | null;
    onSaved: (payload: WhiteboardPayload) => void;
}

/** The whiteboard of a docs page: the same board as in a project, kept with the page. */
export function DocsWhiteboard(props: Props) {
    const { t } = useTranslation();
    const { pageId } = props;
    const [payload, setPayload] = useState<WhiteboardPayload | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);

    useEffect(() => {
        let active = true;
        void apiRequest<WhiteboardPayload>(`/docs/${pageId}/whiteboard`).then((res) => {
            if (!active) return;
            setPayload(res.ok ? (res.data ?? null) : null);
            setError(res.ok && res.data ? null : (res.error ?? ''));
        });
        return () => {
            active = false;
        };
    }, [pageId, attempt]);

    if (payload) return <OpenBoard {...props} payload={payload} />;
    if (error !== null) {
        return (
            <WithoutBoard header={props.header}>
                <EmptyState
                    variant="board"
                    title={t('errors.serverErrorTitle')}
                    description={error}
                    actionLabel={t('docs.blocked.retry')}
                    onAction={() => setAttempt(attempt + 1)}
                />
            </WithoutBoard>
        );
    }
    return (
        <WithoutBoard header={props.header}>
            <Skeleton className="min-h-0 w-full flex-1 rounded-none" />
        </WithoutBoard>
    );
}

function WithoutBoard({ header, children }: { header: React.ReactNode; children: React.ReactNode }) {
    return (
        <div className="@container relative flex min-h-0 flex-1 flex-col">
            <div className="absolute inset-x-3 top-3 z-10 flex">{header}</div>
            {children}
        </div>
    );
}

function OpenBoard({
    pageId,
    editable,
    title,
    header,
    project,
    onSaved,
    payload,
}: Props & { payload: WhiteboardPayload }) {
    const endpoint = `/docs/${pageId}/whiteboard`;
    const board = useWhiteboard(payload, editable, endpoint, onSaved);
    const [projects, setProjects] = useState<Project[]>([]);
    const [opened, setOpened] = useState<WhiteboardIssue | null>(null);

    useEffect(() => {
        if (!editable) return;
        let active = true;
        void apiRequest<{ projects: Project[] }>('/issues/create-meta').then((res) => {
            if (active && res.ok && res.data) setProjects(res.data.projects);
        });
        return () => {
            active = false;
        };
    }, [editable]);

    return (
        <div className="relative flex min-h-0 flex-1 flex-col" data-testid="docs-whiteboard">
            <WhiteboardCanvas
                boardKey={endpoint}
                title={title}
                address={window.location.pathname}
                header={header}
                wideHeader
                projectId={project?.id ?? null}
                issueProjects={projects}
                board={board}
                editable={editable}
                onOpenIssue={project ? undefined : setOpened}
            />
            {opened && (
                <IssuePreview
                    key={opened.id}
                    projectId={opened.project_id}
                    issueId={opened.id}
                    fullUrl={`/browse/${opened.key}`}
                    mode="modal"
                    onClose={() => setOpened(null)}
                />
            )}
        </div>
    );
}
