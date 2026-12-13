import { expect, it } from 'vite-plus/test';
import { addProjectTree, redmineProtocol } from '../redmine';

it('distinguishes plaintext origins and rejects credentials, query keys and non-HTTP schemes', () => {
    expect(redmineProtocol('HTTP://redmine.example:8080/subpath')).toBe('http:');
    expect(redmineProtocol('https://redmine.example/')).toBe('https:');
    for (const value of ['https://a:b@redmine.example', 'https://example.org?key=dummy', 'file:///tmp', 'invalid']) {
        expect(redmineProtocol(value)).toBeNull();
    }
});

it('adds a snapshot subtree once without losing existing choices or following cycles forever', () => {
    const projects = [
        { id: 4, parent_id: 3, name: 'Grandchild' },
        { id: 3, parent_id: 2, name: 'Child' },
        { id: 2, parent_id: 4, name: 'Root' },
        { id: 5, parent_id: null, name: 'Other' },
        { id: 6, parent_id: 5, name: 'Not selected' },
    ];
    const original = [2, 5];
    const result = addProjectTree(projects, original, 2);
    expect(result).toEqual([2, 5, 3, 4]);
    expect(addProjectTree(projects, result, 3)).toEqual(result);
    expect(original).toEqual([2, 5]);
});
