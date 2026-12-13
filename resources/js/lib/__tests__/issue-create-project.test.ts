import { expect, it } from 'vite-plus/test';
import { resolveIssueCreateProject } from '../issue-create-project';

it('does not carry a locked draft into another project when the original project is missing', () => {
    const projects = [{ id: 20 }, { id: 21 }];
    expect(resolveIssueCreateProject(projects, '20', '10')).toBe('');
    expect(resolveIssueCreateProject(projects, '20', '21')).toBe('21');
    expect(resolveIssueCreateProject(projects, '20', '')).toBe('');
});

it('keeps the existing project fallback for an unlocked global create', () => {
    expect(resolveIssueCreateProject([{ id: 20 }], '10', null)).toBe('20');
});
