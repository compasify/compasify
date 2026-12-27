import { buildJsonHeaders } from '@/lib/http';
import type { Explanation, Preview, ScheduleResult } from './scheduling';

interface Results {
    schedule: ScheduleResult;
    explain_date: Explanation;
    explain_finish: Explanation;
    what_if: Preview;
    level_resources: Preview;
}
type Wasm = { default: () => Promise<void> } & Record<
    keyof Results,
    (document: string, arg?: number | string) => string
>;
let loading: Promise<Wasm | null> | undefined;

async function load() {
    const response = await fetch('/build/wasm/manifest.json', { cache: 'no-store' });
    if (!response.ok) return null;
    const { hash } = (await response.json()) as { hash?: unknown };
    if (typeof hash !== 'string' || !/^[a-f0-9]{64}$/.test(hash)) return null;
    // The app serves this file; without the page's address the dev asset server would be asked for it.
    const url = new URL(`/build/wasm/${hash}/compasify_wasm.js`, window.location.href).href;
    const wasm = (await import(/* @vite-ignore */ url)) as Wasm;
    await wasm.default();
    return wasm;
}

// Only inspect the document again if the synchronous engine hit its own limits.
function fitsPreview(operation: keyof Results, document: string, candidate?: string) {
    const documents = candidate === undefined ? [document] : [document, candidate];
    const encoder = new TextEncoder();
    if (documents.reduce((size, raw) => size + encoder.encode(raw).length, 0) > 4_000_000) return false;
    return documents.every((raw) => {
        const project = JSON.parse(raw) as {
            tasks: { predecessors: unknown[] }[];
            assignments: unknown[];
            calendars: unknown[];
            resources: unknown[];
        };
        return (
            project.tasks.length <= (operation === 'level_resources' ? 500 : 2000) &&
            project.assignments.length <= 2000 &&
            project.resources.length <= 2000 &&
            project.calendars.length <= 64 &&
            project.tasks.reduce((total, task) => total + task.predecessors.length, 0) <= 8000
        );
    });
}

export async function calculate<K extends keyof Results>(
    projectId: number,
    operation: K,
    document: string,
    arg?: number | string,
    signal?: AbortSignal,
): Promise<Results[K]> {
    loading ??= load().catch(() => null);
    const wasm = await loading;
    signal?.throwIfAborted();
    const candidate = typeof arg === 'string' ? arg : undefined;
    if (wasm) {
        try {
            return JSON.parse(wasm[operation](document, arg));
        } catch (cause) {
            const error = cause instanceof Error ? cause : new Error(String(cause));
            const browserLimit =
                error.message === 'Schedule exceeds browser calculation limits' ||
                error.message === 'Schedule exceeds browser document limit';
            if (!browserLimit || !fitsPreview(operation, document, candidate)) throw error;
        }
    }
    const response = await fetch(`/projects/${projectId}/schedule-preview`, {
        signal,
        method: 'POST',
        headers: buildJsonHeaders(),
        body: JSON.stringify({
            operation,
            document,
            task: typeof arg === 'number' ? arg : undefined,
            candidate,
        }),
    });
    const body = await response.json();
    if (!response.ok) throw new Error(body.errors?.document?.[0] ?? body.message ?? response.statusText);
    return body;
}
