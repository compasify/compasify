import { renderToStaticMarkup } from 'react-dom/server';
import { beforeEach, expect, it, vi } from 'vite-plus/test';
import CollaborationSetup, { ReportPanel, ReviewPanel } from '@/pages/Admin/CollaborationSetup';
import {
    applySync,
    canApply,
    catalogs,
    listProfiles,
    previewSync,
    providers,
    type Profile,
    type Provider,
} from '../collaborationSync';
import { request } from '../sync';

vi.mock('../sync', () => ({ request: vi.fn() }));
vi.mock('@inertiajs/react', () => ({ usePage: () => ({ props: { locale: 'vi' } }) }));

const api = vi.mocked(request);
function sample(provider: Provider) {
    const profile: Profile = {
        provider,
        alias: 'profile-x',
        binding: 'a'.repeat(64),
        mirror: false,
        write: false,
        full_fidelity: false,
        kinds: catalogs[provider],
        target_project_id: 10,
    };
    const common = {
        provider,
        coverage: 'project_visible_metadata',
        incremental: false,
        write: false,
        full_fidelity: false,
    };
    const kinds = Object.fromEntries(profile.kinds.map((k) => [k, k === 'issue' ? 2 : 0]));
    const preview = {
        ...common,
        kinds,
        seal: 'b'.repeat(64),
        total: 2,
        create: 1,
        update: 0,
        unchanged: 1,
        error: 0,
        conflict: 0,
        relinks: [],
    };
    const by_kind = Object.fromEntries(
        Object.entries(kinds).map(([k, n]) => [
            k,
            {
                expected: n,
                actual: n,
                matched: n,
                extra: 0,
                missing: 0,
                mismatched: 0,
                duplicate_actual: 0,
                duplicate_expected: 0,
                secret: 'omit',
            },
        ]),
    );
    const report = {
        ...common,
        manifest: 'e'.repeat(64),
        expected: 2,
        matched: 2,
        missing: 0,
        extra: 0,
        duplicates: 0,
        by_kind,
        run_id: 8,
        secret: 'omit',
    };
    return { profile, preview, report };
}

beforeEach(() => {
    api.mockReset();
});

for (const provider of providers) {
    it(provider + ' limits scope and exports only a verified aggregate report', async () => {
        const { profile, preview, report } = sample(provider);
        const html = renderToStaticMarkup(<CollaborationSetup provider={provider} busy={false} setBusy={vi.fn()} />);
        expect(html).toContain('Đang khóa ghi ngược');
        expect(html).toContain('không lưu từng trang');
        expect(html).not.toContain('collaboration.scope.');
        expect(html).toContain('Không nhập nội dung tệp');
        api.mockResolvedValueOnce({ sources: [{ ...profile, token: 'omit' }] })
            .mockResolvedValueOnce(preview)
            .mockResolvedValueOnce(report);
        const sources = await listProfiles(provider);
        expect(sources).toEqual([profile]);
        const review = await previewSync(sources[0]);
        expect(canApply(review)).toBe(true);
        const success = await applySync(review);
        expect(api.mock.calls).toEqual([
            ['catalog/' + provider],
            ['catalog/' + provider + '/profile-x/preview', { binding: profile.binding }],
            ['catalog/' + provider + '/profile-x/apply', { binding: profile.binding, seal: review.seal }],
        ]);
        const rendered = renderToStaticMarkup(<ReportPanel report={success} />);
        expect(rendered).toContain(provider + '-8.json');
        expect(rendered).toContain('2/2');
        for (const s of ['omit', profile.alias, profile.binding, preview.seal]) expect(rendered).not.toContain(s);
    });
}

it('requires current server bindings, known kinds, and a read-only profile', async () => {
    const { profile } = sample('linear');
    for (const patch of [
        { provider: 'gitlab' },
        { alias: '../other' },
        { binding: 'short' },
        { write: true },
        { full_fidelity: true },
        { target_project_id: 0 },
        { kinds: ['issue'] },
        { kinds: [...profile.kinds, 'unknown'] },
    ]) {
        api.mockResolvedValueOnce({ sources: [{ ...profile, ...patch }] });
        await expect(listProfiles('linear')).rejects.toThrow();
    }
    api.mockResolvedValueOnce({ sources: [profile, profile] });
    await expect(listProfiles('linear')).rejects.toThrow();
});

it('prevents apply on incomplete previews or unresolved conflicts', async () => {
    const { profile, preview } = sample('github');
    for (const patch of [
        { total: 12 },
        { error: -1, create: 2 },
        { provider: 'linear' },
        { relinks: [{}] },
        { incremental: true },
        { kinds: {} },
        { coverage: 'everything' },
    ]) {
        api.mockResolvedValueOnce({ ...preview, ...patch });
        await expect(previewSync(profile)).rejects.toThrow();
    }
    api.mockResolvedValueOnce({ ...preview, conflict: 1, create: 0 });
    const review = await previewSync(profile);
    expect(canApply(review)).toBe(false);
    expect(renderToStaticMarkup(<ReviewPanel review={review} apply={vi.fn()} />)).toContain('disabled');
    api.mockClear();
    await expect(applySync(review)).rejects.toThrow();
    expect(api).not.toHaveBeenCalled();
});

it('does not display a partial, mismatched, write-enabled, or wrong-provider report', async () => {
    const { profile, preview, report } = sample('gitlab');
    const issue = report.by_kind.issue;
    api.mockResolvedValueOnce(preview);
    const review = await previewSync(profile);
    for (const patch of [
        { provider: 'github' },
        { full_fidelity: true },
        { write: true },
        { manifest: 'invalid' },
        { matched: 0 },
        { by_kind: {} },
        { by_kind: { ...report.by_kind, issue: { ...issue, actual: 1 } } },
        { by_kind: { ...report.by_kind, issue: { ...issue, duplicate_expected: 1 } } },
    ]) {
        api.mockResolvedValueOnce({ ...report, ...patch });
        await expect(applySync(review)).rejects.toThrow();
    }
});

it('a broken source does not pollute another source or its export', async () => {
    const { profile, preview, report } = sample('plane');
    api.mockRejectedValueOnce(503)
        .mockResolvedValueOnce({ sources: [profile] })
        .mockResolvedValueOnce(preview)
        .mockResolvedValueOnce(report);
    await expect(listProfiles('clickup')).rejects.toBe(503);
    const [selected] = await listProfiles('plane');
    const result = await applySync(await previewSync(selected));
    expect(result.provider).toBe('plane');
    expect(api).toHaveBeenLastCalledWith('catalog/plane/profile-x/apply', {
        binding: profile.binding,
        seal: preview.seal,
    });
    expect(result.write).toBe(false);
    expect(result.full_fidelity).toBe(false);
});
