export type IssuePreviewDrafts = Partial<Record<'summary' | 'storyPoints' | 'startDate' | 'dueDate', string>>;

export function reconcileIssueDrafts(drafts: IssuePreviewDrafts, saved: IssuePreviewDrafts): IssuePreviewDrafts {
    const next = { ...drafts };
    for (const key of ['summary', 'storyPoints', 'startDate', 'dueDate'] as const) {
        if (drafts[key] !== undefined && drafts[key] === saved[key]) delete next[key];
    }
    return Object.keys(next).length === Object.keys(drafts).length ? drafts : next;
}

export function setIssueFieldFailure<T>(failures: Partial<Record<string, T>>, field: string, failure?: T) {
    const next = { ...failures };
    if (failure === undefined) delete next[field];
    else next[field] = failure;
    return next;
}

export type IssueSelectionField = 'component_ids' | 'fix_version_ids';
export type IssueSelections = Partial<Record<IssueSelectionField, number[]>>;

export function toggleIssueSelection(pending: number[] | undefined, saved: number[], id: number) {
    const selected = pending ?? saved;
    return selected.includes(id) ? selected.filter((value) => value !== id) : [...selected, id];
}

export function isSelectionConfirmed(pending: number[], saved: { id: number }[]) {
    return pending.length === saved.length && saved.every(({ id }) => pending.includes(id));
}
