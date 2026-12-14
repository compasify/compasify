import { beforeEach, expect, it, vi } from 'vite-plus/test';
import { request } from '../sync';
import { activeGrants, afterPreview, grantKey, loadGrants, selectedGrant } from '../syncApps';

vi.mock('../sync', () => ({ request: vi.fn() }));
const api = vi.mocked(request);
const grant = { provider: 'trello', installation: 8, project_id: 9, generation: '55' };
beforeEach(() => {
    api.mockReset();
});

it('opens with one authorization read, never profile discovery', async () => {
    api.mockResolvedValue({ sources: [] });
    const options = await loadGrants();
    expect(options).toEqual([]);
    expect(selectedGrant(options, 'jira')).toBe('sample');
    expect(api.mock.calls).toEqual([['sources']]);
});

it('never enables sibling catalog sources or accepts invented destination scopes', () => {
    const options = activeGrants([
        grant,
        { ...grant, provider: 'sample' },
        { ...grant, provider: 'fake' },
        { ...grant, provider: 'jira', project_id: -1 },
        { ...grant, provider: 'redmine', installation: 2 ** 53 },
    ]);
    expect(options).toEqual([grant]);
    expect(selectedGrant(options, 'trello')).toBe('trello');
    expect(selectedGrant(options, 'plane')).toBe('sample');
    expect(selectedGrant(options, 'asana')).toBe('sample');
    expect(api).not.toHaveBeenCalled();
});

it('drops revoked selection; invalidates the mounted preview on ABA, target and installation changes', () => {
    const key = grantKey([grant], 'trello');
    for (const patch of [{ generation: '56' }, { project_id: 11 }, { installation: 19 }]) {
        expect(grantKey([{ ...grant, ...patch }], 'trello')).not.toBe(key);
    }
    expect(selectedGrant([], 'trello')).toBe('sample');
    expect(activeGrants(null)).toEqual([]);
    expect(api).not.toHaveBeenCalled();
});

it('does not retry a failed bootstrap or open a provider as fallback', async () => {
    api.mockRejectedValue(403);
    await expect(loadGrants()).rejects.toBe(403);
    expect(api.mock.calls).toEqual([['sources']]);
});

it('consumes a successful relink once and keeps preview identity without changing other profiles', () => {
    const profile = { alias: 'pilot', relink: true };
    const other = { alias: 'another', relink: true };
    const next = afterPreview([profile, other], { profile, seal: 'verified' });
    expect(next.profiles[0]).toBe(next.review.profile);
    expect(next.review.profile.relink).toBe(false);
    expect(next.review.seal).toBe('verified');
    expect(next.profiles[1]).toBe(other);
    expect(profile.relink).toBe(true);
    expect(afterPreview(next.profiles, next.review).review).toBe(next.review);
});
