import { request } from '@/lib/sync';

export const providers = [
    'linear',
    'github',
    'gitlab',
    'trello',
    'asana',
    'clickup',
    'monday',
    'youtrack',
    'openproject',
    'plane',
] as const;
export type Provider = (typeof providers)[number];
export const catalogs = {
    linear: ['attachment', 'comment', 'issue', 'label', 'link', 'source_project', 'state', 'team', 'user'],
    github: ['repository', 'issue', 'label', 'comment', 'source_project', 'project_item'],
    gitlab: ['source_group', 'source_project', 'issue', 'label', 'comment'],
    trello: ['source_project', 'list', 'issue'],
    asana: ['source_project', 'issue'],
    clickup: ['workspace', 'source_project', 'folder', 'list', 'custom_field', 'issue'],
    monday: ['source_project', 'group', 'status_column', 'issue'],
    youtrack: ['source_project', 'issue'],
    openproject: ['source_project', 'issue'],
    plane: ['source_project', 'cycle', 'module', 'issue'],
} as const;
type Kind = (typeof catalogs)[Provider][number];

export function isProvider(value: string): value is Provider {
    return providers.some((provider) => value === provider);
}

type ReadOnly = { provider: Provider; write: false; full_fidelity: false };
type Coverage = ReadOnly & { incremental: false; coverage: 'project_visible_metadata' };
export type Profile = ReadOnly & {
    relink?: boolean;
    alias: string;
    target_project_id: number;
    binding: string;
    mirror: boolean;
    kinds: readonly Kind[];
};
export const decisions = ['create', 'update', 'unchanged', 'conflict', 'error'] as const;
type Counts = Record<(typeof decisions)[number], number>;
type Preview = Coverage & Counts & { total: number; seal: string; kinds: Record<string, number>; relinks: never[] };
export type Review = Counts & { profile: Profile; seal: string; total: number; kinds: Record<string, number> };
type Row = {
    expected: number;
    actual: number;
    matched: number;
    missing: number;
    extra: number;
    mismatched: number;
    duplicate_expected: number;
    duplicate_actual: number;
};
type Result = Coverage & {
    run_id: number;
    manifest: string;
    expected: number;
    matched: number;
    missing: number;
    extra: number;
    duplicates: number;
    by_kind: Record<string, Row>;
};
export type Report = Result & Pick<Profile, 'target_project_id'>;

const hex = (value: string) => typeof value === 'string' && /^[0-9a-f]{64}$/.test(value);
const count = (n: number) => Number.isSafeInteger(n) && n >= 0;
function check(valid: boolean) {
    if (!valid) throw new Error('Invalid catalog evidence');
}
function checkProfile(p: Profile, provider: Provider) {
    check(isProvider(provider) && p.provider === provider && p.full_fidelity === false && p.write === false);
    check(typeof p.alias === 'string' && /^[a-z][a-z0-9-]{0,47}$/.test(p.alias) && hex(p.binding));
    check(count(p.target_project_id) && p.target_project_id > 0 && typeof p.mirror === 'boolean');
    const expected = catalogs[provider];
    check(
        Array.isArray(p.kinds) &&
            p.kinds.length === expected.length &&
            expected.every((kind) => p.kinds.includes(kind)),
    );
}

function checkCoverage(row: Coverage, provider: Provider) {
    check(row.provider === provider && row.full_fidelity === false && row.write === false);
    check(row.coverage === 'project_visible_metadata' && row.incremental === false);
}

export async function listProfiles(provider: Provider): Promise<Profile[]> {
    check(isProvider(provider));
    const { sources } = await request<{ sources: Profile[] }>('catalog/' + provider);
    check(Array.isArray(sources));
    const seen = new Set<string>();
    return sources.map((p) => {
        checkProfile(p, provider);
        const { alias, binding, target_project_id, mirror } = p;
        check(!seen.has(alias));
        seen.add(alias);
        return {
            ...(p.relink === true ? { relink: true } : {}),
            alias,
            binding,
            provider,
            target_project_id,
            mirror,
            kinds: catalogs[provider],
            write: false,
            full_fidelity: false,
        };
    });
}

export async function previewSync(profile: Profile): Promise<Review> {
    const { provider, alias, binding } = profile;
    checkProfile(profile, provider);
    const row = await request<Preview>('catalog/' + provider + '/' + alias + '/preview', {
        binding,
        ...(profile.relink === true ? { relink: true } : {}),
    });
    checkCoverage(row, provider);
    const { total, seal, create, update, unchanged, conflict, error } = row;
    check(hex(seal) && Array.isArray(row.relinks) && !row.relinks.length);
    check(
        count(total) &&
            total > 0 &&
            total <= 10000 &&
            decisions.every((d) => count(row[d])) &&
            create + update + unchanged + conflict + error === total,
    );
    const kinds: Record<string, number> = {};
    check(Object.keys(row.kinds).length === profile.kinds.length);
    for (const kind of profile.kinds) {
        check(count(row.kinds[kind]));
        kinds[kind] = row.kinds[kind];
    }
    check(Object.values(kinds).reduce((a, b) => a + b, 0) === total);
    return { profile, total, seal, create, update, unchanged, conflict, error, kinds };
}

export const canApply = (r: Review) => r.conflict === 0 && r.error === 0;

export async function applySync(review: Review): Promise<Report> {
    const { profile, seal } = review;
    const { provider, alias, binding, target_project_id } = profile;
    checkProfile(profile, provider);
    check(canApply(review) && hex(seal));
    const result = await request<Result>('catalog/' + provider + '/' + alias + '/apply', { binding, seal });
    checkCoverage(result, provider);
    const { manifest, run_id, expected, matched, extra, missing, duplicates } = result;
    check(hex(manifest) && count(run_id) && run_id > 0);
    check(expected === review.total && matched === expected && extra === 0 && missing === 0 && duplicates === 0);
    check(Object.keys(result.by_kind).length === profile.kinds.length);
    const by_kind: Record<string, Row> = {};
    // Only already checked evidence is downloadable; no profile name, approval,
    // credentials, source IDs or arbitrary strings from the provider.
    for (const kind of profile.kinds) {
        const row = result.by_kind[kind];
        const n = review.kinds[kind];
        check(row.expected === n && row.actual === n && row.matched === n);
        check(
            row.missing === 0 &&
                row.extra === 0 &&
                row.mismatched === 0 &&
                row.duplicate_expected === 0 &&
                row.duplicate_actual === 0,
        );
        by_kind[kind] = {
            expected: n,
            actual: n,
            matched: n,
            missing: 0,
            extra: 0,
            mismatched: 0,
            duplicate_expected: 0,
            duplicate_actual: 0,
        };
    }
    return {
        manifest,
        provider,
        target_project_id,
        coverage: 'project_visible_metadata',
        write: false,
        full_fidelity: false,
        incremental: false,
        run_id,
        expected,
        matched,
        extra,
        missing,
        duplicates,
        by_kind,
    };
}
