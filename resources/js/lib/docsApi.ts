import { buildJsonHeaders, buildUploadHeaders } from '@/lib/http';
import type { SharedAuth } from '@/types/auth';
import type { DocsSpace, PageTemplateDto, TemplateVariableDescriptor } from '@/types/docs';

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
    if (record.cql_error && typeof record.cql_error === 'object') {
        const msg = (record.cql_error as { message?: unknown }).message;
        if (typeof msg === 'string') return msg;
    }
    return typeof record.message === 'string' ? record.message : null;
}

async function toResponse<T>(res: Response): Promise<DocsResponse<T>> {
    const body = (await res.json().catch(() => null)) as unknown;
    return {
        ok: res.ok,
        status: res.status,
        data: res.ok || res.status === 409 || res.status === 422 ? (body as T) : null,
        message: res.ok ? null : extractMessage(body),
        networkError: false,
    };
}

function networkFailure<T>(): DocsResponse<T> {
    return { ok: false, status: 0, data: null, message: null, networkError: true };
}

export async function docsRequest<T>(
    method: 'GET' | 'POST' | 'PATCH' | 'PUT' | 'DELETE',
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

/** The key of what belongs to no project. */
export const GENERAL_DOCS_KEY = 'GENERAL';

/** The project that docs or designs belong to, or "General" for those outside any project. */
export function docsProjectName(
    place: { key?: string | null; name?: string | null; project_id?: number | null; project?: { name: string } | null },
    t: (key: 'docs.general') => string,
): string {
    if (place.project?.name) return place.project.name;
    if (!place.project_id && (!place.key || place.key === GENERAL_DOCS_KEY)) return t('docs.general');
    return place.name ?? place.key ?? t('docs.general');
}

export function docsSpaceUrl(
    space:
        | DocsSpace
        | {
              key?: string | null;
              scope?: 'workspace' | 'project';
              project_id?: number | null;
              project?: { id: number } | null;
              is_default?: boolean;
          },
): string {
    const scope = 'scope' in space && space.scope ? space.scope : 'workspace';
    const projectId = 'project_id' in space ? space.project_id : (space.project?.id ?? null);
    if (scope === 'project' && projectId) {
        return `/projects/${projectId}/docs`;
    }
    if (space.key && space.key !== GENERAL_DOCS_KEY) {
        return `/docs/projects/${encodeURIComponent(space.key)}`;
    }
    return '/docs';
}

export function docsPageUrl(scope: 'workspace' | 'project', projectId: number | null | undefined, pageId: number) {
    return `${docsIndexUrl(scope, projectId)}/${pageId}`;
}

export function docsAnalyticsUrl(space: DocsSpace): string {
    if (space.key) return `/docs/projects/${encodeURIComponent(space.key)}/analytics`;
    return '/docs/analytics';
}

export function isGuestUser(auth: SharedAuth | null | undefined): boolean {
    if (!auth) return false;
    if (auth.isGuest === true) return true;
    const role = auth.activeOrganization?.role as string | undefined;
    return role === 'guest';
}

const INPUT_VAR_RE = /\{\{\s*input:([^}]+?)\s*\}\}/g;

export function extractTemplateInputVariables(template: PageTemplateDto): TemplateVariableDescriptor[] {
    if (Array.isArray(template.variables_schema) && template.variables_schema.length > 0) {
        const inputs = template.variables_schema.filter((v) => v.kind === 'input');
        if (inputs.length > 0) return inputs;
    }
    const found: TemplateVariableDescriptor[] = [];
    const seen = new Set<string>();
    const scanText = (txt: string) => {
        for (const match of txt.matchAll(INPUT_VAR_RE)) {
            const name = match[1].trim();
            if (name && !seen.has(name)) {
                seen.add(name);
                found.push({ key: `input:${name}`, name, kind: 'input', required: true });
            }
        }
    };
    const walk = (node: unknown) => {
        if (!node || typeof node !== 'object') return;
        const rec = node as Record<string, unknown>;
        if (typeof rec.text === 'string') scanText(rec.text);
        if (Array.isArray(rec.content)) {
            for (const child of rec.content) walk(child);
        }
    };
    if (template.content_json) walk(template.content_json);
    return found;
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

/** The name the server gives a page nobody has titled yet. */
export function isUntitled(title: string | null | undefined): boolean {
    return !title || title === 'Untitled';
}
