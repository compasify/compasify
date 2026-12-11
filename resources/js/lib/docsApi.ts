import { buildJsonHeaders, buildUploadHeaders } from '@/lib/http';

export type DocsResponse<T> = {
    ok: boolean;
    status: number;
    data: T | null;
    message: string | null;
    networkError: boolean;
};

function extractMessage(body: unknown): string | null {
    if (!body || typeof body !== 'object') return null;
    const record = body as Record<string, unknown>;
    const errors = record.errors;
    if (errors && typeof errors === 'object') {
        const first = Object.values(errors as Record<string, unknown>)[0];
        if (typeof first === 'string') return first;
        if (Array.isArray(first) && typeof first[0] === 'string') return first[0];
    }
    return typeof record.message === 'string' ? record.message : null;
}

async function toResponse<T>(res: Response): Promise<DocsResponse<T>> {
    const body = (await res.json().catch(() => null)) as unknown;
    return {
        ok: res.ok,
        status: res.status,
        data: res.ok || res.status === 409 ? (body as T) : null,
        message: res.ok ? null : extractMessage(body),
        networkError: false,
    };
}

function networkFailure<T>(): DocsResponse<T> {
    return { ok: false, status: 0, data: null, message: null, networkError: true };
}

export async function docsRequest<T>(
    method: 'GET' | 'POST' | 'PATCH' | 'DELETE',
    url: string,
    body?: unknown,
): Promise<DocsResponse<T>> {
    const init: RequestInit =
        method === 'GET'
            ? { method, credentials: 'same-origin', headers: { Accept: 'application/json' } }
            : {
                  method,
                  credentials: 'same-origin',
                  headers: buildJsonHeaders(),
                  ...(body === undefined ? {} : { body: JSON.stringify(body) }),
              };
    try {
        const res = await fetch(url, init);
        return toResponse<T>(res);
    } catch {
        return networkFailure<T>();
    }
}

export async function docsUpload<T>(url: string, file: File): Promise<DocsResponse<T>> {
    const form = new FormData();
    form.append('file', file);
    try {
        const res = await fetch(url, {
            method: 'POST',
            credentials: 'same-origin',
            headers: buildUploadHeaders(),
            body: form,
        });
        return toResponse<T>(res);
    } catch {
        return networkFailure<T>();
    }
}

export function docsIndexUrl(scope: 'workspace' | 'project', projectId: number | null | undefined): string {
    return scope === 'project' && projectId ? `/projects/${projectId}/docs` : '/docs';
}

export function docsPageUrl(scope: 'workspace' | 'project', projectId: number | null | undefined, pageId: number) {
    return `${docsIndexUrl(scope, projectId)}/${pageId}`;
}

export function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function headingSlug(text: string): string {
    let slug = '';
    let lastDash = false;
    for (const c of text.trim().toLowerCase()) {
        if (/[\p{L}\p{N}]/u.test(c)) {
            slug += c;
            lastDash = false;
        } else if (!lastDash && slug.length > 0) {
            slug += '-';
            lastDash = true;
        }
    }
    slug = slug.replace(/-+$/, '');
    return slug || 'section';
}

export type DocHeadingItem = { level: number; text: string; id: string };

type JsonNode = { type?: string; text?: string; attrs?: Record<string, unknown>; content?: JsonNode[] };

function inlineText(node: JsonNode): string {
    if (node.type === 'text') return node.text ?? '';
    return (node.content ?? []).map(inlineText).join('');
}

export function extractHeadings(doc: unknown): DocHeadingItem[] {
    const out: DocHeadingItem[] = [];
    const used = new Map<string, number>();
    const walk = (node: JsonNode) => {
        if (node.type === 'heading') {
            const level = Number(node.attrs?.level ?? 1);
            const text = inlineText(node);
            if (level >= 1 && level <= 3 && text.trim()) {
                const base = headingSlug(text);
                const count = (used.get(base) ?? 0) + 1;
                used.set(base, count);
                out.push({ level, text: text.trim(), id: count === 1 ? base : `${base}-${count}` });
            }
            return;
        }
        for (const child of node.content ?? []) walk(child);
    };
    if (doc && typeof doc === 'object') walk(doc as JsonNode);
    return out;
}
