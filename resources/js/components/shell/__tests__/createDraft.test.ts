import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
    clearAllCreateDrafts,
    createDraftKey,
    readCreateDraft,
    saveCreateDraft,
    type UnsentIssue,
} from '../createDraft';

const blank: UnsentIssue = {
    projectId: '1',
    issueTypeId: '2',
    priorityId: '3',
    summary: '',
    descriptionJson: { type: 'doc', content: [{ type: 'paragraph' }] },
    assigneeId: 'unassigned',
    teamId: 'none',
    epicId: 'none',
    parentId: 'none',
    labelsText: '',
    storyPoints: '',
    originalEstimate: '',
    startDate: '',
    dueDate: '',
    securityLevelId: 'none',
    customFieldValues: {},
};

beforeEach(() => {
    const store: Record<string, string> = {};
    Object.defineProperties(store, {
        getItem: { value: (key: string) => store[key] ?? null },
        setItem: { value: (key: string, value: string) => void (store[key] = value) },
        removeItem: { value: (key: string) => void delete store[key] },
    });
    vi.stubGlobal('localStorage', store);
});
afterEach(() => vi.unstubAllGlobals());

describe('unsent issue drafts', () => {
    it('keeps each person and organization apart', () => {
        saveCreateDraft(createDraftKey(1, 1), { ...blank, summary: 'Sửa lỗi đăng nhập' });

        expect(readCreateDraft(createDraftKey(1, 1))?.summary).toBe('Sửa lỗi đăng nhập');
        expect(readCreateDraft(createDraftKey(1, 2))).toBeNull();
        expect(readCreateDraft(createDraftKey(2, 1))).toBeNull();
    });

    it('forgets the draft once everything typed is removed', () => {
        const key = createDraftKey(1, 1);
        saveCreateDraft(key, { ...blank, descriptionJson: { type: 'doc', content: [{ type: 'image' }] } });
        expect(readCreateDraft(key)).not.toBeNull();

        saveCreateDraft(key, blank);
        expect(readCreateDraft(key)).toBeNull();
    });

    it('clears only drafts at logout', () => {
        localStorage.setItem('compasify.theme', 'dark');
        saveCreateDraft(createDraftKey(1, 1), { ...blank, summary: 'A' });

        clearAllCreateDrafts();

        expect(readCreateDraft(createDraftKey(1, 1))).toBeNull();
        expect(localStorage.getItem('compasify.theme')).toBe('dark');
    });
});
