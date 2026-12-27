import { buildUploadHeaders, extractApiError } from '@/lib/http';

/** What the server takes in one save. */
export const MAX_INTERFACE_BYTES = 512 * 1024 * 1024;

/** The first frame a new design can open with. */
export const SCREENS = {
    web: { name: 'Web', width: 1440, height: 1024 },
    phone: { name: 'Phone', width: 390, height: 844 },
} as const;
export type ScreenKey = keyof typeof SCREENS;

export interface Saved {
    ok: boolean;
    status: number;
    version: number | null;
    message: string | null;
}

/** Sends the whole design as the state after `version`; 409 when someone else saved since. */
export async function saveInterface(
    pageId: number,
    {
        file,
        version,
        text,
        client,
        replaces,
        library,
    }: {
        file: Blob;
        version: number;
        text?: string;
        client?: string;
        /** The whole design was replaced, so the state before it is kept in the history. */
        replaces?: boolean;
        /** What the design published as a library, when it did. */
        library?: string | null;
    },
): Promise<Saved> {
    const form = new FormData();
    form.append('file', file, 'design.fig');
    form.append('version', String(version));
    if (text !== undefined) form.append('text', text);
    if (replaces) form.append('replaces', 'true');
    if (library) form.append('library', library);
    if (client) form.append('client', client);
    const res = await fetch(`/docs/${pageId}/interface`, {
        method: 'POST',
        headers: buildUploadHeaders(),
        credentials: 'same-origin',
        body: form,
    });
    const body = (await res.json().catch(() => null)) as { version?: number } | null;
    return {
        ok: res.ok,
        status: res.status,
        version: body?.version ?? null,
        message: res.ok ? null : extractApiError(body, ''),
    };
}
