import type { IssueTypeDto } from '@/types/issue';
import type { Project } from '@/types/org';

/** Issue types a project accepts; projects without an explicit list accept every organization type. */
export function issueTypesForProject(
    projects: Pick<Project, 'id' | 'issue_type_ids'>[],
    issueTypes: IssueTypeDto[],
    projectId: string | number,
): IssueTypeDto[] {
    const allowed = projects.find((p) => String(p.id) === String(projectId))?.issue_type_ids;
    if (!allowed || allowed.length === 0) return issueTypes;
    return issueTypes.filter((it) => allowed.includes(it.id));
}

export function defaultIssueType(issueTypes: IssueTypeDto[]): IssueTypeDto | undefined {
    return (
        issueTypes.find((it) => it.slug === 'task') ??
        issueTypes.find((it) => !it.is_subtask && it.hierarchy_level === 1) ??
        issueTypes.find((it) => !it.is_subtask)
    );
}
