const KEY_PREFIX = 'compasify.issue-draft.';

/** What someone typed into the create dialog but has not submitted. */
export interface UnsentIssue {
    projectId: string;
    issueTypeId: string;
    priorityId: string;
    summary: string;
    descriptionJson: Record<string, unknown> | null;
    assigneeId: string;
    teamId: string;
    epicId: string;
    parentId: string;
    labelsText: string;
    storyPoints: string;
    originalEstimate: string;
    startDate: string;
    dueDate: string;
    securityLevelId: string;
    customFieldValues: Record<string, unknown>;
}

export function createDraftKey(userId: number, organizationId: number): string {
    return `${KEY_PREFIX}${userId}.${organizationId}`;
}

function hasDescription(node: unknown): boolean {
    if (!node || typeof node !== 'object') return false;
    const { type, text, content } = node as { type?: string; text?: string; content?: unknown[] };
    if (text?.trim()) return true;
    if (Array.isArray(content)) return content.some(hasDescription);
    return type !== undefined && !['doc', 'paragraph', 'text', 'hardBreak'].includes(type);
}

/** Choosing a project, type or person takes a click; only typed content is worth keeping. */
export function isWorthKeeping(issue: UnsentIssue): boolean {
    return (
        [issue.summary, issue.labelsText, issue.storyPoints, issue.originalEstimate].some((text) => text.trim()) ||
        hasDescription(issue.descriptionJson) ||
        Object.values(issue.customFieldValues).some((value) => value !== null && value !== undefined && value !== '')
    );
}

export function readCreateDraft(key: string): UnsentIssue | null {
    try {
        const saved = JSON.parse(localStorage.getItem(key) ?? 'null') as UnsentIssue | null;
        return saved && typeof saved.summary === 'string' && typeof saved.customFieldValues === 'object' ? saved : null;
    } catch {
        return null;
    }
}

export function saveCreateDraft(key: string, issue: UnsentIssue): void {
    try {
        if (isWorthKeeping(issue)) localStorage.setItem(key, JSON.stringify(issue));
        else localStorage.removeItem(key);
    } catch {
        // Storage may be full or disabled; the open dialog still holds the text.
    }
}

export function clearCreateDraft(key: string): void {
    try {
        localStorage.removeItem(key);
    } catch {
        // Nothing was stored.
    }
}

/** Removes every unsent issue on this device, for logout. */
export function clearAllCreateDrafts(): void {
    try {
        for (const key of Object.keys(localStorage)) {
            if (key.startsWith(KEY_PREFIX)) localStorage.removeItem(key);
        }
    } catch {
        // Storage is disabled, so nothing was kept.
    }
}
