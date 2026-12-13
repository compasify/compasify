export function developmentUrl(projectId: number, view: 'development' | 'deployments', issueKey?: string) {
    const path = `/projects/${projectId}/${view}`;
    return issueKey ? `${path}?issue=${encodeURIComponent(issueKey)}` : path;
}

export function externalDevelopmentUrl(raw: string | null | undefined): string | undefined {
    const url = raw?.trim();
    if (!url || (!url.toLowerCase().startsWith('https://') && !url.toLowerCase().startsWith('http://'))) return;
    try {
        return new URL(url).href;
    } catch {
        return undefined;
    }
}
