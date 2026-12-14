import { renderToStaticMarkup } from 'react-dom/server';
import { beforeEach, expect, it, vi } from 'vite-plus/test';
import { ReportPanel, ReviewPanel } from '@/pages/Admin/JiraSetup';
import { applySync, canApply, kinds, listProfiles, previewSync, type Profile, variants } from '../catalogSync';
import { request } from '../sync';

vi.mock('../sync', () => ({ request: vi.fn() }));
vi.mock('@inertiajs/react', () => ({ usePage: () => ({ props: { locale: 'vi' } }) }));

const api = vi.mocked(request);
const profile: Profile = {
    alias: 'team-1',
    variant: 'cloud',
    project_id: 17,
    target_project_id: 23,
    incremental: true,
    binding: 'a'.repeat(64),
};
const relink = { job_id: 61, source_id: '9007199254740993', issue_id: 47 };
const preview = {
    seal: 'b'.repeat(64),
    coverage: 'project_visible_metadata',
    total: 3,
    create: 1,
    update: 2,
    unchanged: 0,
    conflict: 0,
    error: 0,
    incremental: true,
    relinks: [relink],
};
const empty = {
    expected: 0,
    actual: 0,
    matched: 0,
    missing: 0,
    extra: 0,
    mismatched: 0,
    duplicate_expected: 0,
    duplicate_actual: 0,
};
const by_kind = Object.fromEntries(
    kinds.map((kind) => {
        const n = ['project', 'issue', 'issue_key'].includes(kind) ? 1 : 0;
        return [kind, { ...empty, expected: n, actual: n, matched: n }];
    }),
);
const result = {
    coverage: 'project_visible_metadata',
    by_kind,
    write: false,
    run_id: 7,
    expected: 3,
    matched: 3,
    missing: 0,
    extra: 0,
    duplicates: 0,
    incremental: true,
};

beforeEach(() => {
    api.mockReset();
});

it('lists only configured profile fields and never calls a provider on discovery', async () => {
    const profiles = variants.map((variant, index) => ({ ...profile, alias: `team-${index}`, variant }));
    api.mockResolvedValueOnce({ sources: profiles.map((source) => ({ ...source, secret: 'omit' })) });
    expect(await listProfiles()).toEqual(profiles);
    expect(api).toHaveBeenCalledTimes(1);
    expect(api).toHaveBeenCalledWith('jira');
});

it('rejects unsafe aliases, rounded IDs, duplicate aliases, unsupported editions and invalid bindings', async () => {
    for (const entry of [
        { ...profile, alias: '../other' },
        { ...profile, variant: 'unknown' },
        { ...profile, target_project_id: Number(relink.source_id) },
        { ...profile, binding: 'invalid' },
        { ...profile, incremental: 'false' },
    ]) {
        api.mockResolvedValueOnce({ sources: [entry] });
        await expect(listProfiles()).rejects.toThrow();
    }
    api.mockResolvedValueOnce({ sources: [profile, { ...profile, project_id: 1 }] });
    await expect(listProfiles()).rejects.toThrow();
});

it('does not request incremental reads before the first successful import', async () => {
    const initial = { ...profile, incremental: false };
    await expect(previewSync(initial, true)).rejects.toThrow();
    expect(api).not.toHaveBeenCalled();
    api.mockResolvedValueOnce({ ...preview, incremental: false, relinks: [] });
    const review = await previewSync(initial, false);
    expect(api).toHaveBeenCalledWith('jira/team-1/preview', { binding: profile.binding, incremental: false });
    api.mockResolvedValueOnce({ ...result, incremental: false });
    await applySync(review, true);
    expect(api).toHaveBeenLastCalledWith('jira/team-1/apply', {
        incremental: false,
        binding: profile.binding,
        seal: preview.seal,
        confirm_relinks: false,
    });
});

it('blocks inconsistent previews, duplicate pairings and lossy legacy IDs', async () => {
    for (const invalid of [
        { seal: '' },
        { coverage: 'all' },
        { incremental: false },
        { total: 8 },
        { create: -1, update: 4 },
        { relinks: undefined },
        { relinks: [{ ...relink, source_id: Number(relink.source_id) }] },
        { relinks: [{ ...relink, issue_id: Number(relink.source_id) }] },
        { relinks: [relink, { ...relink, issue_id: 99 }] },
        { relinks: [relink, { ...relink, source_id: '1' }] },
    ]) {
        api.mockResolvedValueOnce({ ...preview, ...invalid });
        await expect(previewSync(profile, true)).rejects.toThrow();
    }
});

it('requires explicit relink consent even with a valid seal and never posts raw pairings', async () => {
    api.mockResolvedValueOnce({ ...preview, relinks: [{ ...relink, body: 'omit' }] });
    const review = await previewSync(profile, true);
    expect(review.relinks).toEqual([relink]);
    expect(canApply(review, false)).toBe(false);
    const html = renderToStaticMarkup(<ReviewPanel review={review} apply={vi.fn()} />);
    expect(html).toContain('Lần nhập #61: ID Jira 9007199254740993 → công việc Compasify #47');
    expect(html).toMatch(/<button[^>]+disabled/);
    expect(html).not.toContain(preview.seal);
    await expect(applySync(review, false)).rejects.toThrow();
    expect(api).toHaveBeenCalledTimes(1);

    api.mockRejectedValueOnce(409);
    await expect(applySync(review, true)).rejects.toBe(409);
    expect(api).toHaveBeenCalledTimes(2);
    expect(api).toHaveBeenLastCalledWith('jira/team-1/apply', {
        binding: profile.binding,
        incremental: true,
        seal: preview.seal,
        confirm_relinks: true,
    });
});

it('blocks apply for either errors or conflicts regardless of relink consent', async () => {
    for (const key of ['conflict', 'error']) {
        api.mockResolvedValueOnce({ ...preview, create: 0, [key]: 1 });
        const review = await previewSync(profile, true);
        await expect(applySync(review, true)).rejects.toThrow();
    }
    expect(api).toHaveBeenCalledTimes(2);
});

it('reports discrepancies and excludes aliases, private records and opaque tokens from the JSON export', async () => {
    const partial = {
        ...result,
        matched: 2,
        missing: 1,
        by_kind: { ...by_kind, issue: { ...empty, expected: 1, missing: 1 } },
    };
    api.mockResolvedValueOnce(preview).mockResolvedValueOnce({
        ...partial,
        ...profile,
        secret: 'omit',
        by_kind: { ...partial.by_kind, issue: { ...partial.by_kind.issue, body: 'omit' } },
    });
    const report = await applySync(await previewSync(profile, true), true);
    expect(report).toEqual({
        ...partial,
        coverage: preview.coverage,
        variant: 'cloud',
        project_id: 17,
        target_project_id: 23,
    });
    const html = renderToStaticMarkup(<ReportPanel report={report} />);
    expect(html).toContain('Đối soát phát hiện sai lệch.');
    expect(html).toContain('Issue và epic');
    expect(html).toContain('Thông tin tệp đính kèm');
    expect(html).toContain(encodeURIComponent(JSON.stringify(report, null, 2)));
    for (const privateValue of ['omit', relink.source_id, profile.alias, profile.binding, preview.seal]) {
        expect(html).not.toContain(privateValue);
    }
});

it('does not display an unverified, incomplete or write-enabled report as a successful import', async () => {
    for (const invalid of [
        { write: true },
        { coverage: 'all' },
        { matched: 2 },
        { by_kind: {} },
        { by_kind: { ...by_kind, worklog: { ...empty, actual: -1 } } },
    ]) {
        api.mockResolvedValueOnce(preview).mockResolvedValueOnce({ ...result, ...invalid });
        const review = await previewSync(profile, true);
        await expect(applySync(review, true)).rejects.toThrow();
    }
});
