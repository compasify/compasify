import { Head } from '@inertiajs/react';
import { IssueDetailView } from '@/components/issues/IssueDetailView';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { AvailableTransitionDto } from '@/types/board';
import type {
    ActivityDto,
    AttachmentDto,
    CommentDto,
    IssueDetailDto,
    IssueLinkDto,
    IssueMetadata,
    IssuePermissions,
    IssueSummaryDto,
    WorklogDto,
} from '@/types/issue';
import type { IssueDevLinkDto } from '@/types/m4';

export default function IssuesShow({
    issue,
    subtasks,
    epicChildren,
    comments,
    activities,
    attachments,
    links,
    worklogs,
    watchers,
    voters,
    devLinks = [],
    isWatching,
    hasVoted,
    permissions,
    metadata,
    availableTransitions = [],
}: {
    issue: IssueDetailDto;
    subtasks: IssueSummaryDto[];
    epicChildren: IssueSummaryDto[];
    comments: CommentDto[];
    activities: ActivityDto[];
    attachments: AttachmentDto[];
    links: IssueLinkDto[];
    worklogs: WorklogDto[];
    watchers: UserSummary[];
    voters: UserSummary[];
    devLinks?: IssueDevLinkDto[];
    isWatching: boolean;
    hasVoted: boolean;
    permissions: IssuePermissions;
    metadata: IssueMetadata;
    availableTransitions?: AvailableTransitionDto[];
}) {
    return (
        <ProjectLayout project={issue.project}>
            <Head title={`${issue.key} · ${issue.summary}`} />
            <IssueDetailView
                key={issue.id}
                issue={issue}
                subtasks={subtasks}
                epicChildren={epicChildren}
                comments={comments}
                activities={activities}
                attachments={attachments}
                links={links}
                worklogs={worklogs}
                watchers={watchers}
                voters={voters}
                devLinks={devLinks}
                isWatching={isWatching}
                hasVoted={hasVoted}
                permissions={permissions}
                metadata={metadata}
                availableTransitions={availableTransitions}
            />
        </ProjectLayout>
    );
}
