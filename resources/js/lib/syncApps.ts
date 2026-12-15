import { isProvider } from './collaborationSync';
import { request } from './sync';

export type SourceGrant = {
    provider: string;
    name?: string;
    installation: number;
    project_id: number;
    generation: string;
};

export function sourceLabel(grants: SourceGrant[], provider: string): string {
    const named = grants.find((g) => g.provider === provider && typeof g.name === 'string' && g.name.trim().length > 0);
    if (named?.name) return named.name.trim();
    return provider
        .split('-')
        .filter(Boolean)
        .map((part) => part[0].toUpperCase() + part.slice(1))
        .join(' ');
}

export function activeGrants(value: unknown): SourceGrant[] {
    if (!Array.isArray(value)) return [];
    return value.filter(
        (v): v is SourceGrant =>
            !!v &&
            (v.provider === 'redmine' || v.provider === 'jira' || isProvider(v.provider)) &&
            Number.isSafeInteger(v.installation) &&
            v.installation > 0 &&
            Number.isSafeInteger(v.project_id) &&
            v.project_id >= 0 &&
            typeof v.generation === 'string' &&
            v.generation.length > 0,
    );
}

export async function loadGrants() {
    const options = await request<{ sources: unknown }>('sources');
    return activeGrants(options.sources);
}

export function selectedGrant(grants: SourceGrant[], provider: string) {
    return provider === 'sample' || grants.some((g) => g.provider === provider) ? provider : 'sample';
}

export function grantKey(grants: SourceGrant[], provider: string) {
    return JSON.stringify(grants.filter((g) => g.provider === provider));
}

// A successful, verified preview has already consumed the explicit relink.
// Keep both selector and review on the same object, without mutating props.
export function afterPreview<P extends { relink?: boolean }, R extends { profile: P }>(profiles: P[], review: R) {
    if (!review.profile.relink) return { profiles, review };
    const profile = { ...review.profile, relink: false };
    return {
        profiles: profiles.map((option) => (option === review.profile ? profile : option)),
        review: { ...review, profile },
    };
}
