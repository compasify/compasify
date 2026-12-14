import type { AppVersion, HttpDestination } from '@/types/integrations';

export const httpGrant = 'http:outbound';
const key = /^[a-z][a-z0-9_-]{0,63}$/;

function dnsName(name: string) {
    return (
        typeof name === 'string' &&
        name.length <= 253 &&
        name.includes('.') &&
        name.split('.').every((part) => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(part)) &&
        !/^\d+$/.test(name.split('.').at(-1) ?? '') &&
        !/\.(localhost|local|internal)$/.test(name)
    );
}

// Presentation guard only. The server resolves and enforces the destination on each use.
export function canonicalOrigin(value: unknown): value is string {
    if (typeof value !== 'string') return false;
    try {
        const url = new URL(value);
        return url.protocol === 'https:' && url.origin === value && dnsName(url.hostname) && url.port !== '0';
    } catch {
        return false;
    }
}

export function declaredDestination(rule: HttpDestination) {
    const d = rule?.destination;
    if (!d || typeof d !== 'object' || Object.keys(d).length !== 1) return false;
    if (rule.secret_ref !== null && (typeof rule.secret_ref !== 'string' || !key.test(rule.secret_ref))) return false;
    if ('config' in d) return typeof d.config?.key === 'string' && key.test(d.config.key);
    return (
        'https' in d &&
        !!d.https &&
        dnsName(d.https.host) &&
        Number.isInteger(d.https.port) &&
        d.https.port > 0 &&
        d.https.port <= 65535
    );
}

export function requestsHttp(rights: string[], rules?: HttpDestination[]) {
    return rights.includes(httpGrant) || (rules !== undefined && (!Array.isArray(rules) || rules.length !== 0));
}

export function httpAvailable(rights: string[], rules?: HttpDestination[], supported?: boolean) {
    if (!requestsHttp(rights, rules)) return true;
    if (
        supported !== true ||
        !rights.includes(httpGrant) ||
        !Array.isArray(rules) ||
        rules.length === 0 ||
        rules.length > 32 ||
        !rules.every(declaredDestination)
    )
        return false;
    const addresses = rules.map(({ destination }) =>
        'config' in destination ? destination.config.key : destination.https.host + ':' + destination.https.port,
    );
    const keys = rules.map(({ secret_ref }) => secret_ref).filter((k) => k !== null);
    return new Set(addresses).size === addresses.length && new Set(keys).size === keys.length;
}

export function tenantHttpAvailable(v: AppVersion) {
    if (!httpAvailable(v.grants, v.outbound, v.http_supported)) return false;
    return (v.outbound ?? []).every(
        ({ destination, secret_ref }) =>
            (!('config' in destination) ||
                v.config.some((f) => f.kind === 'https_origin' && f.key === destination.config.key)) &&
            (secret_ref === null || v.secrets.some((f) => f.key === secret_ref)),
    );
}
