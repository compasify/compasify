import { buildJsonHeaders } from '@/lib/http';

export type PanelSession = {
    issue_id: number;
    actor: number;
    installation: number;
    generation: number;
    can_edit: boolean;
    digest: string;
    origin: string;
    nonce: string;
    expires_at: number;
};

type Row = { id: number; title: string; status: 'untested' | 'passed' | 'failed' | 'blocked' };
type Page = { cases: Row[]; next: string | null };
type Command =
    | { kind: 'list'; cursor?: string }
    | { kind: 'create'; title: string }
    | { kind: 'run'; id: number; result: Exclude<Row['status'], 'untested'>; note: string };

const hex = /^[a-f0-9]{64}$/;
const positive = (n: unknown): n is number => typeof n === 'number' && Number.isSafeInteger(n) && n > 0;
const bounded = (text: unknown, limit: number): text is string =>
    typeof text === 'string' && text.length <= limit && new TextEncoder().encode(text).length <= limit;
const title = (s: unknown) => bounded(s, 200) && s.trim() !== '' && s === s.trim();
const cursor = (s: unknown) => bounded(s, 2048) && s !== '';
const result = (s: unknown) => s === 'passed' || s === 'failed' || s === 'blocked';

function fields(value: unknown, names: string[]): value is Record<string, unknown> {
    return (
        !!value &&
        typeof value === 'object' &&
        !Array.isArray(value) &&
        Object.getPrototypeOf(value) === Object.prototype &&
        Object.keys(value).length === names.length &&
        names.every((n) => Object.hasOwn(value, n))
    );
}

export function sessionFor(
    value: unknown,
    issue: number,
    actor: number,
    parent: string,
    now: number,
): PanelSession | null {
    if (
        !fields(value, [
            'issue_id',
            'actor',
            'installation',
            'generation',
            'can_edit',
            'digest',
            'origin',
            'nonce',
            'expires_at',
        ]) ||
        !positive(issue) ||
        value.issue_id !== issue ||
        !positive(actor) ||
        value.actor !== actor ||
        !positive(value.installation) ||
        !positive(value.generation) ||
        typeof value.can_edit !== 'boolean' ||
        typeof value.digest !== 'string' ||
        !hex.test(value.digest) ||
        typeof value.nonce !== 'string' ||
        !hex.test(value.nonce) ||
        !positive(value.expires_at) ||
        value.expires_at <= now ||
        value.expires_at > now + 330 ||
        !bounded(value.origin, 512) ||
        value.origin === parent
    )
        return null;
    try {
        const origin = new URL(value.origin);
        if (
            origin.protocol !== 'https:' ||
            origin.origin !== value.origin ||
            origin.hostname === new URL(parent).hostname
        )
            return null;
        return value as PanelSession;
    } catch {
        return null;
    }
}

export function isPage(data: unknown): data is Page {
    return (
        fields(data, ['cases', 'next']) &&
        (data.next === null || cursor(data.next)) &&
        Array.isArray(data.cases) &&
        data.cases.length <= 20 &&
        data.cases.every(
            (row: unknown) =>
                fields(row, ['id', 'title', 'status']) &&
                positive(row.id) &&
                title(row.title) &&
                (row.status === 'untested' || result(row.status)),
        ) &&
        new Set(data.cases.map((row: Row) => row.id)).size === data.cases.length
    );
}

function allowed(value: unknown, edit: boolean, visible: ReadonlySet<number>): value is Command {
    if (fields(value, ['kind']) && value.kind === 'list') return true;
    if (fields(value, ['kind', 'cursor']) && value.kind === 'list') return cursor(value.cursor);
    if (!edit) return false;
    if (fields(value, ['kind', 'title']) && value.kind === 'create') return title(value.title);
    return (
        fields(value, ['kind', 'id', 'result', 'note']) &&
        value.kind === 'run' &&
        positive(value.id) &&
        visible.has(value.id) &&
        result(value.result) &&
        bounded(value.note, 1000)
    );
}

// A new gate belongs to exactly one mounted frame. Its nonce is not the server credential.
// The iframe can request one typed operation at a time, never a URL, actor, issue or grant.
export function makeGate(frame: Window, origin: string, nonce: string, edit: boolean) {
    let sequence = 0;
    let busy = false;
    let next: string | null = null;
    let visible = new Set<number>();
    let started = 0;
    let count = 0;
    return {
        receive(event: MessageEvent, now: number) {
            if (busy || event.origin !== origin || event.source !== frame) return null;
            const data: unknown = event.data;
            if (
                !fields(data, ['type', 'id', 'nonce', 'command']) ||
                data.type !== 'cases/request' ||
                data.nonce !== nonce ||
                !positive(data.id) ||
                data.id !== sequence + 1 ||
                !allowed(data.command, edit, visible)
            )
                return null;
            const command = data.command;
            if (command.kind === 'list' && command.cursor !== undefined && command.cursor !== next) return null;
            if (now >= started + 60_000) {
                started = now;
                count = 0;
            }
            if (count >= 30) return null;
            count++;
            sequence++;
            busy = true;
            return command;
        },
        complete(data: unknown) {
            if (!busy || !isPage(data)) throw new Error('case-page');
            next = data.next;
            visible = new Set(data.cases.map((row) => row.id));
            busy = false;
            return { type: 'cases/page', nonce, id: sequence, page: data };
        },
    };
}

export async function panelPost(action: 'session' | 'invoke', body: unknown, signal: AbortSignal): Promise<unknown> {
    const response = await fetch('/apps/test-cases/' + action, {
        method: 'POST',
        headers: buildJsonHeaders(),
        body: JSON.stringify(body),
        signal: AbortSignal.any([signal, AbortSignal.timeout(12_000)]),
        cache: 'no-store',
        credentials: 'same-origin',
        mode: 'same-origin',
        redirect: 'error',
    });
    if (
        !response.ok ||
        !response.body ||
        response.headers.get('content-type')?.split(';')[0].trim() !== 'application/json'
    ) {
        throw new Error('case-response');
    }
    const reader = response.body.getReader();
    const decoder = new TextDecoder('utf-8', { fatal: true });
    let text = '';
    let bytes = 0;
    for (;;) {
        const chunk = await reader.read();
        if (chunk.done) return JSON.parse(text + decoder.decode());
        bytes += chunk.value.byteLength;
        if (bytes > 65536) {
            await reader.cancel();
            throw new Error('case-size');
        }
        text += decoder.decode(chunk.value, { stream: true });
    }
}
