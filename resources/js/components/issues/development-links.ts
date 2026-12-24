import { slugify } from '@/lib/utils';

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

export function issueUrl(issueKey: string): string {
    return `${window.location.origin}/browse/${issueKey}`;
}

export function suggestedBranchName(issueKey: string, summary: string, isBug = false): string {
    const words = slugify(summary, 50);
    return `${isBug ? 'fix' : 'feat'}/${issueKey.toLowerCase()}${words ? `-${words}` : ''}`;
}

/** The key comes first without `#`, because Git treats a line that starts with `#` as a comment in its editor. */
export function commitMessage(issueKey: string, summary: string): string {
    return `${issueKey}: ${summary.trim()}`.trim();
}
