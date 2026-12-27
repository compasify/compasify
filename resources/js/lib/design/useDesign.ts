import { useEcho } from '@laravel/echo-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { SyncStatus } from '@/components/docs/PresenceSyncBar';
import { type DocsResponse, docsRequest } from '@/lib/docsApi';
import type { DesignDocument, DesignOp } from '@/types/design';
import { type DesignEngine, fontsOf } from './engine';

const SEND_DELAY = 250;
const RETRY_DELAY = 4000;
const GAP_DELAY = 2500;
const MAX_UNDO = 200;

export interface DesignPayload {
    version: number;
    document: DesignDocument;
}

interface EditedEvent {
    client: string | null;
    actor_name: string;
    version: number;
    ops: DesignOp[] | null;
}

/** What the server answers after an edit of its own: how to take back that edit alone. */
interface Undoable {
    undo: DesignOp[];
}

export interface DesignStore {
    document: DesignDocument;
    version: number;
    editable: boolean;
    /** Applies operations at once and sends them. Returns the ids of the elements they added. */
    run: (ops: DesignOp[]) => string[];
    undo: () => void;
    redo: () => void;
    canUndo: boolean;
    canRedo: boolean;
    /** Runs something that edits on the server and makes all of it one undo step. */
    onServer: <T extends Undoable>(work: () => Promise<DocsResponse<T>>) => Promise<DocsResponse<T>>;
    /** Who changed the design last, when it was not this tab. */
    lastEditor: string | null;
}

/**
 * Keeps the design of a page in step with the server. `confirmed` is what the server has; edits that
 * are on their way are applied on top of it, so edits of others never undo them.
 */
export function useDesign(
    engine: DesignEngine,
    pageId: number,
    payload: DesignPayload,
    editable: boolean,
    onStatus: (status: SyncStatus) => void,
    onError: (message: string | null) => void,
): DesignStore {
    const [document, setDocument] = useState(payload.document);
    const [version, setVersion] = useState(payload.version);
    const [history, setHistory] = useState({ undo: 0, redo: 0 });
    const [lastEditor, setLastEditor] = useState<string | null>(null);
    const client = useMemo(() => Math.random().toString(36).slice(2, 12), []);
    const shown = useRef(payload.document);
    const confirmed = useRef(payload);
    const sending = useRef<DesignOp[]>([]);
    const waiting = useRef<DesignOp[]>([]);
    const early = useRef(new Map<number, DesignOp[]>());
    const undoStack = useRef<DesignOp[][]>([]);
    const redoStack = useRef<DesignOp[][]>([]);
    const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
    const gapTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
    const handlers = useRef({ onStatus, onError });
    handlers.current = { onStatus, onError };
    const endpoint = `/docs/${pageId}/design`;

    const show = useCallback(
        (next: DesignDocument) => {
            shown.current = next;
            setDocument(next);
            void engine.needFonts(fontsOf(next));
        },
        [engine],
    );

    const settle = useCallback(() => {
        const mine = [...sending.current, ...waiting.current];
        const base = confirmed.current.document;
        show(mine.length > 0 ? engine.apply(base, mine) : base);
        setVersion(confirmed.current.version);
    }, [engine, show]);

    const reload = useCallback(async () => {
        const answer = await docsRequest<DesignPayload>('GET', endpoint);
        if (!answer.ok || !answer.data) return false;
        if (answer.data.version >= confirmed.current.version) {
            confirmed.current = { version: answer.data.version, document: answer.data.document };
        }
        for (const key of early.current.keys()) {
            if (key <= confirmed.current.version) early.current.delete(key);
        }
        settle();
        return true;
    }, [endpoint, settle]);

    /** Takes in changes the server made, in order. */
    const receive = useCallback(
        (next: number, ops: DesignOp[] | null) => {
            clearTimeout(gapTimer.current);
            if (next > confirmed.current.version) {
                if (!ops) {
                    void reload();
                    return;
                }
                early.current.set(next, ops);
            }
            let follow = early.current.get(confirmed.current.version + 1);
            while (follow) {
                const reached = confirmed.current.version + 1;
                early.current.delete(reached);
                confirmed.current = {
                    version: reached,
                    document: engine.apply(confirmed.current.document, follow),
                };
                follow = early.current.get(reached + 1);
            }
            // An answer that never came leaves a gap; the whole design closes it.
            if (early.current.size > 0) gapTimer.current = setTimeout(() => void reload(), GAP_DELAY);
            settle();
        },
        [engine, reload, settle],
    );

    const send = useCallback(async () => {
        if (sending.current.length > 0 || waiting.current.length === 0) return;
        sending.current = waiting.current;
        waiting.current = [];
        handlers.current.onStatus('saving');
        const answer = await docsRequest<{ version: number; ops: DesignOp[] }>('POST', endpoint, {
            client,
            ops: sending.current,
        });
        if (answer.networkError || answer.status >= 500 || answer.status === 429) {
            handlers.current.onStatus('offline');
            // Not kept in `timer`: nothing may cancel it, or what is on its way would never arrive.
            setTimeout(async () => {
                // The edit may have arrived although its answer did not.
                const lost = sending.current;
                if (!(await reload())) {
                    waiting.current = [...lost, ...waiting.current];
                    sending.current = [];
                    void send();
                    return;
                }
                const there = new Set(
                    confirmed.current.document.pages.flatMap((page) => [
                        page.id,
                        ...page.elements.map((element) => element.id),
                    ]),
                );
                const missing = lost.filter((op) => {
                    const added =
                        (op.elements as { id: string }[] | undefined) ?? (op.op === 'add_page' ? [op.page] : []);
                    return !added.some((item) => there.has((item as { id: string }).id));
                });
                waiting.current = [...missing, ...waiting.current];
                sending.current = [];
                settle();
                void send();
            }, RETRY_DELAY);
            return;
        }
        sending.current = [];
        if (answer.ok && answer.data) {
            receive(answer.data.version, answer.data.ops);
            handlers.current.onError(null);
        } else {
            waiting.current = [];
            undoStack.current = [];
            redoStack.current = [];
            setHistory({ undo: 0, redo: 0 });
            handlers.current.onError(answer.message);
            await reload();
        }
        if (waiting.current.length > 0) void send();
        else handlers.current.onStatus(answer.ok ? 'saved' : 'blocked');
    }, [client, endpoint, receive, reload, settle]);

    const commit = useCallback(
        (after: DesignDocument, opposite: DesignOp[][]) => {
            const before = shown.current;
            const ops = engine.difference(before, after);
            if (ops.length === 0) return;
            opposite.push(engine.difference(after, before));
            if (opposite.length > MAX_UNDO) opposite.shift();
            setHistory({ undo: undoStack.current.length, redo: redoStack.current.length });
            show(after);
            waiting.current = [...waiting.current, ...ops];
            clearTimeout(timer.current);
            if (sending.current.length === 0) timer.current = setTimeout(() => void send(), SEND_DELAY);
        },
        [engine, send, show],
    );

    const run = useCallback(
        (ops: DesignOp[]) => {
            if (!editable) return [];
            const before = shown.current;
            let after: DesignDocument;
            try {
                after = engine.apply(before, ops);
            } catch (error) {
                handlers.current.onError(error instanceof Error ? error.message : String(error));
                return [];
            }
            redoStack.current = [];
            commit(after, undoStack.current);
            const known = new Set(before.pages.flatMap((page) => page.elements.map((element) => element.id)));
            return after.pages
                .flatMap((page) => page.elements.map((element) => element.id))
                .filter((id) => !known.has(id));
        },
        [commit, editable, engine],
    );

    const undo = useCallback(() => {
        const ops = undoStack.current.pop();
        if (ops) commit(engine.apply(shown.current, ops), redoStack.current);
        setHistory({ undo: undoStack.current.length, redo: redoStack.current.length });
    }, [commit, engine]);

    const redo = useCallback(() => {
        const ops = redoStack.current.pop();
        if (ops) commit(engine.apply(shown.current, ops), undoStack.current);
        setHistory({ undo: undoStack.current.length, redo: redoStack.current.length });
    }, [commit, engine]);

    const onServer = useCallback(
        async <T extends Undoable>(work: () => Promise<DocsResponse<T>>) => {
            clearTimeout(timer.current);
            void send();
            for (let tries = 0; tries < 50 && sending.current.length + waiting.current.length > 0; tries += 1) {
                await new Promise((resolve) => setTimeout(resolve, 100));
            }
            const result = await work();
            await reload();
            const back = (result.ok && result.data?.undo) || [];
            if (back.length > 0) {
                undoStack.current.push(back);
                redoStack.current = [];
                setHistory({ undo: undoStack.current.length, redo: 0 });
            }
            return result;
        },
        [reload, send],
    );

    useEcho(`pages.${pageId}`, 'PageDesignEdited', (raw: unknown) => {
        const event = raw as EditedEvent;
        if (event.client === client) return;
        setLastEditor(event.actor_name);
        receive(event.version, event.ops);
    });

    // Events that were sent while the tab slept or was offline are not repeated.
    useEffect(() => {
        const wake = () => {
            if (window.document.visibilityState === 'visible' && sending.current.length === 0) void reload();
        };
        const leave = (event: BeforeUnloadEvent) => {
            if (sending.current.length + waiting.current.length > 0) event.preventDefault();
        };
        window.document.addEventListener('visibilitychange', wake);
        window.addEventListener('online', wake);
        window.addEventListener('beforeunload', leave);
        return () => {
            window.document.removeEventListener('visibilitychange', wake);
            window.removeEventListener('online', wake);
            window.removeEventListener('beforeunload', leave);
        };
    }, [reload]);

    // Leaving for another page of the app still sends what is waiting.
    useEffect(
        () => () => {
            clearTimeout(gapTimer.current);
            clearTimeout(timer.current);
            void send();
        },
        [send],
    );

    useEffect(() => {
        void engine.needFonts(fontsOf(payload.document));
    }, [engine, payload.document]);

    return {
        document,
        version,
        editable,
        run,
        undo,
        redo,
        canUndo: history.undo > 0,
        canRedo: history.redo > 0,
        onServer,
        lastEditor,
    };
}
