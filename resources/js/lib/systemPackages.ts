import { httpAvailable, requestsHttp } from '@/lib/appHttp';
import type { HttpDestination } from '@/types/integrations';

type Manifest = {
    outbound?: HttpDestination[];
    capabilities: string[];
    database: {
        sdk_version: number;
        version: number;
        tables: { name: string }[];
        migrations: { version: number; digest: string }[];
    } | null;
    slot: string | null;
};

export type SigningKey = { publisher: string; public_key: string; revoked: boolean };
export type PackageEntry = {
    http_supported?: boolean;
    app: string;
    version: string;
    publisher: string;
    public_key: string;
    digest: string;
    state: 'pending' | 'scanned' | 'approved' | 'rejected' | 'revoked';
    reason: string;
    scanner: string;
    policy: string;
    channel: 'private';
    uploader: number;
    reviewer: number | null;
    manifest: Manifest;
    prior: Manifest | null;
};
export type PackageIndex = { keys: SigningKey[]; entries: PackageEntry[] };

const hex = /^[0-9a-f]{64}$/;
const limit = 4 * 1024 * 1024;
export function canTrust(publisher: string, publicKey: string, verified: boolean) {
    return (
        verified &&
        /^[a-z][a-z0-9-]{0,63}$/.test(publisher) &&
        !publisher.includes('--') &&
        !publisher.endsWith('-') &&
        hex.test(publicKey)
    );
}

export function validUpload(file: Pick<File, 'size' | 'name'>) {
    return /\.cpk$/i.test(file.name) && file.size > 0 && file.size <= limit;
}

export async function uploadCommand(file: File) {
    if (!validUpload(file)) throw new Error('invalid-package');
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (bytes.length !== file.size || bytes[0] !== 80 || bytes[1] !== 75 || bytes[2] !== 3 || bytes[3] !== 4) {
        throw new Error('invalid-package');
    }
    let binary = '';
    for (let start = 0; start < bytes.length; start += 16384) {
        binary += String.fromCharCode(...bytes.subarray(start, start + 16384));
    }
    return { action: 'import', cpk: btoa(binary) } as const;
}

export function validReason(reason: string) {
    const length = new TextEncoder().encode(reason.trim()).length;
    return length > 0 && length <= 256;
}

export function decisions(entry: PackageEntry, keys: SigningKey[]) {
    const trusted = keys.some(
        (k) =>
            !k.revoked &&
            k.publisher === entry.publisher &&
            k.public_key === entry.public_key &&
            hex.test(k.public_key),
    );
    const pinned = entry.channel === 'private' && hex.test(entry.digest);
    const open = entry.state === 'pending' || entry.state === 'scanned';
    return {
        rescan: pinned && (open || entry.state === 'approved'),
        reject: pinned && open,
        approve:
            pinned &&
            trusted &&
            entry.state === 'scanned' &&
            Boolean(entry.scanner && entry.policy) &&
            packageHttpAvailable(entry),
    };
}

export function packageHttpAvailable({ manifest, http_supported, app, publisher, scanner }: PackageEntry) {
    const http = requestsHttp(manifest.capabilities, manifest.outbound);
    if (!http) return app !== 'http-probe' && scanner !== 'cpk1-http-v1';
    return (
        app === 'http-probe' &&
        publisher === 'compasify' &&
        scanner === 'cpk1-http-v1' &&
        httpAvailable(manifest.capabilities, manifest.outbound, http_supported)
    );
}

export function isRunnableScan(entry: PackageEntry) {
    if (requestsHttp(entry.manifest.capabilities, entry.manifest.outbound)) return packageHttpAvailable(entry);
    return entry.app === 'test-cases' && entry.scanner === 'cpk1-component-v2';
}

export function canDeploy(entry: PackageEntry, keys: SigningKey[]) {
    return (
        isRunnableScan(entry) &&
        entry.state === 'approved' &&
        entry.reason === 'ready_to_deploy' &&
        entry.channel === 'private' &&
        hex.test(entry.digest) &&
        Boolean(entry.policy) &&
        entry.reviewer !== null &&
        keys.some(
            (key) =>
                !key.revoked &&
                key.publisher === entry.publisher &&
                key.public_key === entry.public_key &&
                hex.test(key.public_key),
        )
    );
}

export function reviewCommand(
    entry: PackageEntry,
    keys: SigningKey[],
    action: 'approve' | 'rescan' | 'reject' | 'deploy',
    reason = '',
) {
    const allowed = action === 'deploy' ? canDeploy(entry, keys) : decisions(entry, keys)[action];
    if (!allowed || (action === 'reject' && !validReason(reason))) {
        throw new Error('invalid-decision');
    }
    return {
        action,
        app: entry.app,
        version: entry.version,
        digest: 'sha256:' + entry.digest,
        ...(action === 'reject' && { reason: reason.trim() }),
    };
}

function differences(before: string[], after: string[]) {
    return {
        added: after.filter((name) => !before.includes(name)),
        removed: before.filter((name) => !after.includes(name)),
    };
}

export function packageDelta({ manifest, prior }: PackageEntry) {
    const before = prior?.database?.tables ?? [];
    const after = manifest.database?.tables ?? [];
    const previous = new Map(before.map((table) => [table.name, JSON.stringify(table)]));
    return {
        rights: differences(prior?.capabilities ?? [], manifest.capabilities),
        tables: differences(
            [...previous.keys()],
            after.map((table) => table.name),
        ),
        changed: after
            .filter((table) => previous.has(table.name) && previous.get(table.name) !== JSON.stringify(table))
            .map((table) => table.name),
    };
}
