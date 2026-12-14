import { expect, it } from 'vite-plus/test';
import {
    isSelectionConfirmed,
    reconcileIssueDrafts,
    setIssueFieldFailure,
    toggleIssueSelection,
} from '../issuePreviewDrafts';

it('clears only acknowledged drafts when another field refreshes the preview', () => {
    const drafts = { summary: 'Unsaved text', storyPoints: '8', dueDate: '' };
    const afterDateSave = reconcileIssueDrafts(drafts, { summary: 'Server summary', storyPoints: '3', dueDate: '' });
    expect(afterDateSave).toEqual({ summary: 'Unsaved text', storyPoints: '8' });
    expect(reconcileIssueDrafts(afterDateSave, { summary: 'Server summary', storyPoints: '8', dueDate: '' })).toEqual({
        summary: 'Unsaved text',
    });
});

it('composes consecutive multi-select clicks while the preview still has the old list', () => {
    const saved = [10];
    const first = toggleIssueSelection(undefined, saved, 20);
    const second = toggleIssueSelection(first, saved, 30);
    const third = toggleIssueSelection(second, saved, 10);
    expect(second).toEqual([10, 20, 30]);
    expect(third).toEqual([20, 30]);
    expect(isSelectionConfirmed(third, [{ id: 10 }, { id: 20 }])).toBe(false);
    expect(isSelectionConfirmed(third, [{ id: 30 }, { id: 20 }])).toBe(true);
});

it('can retry or discard one failed field without clearing another failure', () => {
    const summary = { value: '', message: 'Summary required' };
    const date = { value: '2026-12-24', message: 'Date rejected' };
    const failures = setIssueFieldFailure(setIssueFieldFailure({}, 'summary', summary), 'due_date', date);
    expect(setIssueFieldFailure(failures, 'priority_id')).toEqual({ summary, due_date: date });
    expect(setIssueFieldFailure(failures, 'due_date')).toEqual({ summary });
});
