import { buildJsonHeaders } from '@/lib/http';
import type { AppCatalog, DevelopmentApp } from '@/types/integrations';

const digest = /^[0-9a-f]{64}$/;

export function developmentFor(data: AppCatalog, org: number, project: number | null, sync: boolean): DevelopmentApp[] {
    if (
        sync ||
        project !== null ||
        data.project_id !== null ||
        org !== data.organization_id ||
        !Number.isSafeInteger(org) ||
        org < 1 ||
        !Array.isArray(data.development)
    )
        return [];
    return data.development.filter(
        (row) =>
            row?.organization_id === org &&
            typeof row.app === 'string' &&
            /^[a-z][a-z0-9-]{0,63}$/.test(row.app) &&
            !row.app.includes('--') &&
            !row.app.endsWith('-') &&
            typeof row.version === 'string' &&
            /^\d+\.\d+\.\d+-dev\.[1-9]\d*$/.test(row.version) &&
            typeof row.digest === 'string' &&
            digest.test(row.digest) &&
            Number.isSafeInteger(row.revision) &&
            row.revision > 0 &&
            typeof row.installed === 'boolean' &&
            typeof row.has_panel === 'boolean',
    );
}

type Action = 'install' | 'remove' | 'preview';
export function developmentCommand(row: DevelopmentApp, action: Action) {
    if (row.installed === (action === 'install')) throw new Error('development-state');
    const scope = { app: row.app, organization_id: row.organization_id, revision: row.revision };
    return action === 'preview' ? scope : { ...scope, install: action === 'install' };
}

// The frame never inherits the host origin, receives an RPC bridge or supplies inline source.
export function developmentPreview(data: unknown, allowance: string | null, parent: string) {
    if (
        !data ||
        typeof data !== 'object' ||
        !('message' in data) ||
        typeof data.message !== 'string' ||
        data.message.length > 4096 ||
        !('panel' in data)
    )
        throw new Error('development-preview');
    const { message, panel } = data;
    if (panel === null) return { message, panel };
    if (typeof panel !== 'string' || !allowance) throw new Error('development-origin');
    const origin = new URL(allowance);
    const path = origin.origin + '/apps/development/frame/';
    if (
        origin.protocol !== 'https:' ||
        origin.origin !== allowance ||
        origin.hostname.endsWith('.') ||
        origin.hostname === new URL(parent).hostname.replace(/\.$/, '') ||
        !panel.startsWith(path) ||
        !digest.test(panel.slice(path.length))
    )
        throw new Error('development-frame');
    return { message, panel };
}

export async function postDevelopment(row: DevelopmentApp, action: Action, signal: AbortSignal): Promise<unknown> {
    const response = await fetch('/admin/development-apps' + (action === 'preview' ? '/preview' : ''), {
        method: 'POST',
        body: JSON.stringify(developmentCommand(row, action)),
        headers: buildJsonHeaders(),
        mode: 'same-origin',
        redirect: 'error',
        cache: 'no-store',
        signal: AbortSignal.any([signal, AbortSignal.timeout(12_000)]),
    });
    if (!response.ok || response.headers.get('content-type')?.split(';')[0].trim() !== 'application/json')
        throw new Error('development-response');
    return response.json();
}
