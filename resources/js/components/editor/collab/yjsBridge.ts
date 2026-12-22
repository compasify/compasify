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
import { docsRequest } from '@/lib/docsApi';
import type { EditorCollabMode } from '@/components/editor/extensions/SuggestionMarks';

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
}

export interface YjsBridgeInstance {
    ydoc: Y.Doc;
    fragment: Y.XmlFragment;
    awareness: Awareness;
    plugins: Plugin[];
    getStatus: () => CollabConnectionStatus;
    setMode: (mode: EditorCollabMode) => void;
    undo: (view: EditorView) => boolean;
    redo: (view: EditorView) => boolean;
    flushNow: () => Promise<void>;
    resync: () => Promise<void>;
    destroy: () => void;
}

const REMOTE_ORIGIN = 'compasify-crdt-remote';
const RESYNC_ORIGIN = 'compasify-crdt-resync';

const CURSOR_PALETTE = ['#2563eb', '#059669', '#d97706', '#dc2626', '#7c3aed', '#0891b2', '#db2777', '#4f46e5'];

export function pickCollabUserColor(userId: number): string {
    const idx = Math.abs(Math.trunc(userId)) % CURSOR_PALETTE.length;
    return CURSOR_PALETTE[idx] ?? '#2563eb';
}

export function bytesToBase64(bytes: Uint8Array): string {
    if (bytes.length === 0) return '';
    const chunkSize = 0x8000;
    const chunks: string[] = [];
    for (let i = 0; i < bytes.length; i += chunkSize) {
        const slice = bytes.subarray(i, i + chunkSize);
        chunks.push(String.fromCharCode(...slice));
    }
    return btoa(chunks.join(''));
}

export function base64ToBytes(b64: string): Uint8Array {
    if (!b64) return new Uint8Array(0);
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i += 1) {
        bytes[i] = bin.charCodeAt(i);
    }
    return bytes;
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
        flushDelayMs = 120,
        awarenessThrottleMs = 150,
        onStatusChange,
        onRemoteSynced,
        onPluginsChange,
        onReset,
        onChangeRequestRequired,
        onReadOnly,
        onError,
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
    let flushing = false;

    let pendingAwarenessClients = new Set<number>();
    let awarenessTimer: ReturnType<typeof setTimeout> | null = null;

    const setStatus = (next: CollabConnectionStatus) => {
        if (status === next) return;
        status = next;
        onStatusChange?.(next);
    };

    const scheduleFlush = (delay = flushDelayMs) => {
        if (destroyed || flushTimer || effectiveReadOnly) return;
        flushTimer = setTimeout(() => {
            flushTimer = null;
            void flushNow();
        }, delay);
    };

    const scheduleRetry = () => {
        if (destroyed || retryTimer || effectiveReadOnly) return;
        retryAttempts += 1;
        const backoff = Math.min(10000, 400 * 2 ** Math.min(retryAttempts - 1, 5));
        retryTimer = setTimeout(() => {
            retryTimer = null;
            void flushNow();
        }, backoff);
    };

    const fetchAndApplyState = async (): Promise<void> => {
        if (destroyed) return;
        setStatus(status === 'connected' ? 'reconnecting' : 'connecting');
        const res = await docsRequest<CollabStateResponse>('GET', stateEndpoint);
        if (destroyed) return;

        if (!res.ok || !res.data) {
            if (res.networkError || res.status === 0) {
                setStatus('offline');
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
                applyFullSnapshot(bytes);
            }
        }

        onRemoteSynced?.({
            contentVersion: res.data.content_version,
            draftVersion: res.data.draft_version,
            updatedAt: res.data.updated_at,
        });
        setStatus('connected');
    };

    const flushNow = async (): Promise<void> => {
        if (destroyed || flushing || effectiveReadOnly) return;
        if (flushTimer) {
            clearTimeout(flushTimer);
            flushTimer = null;
        }
        if (pendingUpdates.length === 0) return;

        flushing = true;
        const batch = pendingUpdates;
        pendingUpdates = [];
        const merged = batch.length === 1 ? batch[0] : Y.mergeUpdates(batch);

        try {
            const res = await docsRequest<CollabDeltaResponse>('POST', deltaEndpoint, {
                update_b64: bytesToBase64(merged),
            });
            if (destroyed) return;

            if (res.status === 409 && res.data?.change_request_required) {
                effectiveReadOnly = true;
                pendingUpdates = [];
                setStatus('connected');
                onChangeRequestRequired?.();
                return;
            }

            if (res.status === 403) {
                effectiveReadOnly = true;
                pendingUpdates = [];
                onReadOnly?.(res.message);
                await fetchAndApplyState();
                return;
            }

            if (!res.ok) {
                if (res.networkError || res.status === 0 || res.status >= 500) {
                    pendingUpdates = [merged, ...pendingUpdates];
                    setStatus(res.networkError || res.status === 0 ? 'offline' : 'reconnecting');
                    scheduleRetry();
                    return;
                }
                if (res.message) onError?.(res.message);
                await fetchAndApplyState();
                return;
            }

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
        } finally {
            flushing = false;
            if (!destroyed && pendingUpdates.length > 0 && !retryTimer) {
                scheduleFlush(flushDelayMs);
            }
        }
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
        if (effectiveReadOnly) return;

        pendingUpdates.push(update);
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

    function applyFullSnapshot(bytes: Uint8Array) {
        if (destroyed) return;
        if (!hasAppliedState && fragment.length === 0) {
            Y.applyUpdate(ydoc, bytes, RESYNC_ORIGIN);
            hasAppliedState = true;
            return;
        }

        if (flushTimer) {
            clearTimeout(flushTimer);
            flushTimer = null;
        }
        if (retryTimer) {
            clearTimeout(retryTimer);
            retryTimer = null;
        }
        pendingUpdates = [];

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
            hasAppliedState = true;
            onPluginsChange(plugins);
        } else {
            const localSv = Y.decodeStateVector(Y.encodeStateVector(ydoc));
            const decoded = Y.decodeUpdate(bytes);
            const hasOverlap = decoded.structs.some((s) => (localSv.get(s.id.client) ?? 0) > s.id.clock);

            if (!hasOverlap && fragment.length > 0) {
                ydoc.transact(() => {
                    if (fragment.length > 0) {
                        fragment.delete(0, fragment.length);
                    }
                }, RESYNC_ORIGIN);
            }
            Y.applyUpdate(ydoc, bytes, RESYNC_ORIGIN);
            hasAppliedState = true;
        }

        onReset?.();
    }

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
                Y.applyUpdate(ydoc, bytes, REMOTE_ORIGIN);
                hasAppliedState = true;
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
                Y.applyUpdate(ydoc, bytes, REMOTE_ORIGIN);
                hasAppliedState = true;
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

    await fetchAndApplyState();

    const destroy = () => {
        if (destroyed) return;
        destroyed = true;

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
        setMode: (mode: EditorCollabMode) => {
            if (destroyed) return;
            currentMode = mode;
            setAwarenessUser(awareness, mode);
        },
        undo: (view: EditorView) => undo(view.state),
        redo: (view: EditorView) => redo(view.state),
        flushNow,
        resync: fetchAndApplyState,
        destroy,
    };
}

export { undo as yjsUndo, redo as yjsRedo };
