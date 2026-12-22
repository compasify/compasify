import { echo, echoIsConfigured } from '@laravel/echo-react';
import { Plugin } from 'prosemirror-state';
import type { EditorView } from 'prosemirror-view';
import { Awareness, applyAwarenessUpdate, encodeAwarenessUpdate, removeAwarenessStates } from 'y-protocols/awareness';
import {
    defaultDeleteFilter,
    defaultProtectedNodes,
    getRelativeSelection,
    redo,
    undo,
    yCursorPlugin,
    ySyncPlugin,
    ySyncPluginKey,
    yUndoPluginKey,
} from 'y-prosemirror';
import * as Y from 'yjs';
import { base64ToBytes, bytesToBase64 } from '@/lib/base64';
import { docsRequest } from '@/lib/docsApi';
import type { EditorCollabMode } from '@/components/editor/extensions/SuggestionMarks';
import { rebaseUnsent, sharesHistory, unsentText } from './mergeUnsentEdits';
import {
    isTransientFailure,
    keepUnsentEdits,
    needsRebase,
    ownUnsentEdits,
    releaseUnsentEdits,
    retryDelay,
    takeUnsentEdits,
    type UnsentDroppedHandler,
} from './unsentEditsDelivery';
import { markUnsent, saveUnsentEdits } from './unsentEditsStore';

export { base64ToBytes, bytesToBase64 };

export type CollabRoomMode = 'page' | 'change_request';

export type CollabConnectionStatus = 'disconnected' | 'connecting' | 'connected' | 'reconnecting' | 'offline';

export interface CollabUserInfo {
    id: number;
    name: string;
    color?: string;
    avatarUrl?: string | null;
}

export interface CollabStateResponse {
    state_b64: string;
    state_vector_b64?: string;
    content_version?: number;
    draft_version?: number;
    can_edit?: boolean;
    can_suggest?: boolean;
    read_only?: boolean;
    read_only_reason?: string | null;
    reason?: string | null;
    require_change_requests?: boolean;
    updated_at?: string;
}

export interface CollabDeltaResponse {
    ok?: boolean;
    resync_required?: boolean;
    canonical_state_b64?: string | null;
    content_version?: number;
    draft_version?: number;
    updated_at?: string;
    change_request_required?: boolean;
}

export interface PageCrdtDeltaPayload {
    page_id: number;
    actor_id: number;
    actor_name?: string;
    update_b64: string;
    content_version?: number;
    updated_at?: string;
    reset?: boolean;
}

export interface PageAwarenessPayload {
    page_id: number;
    actor_id: number;
    awareness_b64: string;
}

export interface ChangeRequestCrdtDeltaPayload {
    change_request_id: number;
    page_id: number;
    actor_id: number;
    update_b64: string;
    draft_version?: number;
    reset?: boolean;
}

export interface YjsBridgeOptions {
    roomMode?: CollabRoomMode;
    pageId: number;
    changeRequestId?: number | null;
    user: CollabUserInfo;
    readOnly?: boolean;
    initialMode?: EditorCollabMode;
    flushDelayMs?: number;
    awarenessThrottleMs?: number;
    onStatusChange?: (status: CollabConnectionStatus) => void;
    onRemoteSynced?: (meta: { contentVersion?: number; draftVersion?: number; updatedAt?: string }) => void;
    onPluginsChange?: (plugins: Plugin[]) => void;
    onReset?: () => void;
    onChangeRequestRequired?: () => void;
    onReadOnly?: (message?: string | null) => void;
    onError?: (message: string) => void;
    /** Fires when the bridge starts or stops holding edits the server has not acknowledged. */
    onUnsentChange?: (hasUnsent: boolean) => void;
    /** Fires with the text of edits the server refused, so it can still be copied. */
    onUnsentDropped?: UnsentDroppedHandler;
}

/** The document at the moment a read-only collaborator sent it as a suggestion. */
export interface SentDocument {
    state: Uint8Array;
    localEdits: number;
}

export interface YjsBridgeInstance {
    ydoc: Y.Doc;
    fragment: Y.XmlFragment;
    awareness: Awareness;
    plugins: Plugin[];
    getStatus: () => CollabConnectionStatus;
    hasUnsent: () => boolean;
    setMode: (mode: EditorCollabMode) => void;
    undo: (view: EditorView) => boolean;
    redo: (view: EditorView) => boolean;
    flushNow: () => Promise<void>;
    resync: () => Promise<void>;
    /** Whether a read-only collaborator has edits that only exist in this editor. */
    hasLocalOnlyEdits: () => boolean;
    captureSent: () => SentDocument;
    /** Treats a captured document as accepted, then loads the state the server built from it. */
    acknowledgeSent: (sent: SentDocument) => Promise<void>;
    destroy: () => void;
}

const REMOTE_ORIGIN = 'compasify-crdt-remote';
const RESYNC_ORIGIN = 'compasify-crdt-resync';

/** How long edits may stay unsent before they are also written to the device. */
const PERSIST_AFTER_MS = 1000;
const PERSIST_DEBOUNCE_MS = 300;
const MAX_IMMEDIATE_REBASES = 3;

const CURSOR_PALETTE = ['#2563eb', '#059669', '#d97706', '#dc2626', '#7c3aed', '#0891b2', '#db2777', '#4f46e5'];

export function pickCollabUserColor(userId: number): string {
    const idx = Math.abs(Math.trunc(userId)) % CURSOR_PALETTE.length;
    return CURSOR_PALETTE[idx] ?? '#2563eb';
}

function buildCursorElement(user: { name?: string; color?: string; mode?: string }): HTMLElement {
    const cursor = document.createElement('span');
    cursor.className = 'collaboration-cursor__caret';
    const color = user.color || '#2563eb';
    cursor.style.borderLeft = `2px solid ${color}`;
    cursor.style.borderRight = '0';
    cursor.style.marginLeft = '-1px';
    cursor.style.marginRight = '-1px';
    cursor.style.position = 'relative';
    cursor.style.pointerEvents = 'none';
    cursor.style.wordBreak = 'normal';

    const label = document.createElement('div');
    label.className = 'collaboration-cursor__label';
    label.style.position = 'absolute';
    label.style.top = '-1.35em';
    label.style.left = '-1px';
    label.style.fontSize = '10px';
    label.style.fontWeight = '600';
    label.style.lineHeight = '1.2';
    label.style.padding = '1px 5px';
    label.style.borderRadius = '4px 4px 4px 0';
    label.style.backgroundColor = color;
    label.style.color = '#ffffff';
    label.style.whiteSpace = 'nowrap';
    label.style.userSelect = 'none';
    label.style.pointerEvents = 'none';
    label.style.zIndex = '20';
    label.textContent = user.name || 'Collaborator';

    cursor.appendChild(label);
    return cursor;
}

interface EchoPrivateChannelLike {
    listen: <T = unknown>(event: string, callback: (payload: T) => void) => EchoPrivateChannelLike;
    stopListening: (event: string, callback?: (payload: unknown) => void) => EchoPrivateChannelLike;
}

export async function createYjsCollabBridge(options: YjsBridgeOptions): Promise<YjsBridgeInstance> {
    const {
        roomMode = 'page',
        pageId,
        changeRequestId = null,
        user,
        readOnly: initialReadOnly = false,
        initialMode = initialReadOnly ? 'viewing' : 'editing',
        flushDelayMs = 300,
        awarenessThrottleMs = 150,
        onStatusChange,
        onRemoteSynced,
        onPluginsChange,
        onReset,
        onChangeRequestRequired,
        onReadOnly,
        onError,
        onUnsentChange,
        onUnsentDropped,
    } = options;

    if (roomMode === 'change_request' && !changeRequestId) {
        throw new Error('changeRequestId is required when roomMode is "change_request"');
    }

    const stateEndpoint =
        roomMode === 'change_request'
            ? `/docs/${pageId}/change-requests/${changeRequestId}/collab/state`
            : `/docs/${pageId}/collab/state`;
    const deltaEndpoint =
        roomMode === 'change_request'
            ? `/docs/${pageId}/change-requests/${changeRequestId}/collab/delta`
            : `/docs/${pageId}/collab/delta`;
    const awarenessEndpoint = roomMode === 'page' ? `/docs/${pageId}/collab/awareness` : null;

    const channelName = roomMode === 'change_request' ? `change-requests.${changeRequestId}` : `pages.${pageId}`;

    let ydoc = new Y.Doc();
    const unsentKey = `${user.id}:${deltaEndpoint}#${ydoc.clientID}`;
    /** What the server is known to hold. The difference with `ydoc` is what is still unsent. */
    let syncedDoc = new Y.Doc();
    let fragment = ydoc.getXmlFragment('prosemirror');
    let awareness = new Awareness(ydoc);
    const userColor = user.color || pickCollabUserColor(user.id);
    let currentMode: EditorCollabMode = initialMode;
    let hasAppliedState = false;

    const setAwarenessUser = (targetAwareness: Awareness, mode: EditorCollabMode) => {
        const prev = (targetAwareness.getLocalState()?.user as Record<string, unknown> | undefined) ?? {};
        targetAwareness.setLocalStateField('user', {
            ...prev,
            id: user.id,
            name: user.name,
            color: userColor,
            avatarUrl: user.avatarUrl ?? null,
            mode,
        });
    };

    // Stock yUndoPlugin calls undoManager.destroy() in view.destroy(), which permanently
    // kills Undo/Redo when TipTap calls registerPlugin()/reconfigure() (e.g. BubbleMenu, mobileEnter).
    // Y.UndoManager already auto-destroys on ydoc.destroy(), so we only detach view listeners here.
    const createSafeYUndoPlugin = () =>
        new Plugin({
            key: yUndoPluginKey,
            state: {
                init: (_config, state) => {
                    const ystate = ySyncPluginKey.getState(state) as { type: Y.XmlFragment };
                    const undoManager = new Y.UndoManager(ystate.type, {
                        trackedOrigins: new Set([ySyncPluginKey]),
                        deleteFilter: (item) => defaultDeleteFilter(item, defaultProtectedNodes),
                        captureTransaction: (tr) => tr.meta.get('addToHistory') !== false,
                    });
                    return {
                        undoManager,
                        prevSel: null as ReturnType<typeof getRelativeSelection> | null,
                        hasUndoOps: undoManager.undoStack.length > 0,
                        hasRedoOps: undoManager.redoStack.length > 0,
                    };
                },
                apply: (_tr, val, oldState, state) => {
                    const ystate = ySyncPluginKey.getState(state) as {
                        binding?: Parameters<typeof getRelativeSelection>[0];
                    };
                    const binding = ystate?.binding;
                    const { undoManager } = val;
                    const hasUndoOps = undoManager.undoStack.length > 0;
                    const hasRedoOps = undoManager.redoStack.length > 0;
                    if (binding) {
                        return {
                            undoManager,
                            prevSel: getRelativeSelection(binding, oldState),
                            hasUndoOps,
                            hasRedoOps,
                        };
                    }
                    if (hasUndoOps !== val.hasUndoOps || hasRedoOps !== val.hasRedoOps) {
                        return { ...val, hasUndoOps, hasRedoOps };
                    }
                    return val;
                },
            },
            view: (view) => {
                const ystate = ySyncPluginKey.getState(view.state) as {
                    binding?: { beforeTransactionSelection?: unknown };
                };
                const undoManager = (yUndoPluginKey.getState(view.state) as { undoManager: Y.UndoManager }).undoManager;
                const onStackAdded = ({ stackItem }: { stackItem: { meta: Map<unknown, unknown> } }) => {
                    const binding = ystate?.binding;
                    if (binding) {
                        const pluginState = yUndoPluginKey.getState(view.state) as { prevSel: unknown };
                        stackItem.meta.set(binding, pluginState?.prevSel);
                    }
                };
                const onStackPopped = ({ stackItem }: { stackItem: { meta: Map<unknown, unknown> } }) => {
                    const binding = ystate?.binding;
                    if (binding) {
                        binding.beforeTransactionSelection =
                            stackItem.meta.get(binding) || binding.beforeTransactionSelection;
                    }
                };
                undoManager.on('stack-item-added', onStackAdded);
                undoManager.on('stack-item-popped', onStackPopped);
                return {
                    destroy: () => {
                        undoManager.off('stack-item-added', onStackAdded);
                        undoManager.off('stack-item-popped', onStackPopped);
                    },
                };
            },
        });

    const buildPlugins = (targetFragment: Y.XmlFragment, targetAwareness: Awareness): Plugin[] => [
        ySyncPlugin(targetFragment),
        yCursorPlugin(targetAwareness, {
            cursorBuilder: (awUser) => buildCursorElement(awUser),
        }),
        createSafeYUndoPlugin(),
    ];

    setAwarenessUser(awareness, currentMode);
    let plugins: Plugin[] = buildPlugins(fragment, awareness);

    let destroyed = false;
    let effectiveReadOnly = initialReadOnly;
    let status: CollabConnectionStatus = 'connecting';
    let pendingUpdates: Uint8Array[] = [];
    let flushTimer: ReturnType<typeof setTimeout> | null = null;
    let retryTimer: ReturnType<typeof setTimeout> | null = null;
    let retryAttempts = 0;
    let inFlightUpdate: Uint8Array | null = null;
    let flushPromise: Promise<void> | null = null;
    let sendAll = false;
    let reportedUnsent = false;
    /** Changes when the document is rebuilt, which makes answers to older requests meaningless. */
    let epoch = 0;
    let needsState = true;
    let discardLocalOnNextState = false;
    let localOnlyEdits = 0;
    let acknowledgedLocalEdits = 0;
    let persistTimer: ReturnType<typeof setTimeout> | null = null;
    let persisted = false;
    let adoptedKeys: string[] = [];
    let adoptedKept = false;

    let pendingAwarenessClients = new Set<number>();
    let awarenessTimer: ReturnType<typeof setTimeout> | null = null;

    const setStatus = (next: CollabConnectionStatus) => {
        if (status === next) return;
        status = next;
        onStatusChange?.(next);
    };

    const hasUnsent = () => inFlightUpdate !== null || pendingUpdates.length > 0;

    const hasLocalOnlyEdits = () => localOnlyEdits !== acknowledgedLocalEdits;

    const syncedState = () => Y.encodeStateAsUpdate(syncedDoc);

    const unsentUpdate = () => ({
        base: syncedState(),
        update: Y.encodeStateAsUpdate(ydoc, Y.encodeStateVector(syncedDoc)),
    });

    const unsentEntry = () => ({
        key: unsentKey,
        userId: user.id,
        stateEndpoint,
        deltaEndpoint,
        ...unsentUpdate(),
    });

    const persistUnsent = () => {
        if (persistTimer) clearTimeout(persistTimer);
        persistTimer = null;
        if (destroyed || effectiveReadOnly || !hasUnsent()) return;
        persisted = true;
        void saveUnsentEdits(unsentEntry());
    };

    const schedulePersist = (delay: number) => {
        if (persistTimer || destroyed) return;
        persistTimer = setTimeout(persistUnsent, delay);
    };

    const reportUnsent = () => {
        const next = hasUnsent();
        if (destroyed || next === reportedUnsent) return;
        reportedUnsent = next;
        markUnsent(unsentKey, next);
        if (next) {
            schedulePersist(PERSIST_AFTER_MS);
        } else {
            if (persistTimer) clearTimeout(persistTimer);
            persistTimer = null;
            if (persisted || adoptedKeys.length > 0) releaseUnsentEdits([unsentKey, ...adoptedKeys]);
            persisted = false;
            adoptedKeys = [];
        }
        onUnsentChange?.(next);
    };

    const dropUnsent = () => {
        const text = unsentText(unsentUpdate());
        pendingUpdates = [];
        inFlightUpdate = null;
        if (text) onUnsentDropped?.(text);
    };

    const scheduleFlush = (delay = flushDelayMs) => {
        if (destroyed || flushTimer || effectiveReadOnly) return;
        flushTimer = setTimeout(() => {
            flushTimer = null;
            void sendQueued();
        }, delay);
    };

    const recover = async () => {
        if (needsState) await fetchAndApplyState();
        if (!needsState) await flushNow();
    };

    const scheduleRetry = () => {
        if (destroyed || retryTimer) return;
        retryAttempts += 1;
        retryTimer = setTimeout(() => {
            retryTimer = null;
            void recover();
        }, retryDelay(retryAttempts));
    };

    const adoptKeptEdits = async (): Promise<void> => {
        const kept = await takeUnsentEdits(user.id, deltaEndpoint);
        if (destroyed) return;
        for (const edits of kept) {
            adoptedKeys.push(edits.key);
            Y.applyUpdate(ydoc, rebaseUnsent(edits, syncedState()));
        }
        if (!hasUnsent() && adoptedKeys.length > 0) {
            releaseUnsentEdits(adoptedKeys);
            adoptedKeys = [];
        }
    };

    const fetchAndApplyState = async (): Promise<void> => {
        if (destroyed) return;
        needsState = true;
        setStatus(status === 'connected' ? 'reconnecting' : 'connecting');
        const res = await docsRequest<CollabStateResponse>('GET', stateEndpoint);
        if (destroyed) return;

        if (!res.ok || !res.data) {
            if (isTransientFailure(res)) {
                setStatus(res.networkError || res.status === 0 ? 'offline' : 'reconnecting');
                scheduleRetry();
            } else {
                setStatus('disconnected');
                if (res.message) onError?.(res.message);
            }
            return;
        }

        const isReadOnly = res.data.read_only === true || res.data.can_edit === false;
        if (isReadOnly) {
            effectiveReadOnly = true;
            onReadOnly?.(res.data.read_only_reason ?? res.data.reason ?? null);
        }
        if (res.data.require_change_requests) {
            onChangeRequestRequired?.();
        }

        if (res.data.state_b64) {
            const bytes = base64ToBytes(res.data.state_b64);
            if (bytes.length > 0) {
                applyFullSnapshot(bytes, discardLocalOnNextState);
            }
        }
        discardLocalOnNextState = false;
        needsState = false;
        retryAttempts = 0;

        onRemoteSynced?.({
            contentVersion: res.data.content_version,
            draftVersion: res.data.draft_version,
            updatedAt: res.data.updated_at,
        });
        setStatus('connected');
        if (!adoptedKept && !effectiveReadOnly) {
            adoptedKept = true;
            await adoptKeptEdits();
        }
    };

    const reloadWithoutLocalEdits = async () => {
        discardLocalOnNextState = true;
        await fetchAndApplyState();
    };

    /** Sends one batch. Edits made meanwhile wait for the next one, so typing does not become a request per letter. */
    const sendQueued = (): Promise<void> => {
        const drain = async () => {
            let rebases = 0;
            let rebased = false;
            do {
                rebased = await sendPending();
                if (rebased) rebases += 1;
                if (rebases >= MAX_IMMEDIATE_REBASES) scheduleRetry();
            } while (
                (sendAll || rebased) &&
                !destroyed &&
                !effectiveReadOnly &&
                pendingUpdates.length > 0 &&
                !retryTimer
            );
        };
        flushPromise ??= drain().finally(() => {
            flushPromise = null;
            sendAll = false;
            if (pendingUpdates.length > 0 && !retryTimer) scheduleFlush();
            reportUnsent();
        });
        return flushPromise;
    };

    /** Sends until nothing is left, or until a failure hands over to the retry timer. */
    const flushNow = (): Promise<void> => {
        sendAll = true;
        return sendQueued();
    };

    /** Returns whether the server asked for the edits to be merged onto a replaced document. */
    const sendPending = async (): Promise<boolean> => {
        if (destroyed || effectiveReadOnly) return false;
        if (flushTimer) {
            clearTimeout(flushTimer);
            flushTimer = null;
        }
        if (pendingUpdates.length === 0) return false;

        const batch = pendingUpdates;
        pendingUpdates = [];
        const merged = batch.length === 1 ? batch[0] : Y.mergeUpdates(batch);
        inFlightUpdate = merged;
        const sentEpoch = epoch;

        const res = await docsRequest<CollabDeltaResponse>('POST', deltaEndpoint, {
            update_b64: bytesToBase64(merged),
        });
        // A rebuild while waiting already queued these edits again on the new document.
        if (destroyed || sentEpoch !== epoch) return false;

        if (needsRebase(res)) {
            await fetchAndApplyState();
            if (sentEpoch === epoch) {
                inFlightUpdate = null;
                pendingUpdates = [unsentUpdate().update];
            }
            return true;
        }

        if (res.status === 409 && res.data?.change_request_required) {
            dropUnsent();
            effectiveReadOnly = true;
            setStatus('connected');
            onChangeRequestRequired?.();
            return false;
        }

        if (!res.ok && isTransientFailure(res)) {
            inFlightUpdate = null;
            pendingUpdates = [merged, ...pendingUpdates];
            setStatus(res.networkError || res.status === 0 ? 'offline' : 'reconnecting');
            scheduleRetry();
            persistUnsent();
            return false;
        }

        if (!res.ok) {
            dropUnsent();
            if (res.status === 403) {
                effectiveReadOnly = true;
                onReadOnly?.(res.message);
            } else if (res.message) {
                onError?.(res.message);
            }
            await reloadWithoutLocalEdits();
            return false;
        }

        inFlightUpdate = null;
        Y.applyUpdate(syncedDoc, merged);
        retryAttempts = 0;
        setStatus('connected');

        if (res.data?.resync_required && res.data.canonical_state_b64) {
            const canonical = base64ToBytes(res.data.canonical_state_b64);
            if (canonical.length > 0) {
                applyFullSnapshot(canonical);
            }
        }

        onRemoteSynced?.({
            contentVersion: res.data?.content_version,
            draftVersion: res.data?.draft_version,
            updatedAt: res.data?.updated_at,
        });
        return false;
    };

    const flushAwareness = async () => {
        if (destroyed || !awarenessEndpoint || pendingAwarenessClients.size === 0) {
            pendingAwarenessClients.clear();
            return;
        }
        const clients = Array.from(pendingAwarenessClients);
        pendingAwarenessClients.clear();

        const update = encodeAwarenessUpdate(awareness, clients);
        const awarenessB64 = bytesToBase64(update);
        if (!awarenessB64) return;

        await docsRequest('POST', awarenessEndpoint, {
            awareness_b64: awarenessB64,
        });
    };

    const handleDocUpdate = (update: Uint8Array, origin: unknown) => {
        if (destroyed) return;
        if (origin === REMOTE_ORIGIN || origin === RESYNC_ORIGIN) return;
        if (effectiveReadOnly) {
            localOnlyEdits += 1;
            return;
        }

        pendingUpdates.push(update);
        reportUnsent();
        if (persisted) schedulePersist(PERSIST_DEBOUNCE_MS);
        scheduleFlush();
    };

    const handleAwarenessUpdate = (
        changes: { added: number[]; updated: number[]; removed: number[] },
        origin: unknown,
    ) => {
        if (destroyed || !awarenessEndpoint) return;
        if (origin === REMOTE_ORIGIN) return;

        for (const id of changes.added) pendingAwarenessClients.add(id);
        for (const id of changes.updated) pendingAwarenessClients.add(id);
        for (const id of changes.removed) pendingAwarenessClients.add(id);

        if (!awarenessTimer) {
            awarenessTimer = setTimeout(() => {
                awarenessTimer = null;
                void flushAwareness();
            }, awarenessThrottleMs);
        }
    };

    function applyFullSnapshot(bytes: Uint8Array, discardLocal = false) {
        if (destroyed) return;
        const firstState = !hasAppliedState;
        hasAppliedState = true;

        if (!discardLocal && sharesHistory(syncedState(), bytes)) {
            Y.applyUpdate(syncedDoc, bytes);
            Y.applyUpdate(ydoc, bytes, RESYNC_ORIGIN);
            if (!firstState) onReset?.();
            return;
        }

        const hasLocal = !discardLocal && (hasUnsent() || hasLocalOnlyEdits());
        const rebased = hasLocal ? rebaseUnsent(unsentUpdate(), bytes) : null;

        epoch += 1;
        inFlightUpdate = null;
        pendingUpdates = [];
        syncedDoc.destroy();
        syncedDoc = new Y.Doc();
        Y.applyUpdate(syncedDoc, bytes);

        if (onPluginsChange) {
            ydoc.off('update', handleDocUpdate);
            awareness.off('update', handleAwarenessUpdate);
            try {
                removeAwarenessStates(awareness, [ydoc.clientID], 'local-reset');
            } catch {
                // ignore during reset
            }
            awareness.destroy();
            ydoc.destroy();

            const nextDoc = new Y.Doc();
            const nextFragment = nextDoc.getXmlFragment('prosemirror');
            Y.applyUpdate(nextDoc, bytes, RESYNC_ORIGIN);

            const nextAwareness = new Awareness(nextDoc);
            setAwarenessUser(nextAwareness, currentMode);
            nextDoc.on('update', handleDocUpdate);
            nextAwareness.on('update', handleAwarenessUpdate);

            ydoc = nextDoc;
            fragment = nextFragment;
            awareness = nextAwareness;
            plugins = buildPlugins(nextFragment, nextAwareness);
        } else {
            ydoc.transact(() => {
                if (fragment.length > 0) {
                    fragment.delete(0, fragment.length);
                }
            }, RESYNC_ORIGIN);
            Y.applyUpdate(ydoc, bytes, RESYNC_ORIGIN);
        }

        // A local origin puts the edits back in the outgoing queue.
        if (rebased) Y.applyUpdate(ydoc, rebased);
        onPluginsChange?.(plugins);
        reportUnsent();
        onReset?.();
    }

    const applyRemoteUpdate = (bytes: Uint8Array) => {
        Y.applyUpdate(syncedDoc, bytes);
        Y.applyUpdate(ydoc, bytes, REMOTE_ORIGIN);
        hasAppliedState = true;
        // An earlier broadcast was missed, so this one cannot be shown until the full state arrives.
        if (syncedDoc.store.pendingStructs && !needsState) void fetchAndApplyState();
    };

    ydoc.on('update', handleDocUpdate);
    awareness.on('update', handleAwarenessUpdate);

    // Subscribe to Reverb private channel without calling echo().leave() on destroy
    // so sibling PresenceSyncBar / Show.tsx listeners remain intact.
    let echoChannel: EchoPrivateChannelLike | null = null;
    const handlePageDeltaBroadcast = (payload: PageCrdtDeltaPayload) => {
        if (destroyed || !payload.update_b64) return;
        const bytes = base64ToBytes(payload.update_b64);
        if (bytes.length > 0) {
            if (payload.reset) {
                applyFullSnapshot(bytes);
            } else {
                applyRemoteUpdate(bytes);
            }
            onRemoteSynced?.({
                contentVersion: payload.content_version,
                updatedAt: payload.updated_at,
            });
        }
    };

    const handleAwarenessBroadcast = (payload: PageAwarenessPayload) => {
        if (destroyed) return;
        if (payload.actor_id === user.id || !payload.awareness_b64) return;
        const bytes = base64ToBytes(payload.awareness_b64);
        if (bytes.length > 0) {
            applyAwarenessUpdate(awareness, bytes, REMOTE_ORIGIN);
        }
    };

    const handleCrDeltaBroadcast = (payload: ChangeRequestCrdtDeltaPayload) => {
        if (destroyed || !payload.update_b64) return;
        const bytes = base64ToBytes(payload.update_b64);
        if (bytes.length > 0) {
            if (payload.reset) {
                applyFullSnapshot(bytes);
            } else {
                applyRemoteUpdate(bytes);
            }
            onRemoteSynced?.({
                draftVersion: payload.draft_version,
            });
        }
    };

    if (echoIsConfigured()) {
        try {
            const ch = echo().private(channelName) as unknown as EchoPrivateChannelLike;
            echoChannel = ch;
            if (roomMode === 'change_request') {
                ch.listen<ChangeRequestCrdtDeltaPayload>('.ChangeRequestCrdtDeltaBroadcast', handleCrDeltaBroadcast);
            } else {
                ch.listen<PageCrdtDeltaPayload>(
                    '.PageCrdtDeltaBroadcast',
                    handlePageDeltaBroadcast,
                ).listen<PageAwarenessPayload>('.PageAwarenessBroadcast', handleAwarenessBroadcast);
            }
        } catch {
            // Echo unavailable; HTTP sync still works cleanly
        }
    }

    let stopWatchingConnection: (() => void) | null = null;
    if (echoIsConfigured()) {
        try {
            let dropped = false;
            stopWatchingConnection = echo().connector.onConnectionChange((next) => {
                if (next !== 'connected') {
                    dropped = true;
                } else if (dropped) {
                    // Broadcasts sent while the socket was down are gone, so load what they carried.
                    dropped = false;
                    void fetchAndApplyState();
                }
            });
        } catch {
            // Echo unavailable; HTTP sync still works cleanly
        }
    }

    const handleOnline = () => {
        if (retryTimer) clearTimeout(retryTimer);
        retryTimer = null;
        void recover();
    };
    if (typeof window !== 'undefined') {
        window.addEventListener('online', handleOnline);
        window.addEventListener('pagehide', persistUnsent);
    }

    ownUnsentEdits(unsentKey);
    await fetchAndApplyState();

    const destroy = () => {
        if (destroyed) return;
        const entry = hasUnsent() && !effectiveReadOnly ? unsentEntry() : null;
        destroyed = true;
        markUnsent(unsentKey, false);
        if (entry) keepUnsentEdits(entry, onUnsentDropped);
        // The entry above already contains the edits adopted from earlier visits.
        releaseUnsentEdits(entry ? adoptedKeys : [unsentKey, ...adoptedKeys]);

        stopWatchingConnection?.();
        if (typeof window !== 'undefined') {
            window.removeEventListener('online', handleOnline);
            window.removeEventListener('pagehide', persistUnsent);
        }
        if (persistTimer) clearTimeout(persistTimer);
        if (flushTimer) {
            clearTimeout(flushTimer);
            flushTimer = null;
        }
        if (retryTimer) {
            clearTimeout(retryTimer);
            retryTimer = null;
        }
        if (awarenessTimer) {
            clearTimeout(awarenessTimer);
            awarenessTimer = null;
        }

        ydoc.off('update', handleDocUpdate);
        awareness.off('update', handleAwarenessUpdate);

        try {
            removeAwarenessStates(awareness, [ydoc.clientID], 'local-destroy');
        } catch {
            // ignore during teardown
        }

        if (echoChannel) {
            try {
                if (roomMode === 'change_request') {
                    echoChannel.stopListening('.ChangeRequestCrdtDeltaBroadcast');
                } else {
                    echoChannel.stopListening('.PageCrdtDeltaBroadcast').stopListening('.PageAwarenessBroadcast');
                }
            } catch {
                // ignore during teardown
            }
        }

        awareness.destroy();
        ydoc.destroy();
        syncedDoc.destroy();
        setStatus('disconnected');
    };

    return {
        get ydoc() {
            return ydoc;
        },
        get fragment() {
            return fragment;
        },
        get awareness() {
            return awareness;
        },
        get plugins() {
            return plugins;
        },
        getStatus: () => status,
        hasUnsent,
        setMode: (mode: EditorCollabMode) => {
            if (destroyed) return;
            currentMode = mode;
            setAwarenessUser(awareness, mode);
        },
        undo: (view: EditorView) => undo(view.state),
        redo: (view: EditorView) => redo(view.state),
        flushNow,
        resync: fetchAndApplyState,
        hasLocalOnlyEdits,
        captureSent: () => ({ state: Y.encodeStateAsUpdate(ydoc), localEdits: localOnlyEdits }),
        acknowledgeSent: async (sent) => {
            if (destroyed) return;
            Y.applyUpdate(syncedDoc, sent.state);
            acknowledgedLocalEdits = sent.localEdits;
            await fetchAndApplyState();
        },
        destroy,
    };
}

export { undo as yjsUndo, redo as yjsRedo };
