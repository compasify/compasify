import { Head } from '@inertiajs/react';
import { IssueDetailView } from '@/components/issues/IssueDetailView';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { AvailableTransitionDto } from '@/types/board';
import type {
    ActivityDto,
    AttachmentDto,
    ChecklistItemDto,
    CommentDto,
    IssueDetailDto,
    IssueLinkDto,
    IssueMetadata,
    IssuePermissions,
    IssueSummaryDto,
    IssueWebLinkDto,
    LinkedDocDto,
    WorklogDto,
} from '@/types/issue';
import type { IssueDevLinkDto } from '@/types/automation';
import type {
    ConfluenceInstanceDto,
    DevDeploymentDto,
    DevPipelineDto,
    GitLabRepoMappingDto,
    IssueConfluenceLinkDto,
} from '@/types/enterprise-integrations';
import type { DesignSummary } from '@/types/design';

export default function IssuesShow({
    issue,
    subtasks,
    epicChildren,
    comments,
    activities,
    attachments,
    links,
    webLinks = [],
    worklogs,
    watchers,
    voters,
    devLinks = [],
    confluenceLinks = [],
    confluenceInstances = [],
    gitlabMappings = [],
    devPipelines = [],
    devDeployments = [],
    isWatching,
    hasVoted,
    permissions,
    metadata,
    availableTransitions = [],
    linkedDocs = [],
    designs,
    checklistItems,
    aiEnabled = false,
    maxUploadBytes,
}: {
    issue: IssueDetailDto;
    subtasks: IssueSummaryDto[];
    epicChildren: IssueSummaryDto[];
    comments: CommentDto[];
    activities: ActivityDto[];
    attachments: AttachmentDto[];
    links: IssueLinkDto[];
    webLinks?: IssueWebLinkDto[];
    worklogs: WorklogDto[];
    watchers: UserSummary[];
    voters: UserSummary[];
    devLinks?: IssueDevLinkDto[];
    confluenceLinks?: IssueConfluenceLinkDto[];
    confluenceInstances?: ConfluenceInstanceDto[];
    gitlabMappings?: GitLabRepoMappingDto[];
    devPipelines?: DevPipelineDto[];
    devDeployments?: DevDeploymentDto[];
    isWatching: boolean;
    hasVoted: boolean;
    permissions: IssuePermissions;
    metadata: IssueMetadata;
    availableTransitions?: AvailableTransitionDto[];
    linkedDocs?: LinkedDocDto[];
    designs?: DesignSummary[];
    checklistItems?: ChecklistItemDto[];
    aiEnabled?: boolean;
    maxUploadBytes?: number;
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
                webLinks={webLinks}
                worklogs={worklogs}
                watchers={watchers}
                voters={voters}
                devLinks={devLinks}
                confluenceLinks={confluenceLinks}
                confluenceInstances={confluenceInstances}
                gitlabMappings={gitlabMappings}
                devPipelines={devPipelines}
                devDeployments={devDeployments}
                isWatching={isWatching}
                hasVoted={hasVoted}
                permissions={permissions}
                metadata={metadata}
                availableTransitions={availableTransitions}
                linkedDocs={linkedDocs}
                designs={designs}
                checklistItems={checklistItems}
                aiEnabled={aiEnabled}
                maxUploadBytes={maxUploadBytes}
            />
        </ProjectLayout>
    );
}
