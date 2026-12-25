import { useCallback, useEffect, useRef, useState } from 'react';
import { apiRequest } from '@/lib/http';
import type { WhiteboardIssue, WhiteboardPayload } from '@/types/whiteboard';
import { applyChanges, type Changes, diffElements, readElements, type WhiteboardElement } from './elements';

const SAVE_DELAY = 500;
const REFRESH_EVERY = 8_000;
const RETRY_AFTER = 5_000;
const HISTORY_LIMIT = 100;

export type SaveState = 'saved' | 'saving' | 'error';

/**
 * The elements of one board, kept at `endpoint` by a project or a docs page: edits show at once and are saved shortly after. When someone else saved
 * first, their version is taken over and the elements changed here are put back on top.
 */
export function useWhiteboard(
    initial: WhiteboardPayload,
    editable: boolean,
    endpoint: string,
    onSaved?: (payload: WhiteboardPayload) => void,
) {
    const [elements, setElements] = useState(() => readElements(initial.whiteboard.elements_json));
    const [issues, setIssues] = useState(() => new Map(initial.issues.map((issue) => [issue.id, issue])));
    const [saveState, setSaveState] = useState<SaveState>('saved');
    const [error, setError] = useState<string | null>(null);
    const [history, setHistory] = useState({ undo: 0, redo: 0 });

    const current = useRef(elements);
    const base = useRef(elements);
    const version = useRef(initial.whiteboard.version);
    const touched = useRef(new Map<string, WhiteboardElement | null>());
    const undoStack = useRef<Changes[]>([]);
    const redoStack = useRef<Changes[]>([]);
    const timer = useRef<number | undefined>(undefined);
    const saving = useRef<Promise<boolean> | null>(null);
    const mounted = useRef(true);
    const saved = useRef(onSaved);
    saved.current = onSaved;

    const show = useCallback((next: WhiteboardElement[]) => {
        current.current = next;
        if (mounted.current) setElements(next);
    }, []);

    const isDirty = useCallback(() => diffElements(base.current, current.current).size > 0, []);

    const takeOver = useCallback(
        (payload: WhiteboardPayload) => {
            const remote = readElements(payload.whiteboard.elements_json);
            const mine = diffElements(base.current, current.current);
            base.current = remote;
            version.current = payload.whiteboard.version;
            show(applyChanges(remote, mine));
        },
        [show],
    );

    const showIssues = useCallback((list: WhiteboardIssue[]) => {
        if (mounted.current) setIssues(new Map(list.map((issue) => [issue.id, issue])));
    }, []);

    /** Saves everything up to now. Resolves to false when the server could not be reached or refused. */
    const flush = useCallback((): Promise<boolean> => {
        window.clearTimeout(timer.current);
        if (saving.current) return saving.current.then((ok) => (ok && isDirty() ? flush() : ok));
        if (!isDirty()) return Promise.resolve(true);
        const run = async (): Promise<boolean> => {
            // Each refusal brings the newer board along, so a few rounds settle even a busy one.
            for (let round = 0; round < 5; round++) {
                const sent = current.current;
                const res = await apiRequest<WhiteboardPayload>(endpoint, {
                    method: 'PATCH',
                    body: { elements_json: sent, version: version.current },
                });
                if (res.ok && res.data) {
                    base.current = sent;
                    version.current = res.data.whiteboard.version;
                    showIssues(res.data.issues);
                    if (mounted.current) saved.current?.(res.data);
                    return true;
                }
                if (res.status !== 409 || !res.data?.whiteboard) {
                    if (mounted.current) setError(res.error);
                    return false;
                }
                takeOver(res.data);
            }
            return false;
        };
        if (mounted.current) setSaveState('saving');
        const job = run().then((ok) => {
            saving.current = null;
            if (!mounted.current) return ok;
            setSaveState(ok ? (isDirty() ? 'saving' : 'saved') : 'error');
            if (ok) setError(null);
            if (!ok || isDirty()) {
                window.clearTimeout(timer.current);
                timer.current = window.setTimeout(() => void flush(), ok ? SAVE_DELAY : RETRY_AFTER);
            }
            return ok;
        });
        saving.current = job;
        return job;
    }, [endpoint, isDirty, showIssues, takeOver]);

    const scheduleSave = useCallback(() => {
        setSaveState('saving');
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => void flush(), SAVE_DELAY);
    }, [flush]);

    /** Shows an edit in progress, such as a drag. It is saved and can be undone once `commit` is called. */
    const preview = useCallback(
        (change: (elements: WhiteboardElement[]) => WhiteboardElement[]) => {
            const before = current.current;
            const next = change(before);
            const after = new Map(next.map((el) => [el.id, el]));
            const old = new Map(before.map((el) => [el.id, el]));
            for (const el of before) {
                if (after.get(el.id) !== el && !touched.current.has(el.id)) touched.current.set(el.id, el);
            }
            for (const el of next) {
                if (!old.has(el.id) && !touched.current.has(el.id)) touched.current.set(el.id, null);
            }
            show(next);
        },
        [show],
    );

    const countHistory = () => setHistory({ undo: undoStack.current.length, redo: redoStack.current.length });

    const commit = useCallback(() => {
        const now = new Map(current.current.map((el) => [el.id, el]));
        const changes: Changes = new Map();
        for (const [id, before] of touched.current) {
            const after = now.get(id) ?? null;
            if (before !== after && JSON.stringify(before) !== JSON.stringify(after))
                changes.set(id, { before, after });
        }
        touched.current = new Map();
        if (changes.size === 0) return;
        undoStack.current = [...undoStack.current.slice(1 - HISTORY_LIMIT), changes];
        redoStack.current = [];
        countHistory();
        scheduleSave();
    }, [scheduleSave]);

    const change = useCallback(
        (edit: (elements: WhiteboardElement[]) => WhiteboardElement[]) => {
            preview(edit);
            commit();
        },
        [preview, commit],
    );

    const step = useCallback(
        (from: typeof undoStack, to: typeof undoStack, side: 'before' | 'after') => {
            const changes = from.current.at(-1);
            if (!changes) return;
            from.current = from.current.slice(0, -1);
            to.current = [...to.current, changes];
            show(applyChanges(current.current, changes, side));
            countHistory();
            scheduleSave();
        },
        [show, scheduleSave],
    );
    const undo = useCallback(() => step(undoStack, redoStack, 'before'), [step]);
    const redo = useCallback(() => step(redoStack, undoStack, 'after'), [step]);

    /** Turns a note into an issue; returns what went wrong, if anything. */
    const toIssue = useCallback(
        async (id: string, projectId: number): Promise<{ key?: string; error?: string | null }> => {
            if (!(await flush())) return { error: null };
            const note = current.current.find((el) => el.id === id);
            const summary = note?.text?.trim().split('\n')[0].slice(0, 255);
            if (!summary) return { error: null };
            const res = await apiRequest<WhiteboardPayload & { issue: { key: string } }>(
                `${endpoint}/sticky-to-issue`,
                { method: 'POST', body: { sticky_id: id, text: summary, project_id: projectId } },
            );
            if (!res.ok || !res.data) return { error: res.error };
            takeOver(res.data);
            showIssues(res.data.issues);
            saved.current?.(res.data);
            return { key: res.data.issue.key };
        },
        [endpoint, flush, showIssues, takeOver],
    );

    const addIssue = useCallback((issue: WhiteboardIssue) => {
        setIssues((known) => new Map(known).set(issue.id, issue));
    }, []);

    // Bring in what other people did, and how the linked issues stand.
    useEffect(() => {
        let active = true;
        const refresh = async () => {
            if (document.hidden || saving.current || touched.current.size > 0 || isDirty()) return;
            const res = await apiRequest<WhiteboardPayload>(endpoint);
            if (!active || !res.ok || !res.data || saving.current) return;
            if (res.data.whiteboard.version > version.current) takeOver(res.data);
            if (!isDirty()) showIssues(res.data.issues);
        };
        const poll = window.setInterval(() => void refresh(), REFRESH_EVERY);
        const onFocus = () => void refresh();
        window.addEventListener('focus', onFocus);
        return () => {
            active = false;
            window.clearInterval(poll);
            window.removeEventListener('focus', onFocus);
        };
    }, [endpoint, isDirty, showIssues, takeOver]);

    useEffect(() => {
        mounted.current = true;
        const warn = (event: BeforeUnloadEvent) => {
            if (isDirty()) event.preventDefault();
        };
        window.addEventListener('beforeunload', warn);
        return () => {
            mounted.current = false;
            window.removeEventListener('beforeunload', warn);
            if (editable) void flush();
        };
    }, [editable, flush, isDirty]);

    return {
        elements,
        issues,
        saveState,
        error,
        canUndo: history.undo > 0,
        canRedo: history.redo > 0,
        preview,
        commit,
        change,
        undo,
        redo,
        toIssue,
        addIssue,
        flush,
    };
}

export type WhiteboardState = ReturnType<typeof useWhiteboard>;
