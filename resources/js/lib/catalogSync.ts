import { request } from '@/lib/sync';

export const variants = ['cloud', 'data_center', 'server'] as const;
export const kinds = [
    'project',
    'issue',
    'issue_key',
    'sprint',
    'attachment',
    'comment',
    'worklog',
    'link',
    'custom_field',
] as const;
type Kind = (typeof kinds)[number];
type Counts = {
    expected: number;
    actual: number;
    matched: number;
    missing: number;
    extra: number;
    mismatched: number;
    duplicate_expected: number;
    duplicate_actual: number;
};
export type Variant = (typeof variants)[number];
export type Profile = {
    relink?: boolean;
    alias: string;
    variant: Variant;
    project_id: number;
    target_project_id: number;
    incremental: boolean;
    binding: string;
};
type Relink = { job_id: number; source_id: string; issue_id: number };
export const decisions = ['create', 'update', 'unchanged', 'conflict', 'error'] as const;
type Preview = Record<(typeof decisions)[number], number> & {
    seal: string;
    incremental: boolean;
    total: number;
    relinks: Relink[];
    coverage: 'project_visible_metadata';
};
export type Review = Preview & { profile: Profile };
type Result = {
    write: false;
    coverage: Preview['coverage'];
    by_kind: Record<Kind, Counts>;
    run_id: number;
    incremental: boolean;
    expected: number;
    matched: number;
    missing: number;
    extra: number;
    duplicates: number;
};
export type Report = Result & Pick<Profile, 'variant' | 'project_id' | 'target_project_id'>;

function check(valid: boolean) {
    if (!valid) throw new Error('Invalid synchronization data');
}

const id = (n: number) => Number.isSafeInteger(n) && n > 0;
const count = (n: number) => Number.isSafeInteger(n) && n >= 0;
const aliasValid = (alias: string) => typeof alias === 'string' && /^[a-z][a-z0-9-]{0,47}$/.test(alias);
const digest = (value: string) => typeof value === 'string' && /^[0-9a-f]{64}$/.test(value);

export async function listProfiles(): Promise<Profile[]> {
    const { sources } = await request<{ sources: Profile[] }>('jira');
    check(Array.isArray(sources));
    const seen = new Set<string>();
    return sources.map(({ alias, variant, project_id, target_project_id, incremental, binding, relink }) => {
        check(aliasValid(alias) && !seen.has(alias));
        check(variants.includes(variant) && id(project_id) && id(target_project_id));
        check(typeof incremental === 'boolean' && digest(binding));
        seen.add(alias);
        return {
            alias,
            variant,
            project_id,
            target_project_id,
            incremental,
            binding,
            ...(relink === true ? { relink: true } : {}),
        };
    });
}

export async function previewSync(profile: Profile, incremental: boolean): Promise<Review> {
    check(aliasValid(profile.alias) && digest(profile.binding) && (!incremental || profile.incremental));
    const data = await request<Preview>(`jira/${profile.alias}/preview`, {
        binding: profile.binding,
        incremental,
        ...(profile.relink === true ? { relink: true } : {}),
    });
    const { seal, coverage, total, create, update, unchanged, conflict, error } = data;
    check(data.incremental === incremental && coverage === 'project_visible_metadata' && digest(seal));
    check([total, create, update, unchanged, conflict, error].every(count));
    check(create + update + unchanged + conflict + error === total);
    check(Array.isArray(data.relinks) && data.relinks.length <= total);
    const sources = new Set<string>();
    const targets = new Set<number>();
    const relinks = data.relinks.map(({ job_id, source_id, issue_id }) => {
        check(typeof source_id === 'string' && /^[1-9]\d*$/.test(source_id) && id(job_id) && id(issue_id));
        check(!sources.has(source_id) && !targets.has(issue_id));
        sources.add(source_id);
        targets.add(issue_id);
        return { job_id, source_id, issue_id };
    });
    return { profile, seal, coverage, incremental, total, create, update, unchanged, conflict, error, relinks };
}

export function canApply(review: Review, confirmed: boolean) {
    return !review.conflict && !review.error && (!review.relinks.length || confirmed);
}

function breakdown(result: Result) {
    const rows = result.by_kind;
    check(Object.keys(rows).length === kinds.length);
    const clean = {} as Record<Kind, Counts>;
    for (const kind of kinds) {
        const { expected, actual, matched, missing, extra, mismatched, duplicate_expected, duplicate_actual } =
            rows[kind];
        const row = { expected, actual, matched, missing, extra, mismatched, duplicate_expected, duplicate_actual };
        check(Object.values(row).every(count));
        check(
            missing <= expected && expected - missing + extra === actual && matched + mismatched <= expected - missing,
        );
        clean[kind] = row;
    }
    const sum = (key: keyof Counts) => kinds.reduce((total, kind) => total + clean[kind][key], 0);
    for (const metric of ['expected', 'matched', 'missing', 'extra'] as const) {
        check(sum(metric) === result[metric]);
    }
    check(sum('duplicate_actual') === result.duplicates);
    return clean;
}

export async function applySync(review: Review, confirmed: boolean): Promise<Report> {
    check(canApply(review, confirmed));
    const { profile, incremental, seal, coverage } = review;
    const { alias, binding, variant, project_id, target_project_id } = profile;
    check(aliasValid(alias) && digest(binding) && digest(seal));
    const result = await request<Result>(`jira/${alias}/apply`, {
        binding,
        incremental,
        seal,
        confirm_relinks: review.relinks.length > 0 && confirmed,
    });
    // Only this allowlist can reach the downloadable report. Never include
    // alias, binding, seal, relink IDs or unexpected fields from the response.
    const { run_id, expected, matched, missing, extra, duplicates } = result;
    check(id(run_id) && result.incremental === incremental && expected === review.total);
    check([expected, matched, missing, extra, duplicates].every(count));
    check(result.write === false && result.coverage === coverage);
    return {
        variant,
        project_id,
        target_project_id,
        coverage,
        run_id,
        incremental,
        expected,
        matched,
        missing,
        extra,
        duplicates,
        write: false,
        by_kind: breakdown(result),
    };
}
