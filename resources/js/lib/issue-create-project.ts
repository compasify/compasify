export function resolveIssueCreateProject(
    projects: readonly { id: number }[],
    currentProjectId: string,
    lockedProjectId: string | null,
): string {
    const requested = lockedProjectId ?? currentProjectId;
    if (projects.some((project) => String(project.id) === requested)) return requested;
    return lockedProjectId === null ? String(projects[0]?.id ?? '') : '';
}
