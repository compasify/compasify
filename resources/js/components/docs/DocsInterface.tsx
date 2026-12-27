import { echo, echoIsConfigured, useEcho } from '@laravel/echo-react';
import { CloudAlert, FileDown, FileUp, History } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { EmptyState } from '@/components/empty/EmptyState';
import { type InterfaceComments, InterfaceEditor } from '@/components/interface-design/InterfaceEditor';
import { InterfaceVersions } from '@/components/interface-design/InterfaceVersions';
import { Button } from '@/components/ui/button';
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/i18n';
import { pickCollabUserColor } from '@/components/editor/collab/yjsBridge';
import { publishedRevision } from '@/lib/interface-design/libraries';
import { MAX_INTERFACE_BYTES, saveInterface, SCREENS, type ScreenKey } from '@/lib/interface-design/file';
import { type DesignRoom, openRoom } from '@/lib/interface-design/room';
import { type InterfaceSession, openSession } from '@/lib/interface-design/session';
import { apiRequest } from '@/lib/http';
import { download, fileName } from '@/lib/whiteboard/export';
import type { PageFileAction } from './PageHeader';
import type { SyncStatus } from './PresenceSyncBar';

const SAVE_DELAY = 2000;
const RETRY_AFTER = 5000;
/** How long the one who saves may take to tell the others which version it wrote. */
const SETTLE_AFTER = 3000;
const newTabName = () => Math.random().toString(36).slice(2) + Date.now().toString(36);

type SaveState = 'saved' | 'saving' | 'error' | 'conflict';
const HEADER_STATUS: Record<SaveState, SyncStatus> = {
    saved: 'saved',
    saving: 'saving',
    error: 'blocked',
    conflict: 'conflict',
};

/** Where someone was looking, kept when the design opens again. */
interface View {
    page: string;
    panX: number;
    panY: number;
    zoom: number;
}
interface Opened {
    session: InterfaceSession;
    version: number;
    /** Made here and not saved yet: an imported file, or the first screen of a new design. */
    isNew: boolean;
    /** Takes the place of a design others may have open, who then move on to this one. */
    replaces: boolean;
    view: View | null;
}

interface Props {
    pageId: number;
    title: string;
    editable: boolean;
    userId: number;
    userName: string;
    comments: InterfaceComments;
    onStatusChange: (status: SyncStatus) => void;
    /** For the page menu, which holds import, download and versions. */
    onFileActions: (actions: PageFileAction[]) => void;
}

function addFirstScreen({ editor }: InterfaceSession): boolean {
    const url = new URL(window.location.href);
    const screen = SCREENS[url.searchParams.get('screen') as ScreenKey];
    if (!screen) return false;
    url.searchParams.delete('screen');
    window.history.replaceState(window.history.state, '', url);
    editor.createShape('FRAME', 0, 0, screen.width, screen.height, undefined, screen.name);
    editor.clearSelection();
    return true;
}

/** The interface design of a docs page. The whole `.fig` file is read when it opens and written on each save. */
export function DocsInterface(props: Props) {
    const { t } = useTranslation();
    const { pageId, editable, userName } = props;
    const [opened, setOpened] = useState<Opened | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [request, setRequest] = useState<{ view: View | null; replaces?: boolean }>({ view: null });

    useEffect(() => {
        let active = true;
        setError(null);
        const open = async () => {
            const res = await apiRequest<{ version: number; file_url: string | null }>(`/docs/${pageId}/interface`);
            if (!res.data || !res.ok) throw new Error(res.error ?? '');
            const { version, file_url } = res.data;
            let file: File | null = null;
            if (file_url) {
                const answer = await fetch(file_url, { credentials: 'same-origin' });
                if (!answer.ok) throw new Error(t('interface.file.openFailed'));
                file = new File([await answer.blob()], 'design.fig');
            }
            const session = await openSession(file, { editable, userName });
            if (!active) {
                session.dispose();
                return;
            }
            setOpened({
                session,
                version,
                isNew: version === 0 && editable && addFirstScreen(session),
                replaces: request.replaces ?? false,
                view: request.view,
            });
        };
        open().catch((reason: unknown) => {
            console.error(reason);
            if (active) setError(t('interface.file.openFailed'));
        });
        return () => {
            active = false;
        };
        // The name is only written into comments; a new one does not open the design again.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [pageId, editable, request]);

    if (error !== null)
        return (
            <EmptyState
                variant="board"
                title={t('errors.serverErrorTitle')}
                description={error}
                actionLabel={t('docs.blocked.retry')}
                onAction={() => setRequest({ view: null })}
            />
        );
    if (!opened)
        return (
            <div className="relative min-h-0 w-full flex-1" role="status">
                <Skeleton className="absolute inset-0 rounded-none" />
                <p className="absolute inset-0 grid place-items-center text-sm text-[var(--text-secondary)]">
                    {t('interface.file.opening')}
                </p>
            </div>
        );
    return (
        <OpenInterface
            key={opened.session.id}
            {...props}
            opened={opened}
            onReplace={setOpened}
            onReload={(view, replaces) => {
                setOpened(null);
                setRequest({ view, replaces });
            }}
        />
    );
}

function LiveRoom({ pageId, onNews }: { pageId: number; onNews: () => void }) {
    useEcho(`pages.${pageId}`, 'PageInterfaceRoomChanged', onNews, [onNews]);
    return null;
}

function OpenInterface({
    pageId,
    title,
    editable,
    userId,
    userName,
    comments,
    onStatusChange,
    onFileActions,
    opened,
    onReplace,
    onReload,
}: Props & {
    opened: Opened;
    onReplace: (opened: Opened) => void;
    onReload: (view: View | null, replaces?: boolean) => void;
}) {
    const { t } = useTranslation();
    const { session, isNew, replaces, view } = opened;
    const { editor } = session;
    const [saveState, setSaveState] = useState<SaveState>('saved');
    const [room, setRoom] = useState<DesignRoom | null>(null);
    const [working, setWorking] = useState(false);
    const [pending, setPending] = useState<File | null>(null);
    const [versionsOpen, setVersionsOpen] = useState(false);
    const [failed, setFailed] = useState(false);

    const picker = useRef<HTMLInputElement>(null);
    const current = useRef<DesignRoom | null>(null);
    const hasReplaced = useRef(false);
    const timer = useRef<number | undefined>(undefined);
    const running = useRef<Promise<void> | null>(null);
    const stopped = useRef(false);
    const mounted = useRef(true);
    const name = useRef(title);
    name.current = title;

    const save = useCallback((): Promise<void> => {
        window.clearTimeout(timer.current);
        timer.current = undefined;
        const run = async () => {
            const room = current.current;
            while (room && !stopped.current && room.writes && !room.isSaved) {
                const counts = room.counts();
                const { version } = room;
                let result: Awaited<ReturnType<typeof saveInterface>>;
                try {
                    result = await saveInterface(pageId, {
                        file: new Blob([await session.write(name.current)]),
                        version,
                        text: session.text(),
                        client: room.me,
                        library: publishedRevision(editor, pageId),
                        replaces: isNew && !hasReplaced.current,
                    });
                } catch (reason) {
                    console.error(reason);
                    result = { ok: false, status: 0, version: null, message: null };
                }
                if (result.ok && result.version !== null) {
                    hasReplaced.current = true;
                    room.saved(counts, result.version);
                    continue;
                }
                if (result.status === 409) {
                    // Whoever saved before may still be about to say so.
                    await new Promise((resolve) => window.setTimeout(resolve, SETTLE_AFTER));
                    if (room.version !== version) continue;
                    stopped.current = true;
                }
                if (!mounted.current) return;
                setSaveState(stopped.current ? 'conflict' : 'error');
                if (!stopped.current) timer.current = window.setTimeout(() => void save(), RETRY_AFTER);
                return;
            }
            if (mounted.current && !stopped.current && (!room || room.isSaved)) setSaveState('saved');
        };
        running.current ??= run().finally(() => {
            running.current = null;
        });
        return running.current;
    }, [pageId, session, editor, isNew]);

    const viewNow = useRef((): View => {
        const { currentPageId, panX, panY, zoom } = editor.state;
        return { page: currentPageId, panX, panY, zoom };
    }).current;

    const reload = useRef(onReload);
    reload.current = onReload;
    const person = useRef({ name: userName, color: pickCollabUserColor(userId) });
    useEffect(() => {
        mounted.current = true;
        const changed = () => {
            const room = current.current;
            if (!room || !mounted.current || stopped.current) return;
            if (room.isSaved) {
                if (!running.current) setSaveState('saved');
                return;
            }
            setSaveState((now) => (now === 'error' ? now : 'saving'));
            if (!room.writes || timer.current !== undefined) return;
            timer.current = window.setTimeout(() => void save(), SAVE_DELAY);
        };
        const open = openRoom(session, pageId, {
            me: newTabName(),
            editable,
            user: person.current,
            version: opened.version,
            isNew,
            isLive: () => echoIsConfigured() && echo().connectionStatus() === 'connected',
            onChange: changed,
            onReplaced: () => {
                stopped.current = true;
                if (mounted.current) reload.current(viewNow());
            },
        });
        current.current = open;
        setRoom(open);
        let entering: number | undefined;
        const enter = async () => {
            const answer = await open.enter(replaces);
            if (!mounted.current || current.current !== open) return;
            if (answer === 'outdated') {
                stopped.current = true;
                reload.current(viewNow());
            } else if (answer === 'failed') {
                if (editable && !open.isSaved) setSaveState('error');
                entering = window.setTimeout(() => void enter(), RETRY_AFTER);
            }
        };
        void enter();

        const warn = (event: BeforeUnloadEvent) => {
            if (editable && !stopped.current && !open.isSaved) event.preventDefault();
        };
        const goodbye = () => open.dispose();
        window.addEventListener('beforeunload', warn);
        window.addEventListener('pagehide', goodbye);
        return () => {
            mounted.current = false;
            window.removeEventListener('beforeunload', warn);
            window.removeEventListener('pagehide', goodbye);
            window.clearTimeout(timer.current);
            window.clearTimeout(entering);
            // The last edits are written before the design is let go.
            void save().finally(() => {
                open.dispose();
                session.dispose();
            });
        };
        // One room for as long as this design is open.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [session, pageId, editable, save]);

    useEffect(() => void session.libraries.load(), [session]);
    useEffect(() => onStatusChange(HEADER_STATUS[saveState]), [saveState, onStatusChange]);

    const onNews = useCallback(() => current.current?.listen(), []);

    /** Whether everything drawn is safe on the server, so the design may be replaced. */
    const saveAll = async () => {
        await save();
        const until = Date.now() + RETRY_AFTER;
        // Someone else in the room may be the one who writes it.
        while (!room?.isSaved && Date.now() < until) await new Promise((resolve) => window.setTimeout(resolve, 200));
        const isSaved = room?.isSaved ?? false;
        if (!isSaved) toast.error(t('interface.file.saveFirst'));
        return isSaved;
    };

    const importFile = async (file: File) => {
        setPending(null);
        setWorking(true);
        try {
            const next = await openSession(file, { editable, userName });
            // What was drawn until now is saved first, so the history keeps it.
            if (!(await saveAll())) {
                next.dispose();
                setWorking(false);
                return;
            }
            stopped.current = true;
            onReplace({
                session: next,
                version: room?.version ?? opened.version,
                isNew: true,
                replaces: true,
                view: null,
            });
            toast.success(t('interface.file.imported'));
        } catch (reason) {
            console.error(reason);
            toast.error(t('interface.file.unreadable', { name: file.name }));
            setWorking(false);
        }
    };

    const chooseFile = (file: File) => {
        if (file.size > MAX_INTERFACE_BYTES) {
            toast.error(t('interface.file.tooLarge', { size: MAX_INTERFACE_BYTES / 1024 / 1024 }));
            return;
        }
        const isBlank = editor.graph.getPages().every((page) => page.childIds.length === 0);
        if (isBlank) void importFile(file);
        else setPending(file);
    };

    const downloadFile = async () => {
        setWorking(true);
        try {
            download(new Blob([await session.write(title)]), fileName(title, 'fig'));
        } catch (reason) {
            console.error(reason);
            toast.error(t('interface.export.failed'));
        } finally {
            setWorking(false);
        }
    };

    const files = useRef({ downloadFile });
    files.current = { downloadFile };
    useEffect(() => {
        const actions: PageFileAction[] = [
            {
                key: 'download',
                label: t('interface.file.download'),
                icon: FileDown,
                disabled: working,
                isExport: true,
                onSelect: () => void files.current.downloadFile(),
            },
            {
                key: 'versions',
                label: t('interface.versions.title'),
                icon: History,
                onSelect: () => setVersionsOpen(true),
            },
        ];
        if (editable)
            actions.unshift({
                key: 'import',
                label: t('interface.file.import'),
                icon: FileUp,
                disabled: working,
                onSelect: () => picker.current?.click(),
            });
        onFileActions(actions);
        return () => onFileActions([]);
    }, [working, editable, onFileActions, t]);

    return (
        <div className="flex min-h-0 flex-1 flex-col" data-testid="docs-interface">
            {echoIsConfigured() && <LiveRoom pageId={pageId} onNews={onNews} />}
            {saveState === 'error' && (
                <div
                    role="alert"
                    className="flex shrink-0 items-center gap-2 border-b border-[var(--border-default)] bg-[var(--danger-bg)] px-3 py-2 text-sm text-[var(--danger-fg)]"
                >
                    <CloudAlert className="h-4 w-4 shrink-0" />
                    {t('interface.file.saveFailed')}
                </div>
            )}
            {saveState === 'conflict' && (
                <div
                    role="alert"
                    className="flex shrink-0 flex-wrap items-center gap-2 border-b border-[var(--border-default)] bg-[var(--warning-bg)] px-3 py-2 text-sm text-[var(--warning-fg)]"
                >
                    <CloudAlert className="h-4 w-4 shrink-0" />
                    <span className="min-w-0 flex-1">{t('interface.file.conflict')}</span>
                    <Button type="button" variant="outline" size="sm" onClick={() => void downloadFile()}>
                        {t('interface.file.keepCopy')}
                    </Button>
                    <Button type="button" size="sm" onClick={() => onReload(viewNow())}>
                        {t('interface.file.openNewer')}
                    </Button>
                </div>
            )}
            {failed ? (
                <EmptyState title={t('errors.serverErrorTitle')} description={t('interface.file.openFailed')} />
            ) : (
                <InterfaceEditor
                    session={session}
                    pageId={pageId}
                    title={title}
                    editable={editable}
                    view={view}
                    room={room}
                    comments={comments}
                    onFailed={(reason) => {
                        console.error(reason);
                        setFailed(true);
                    }}
                />
            )}
            <input
                ref={picker}
                type="file"
                accept=".fig"
                className="hidden"
                data-testid="interface-file"
                onChange={(event) => {
                    const file = event.target.files?.[0];
                    event.target.value = '';
                    if (file) chooseFile(file);
                }}
            />
            <ConfirmDialog
                open={pending !== null}
                onOpenChange={(open) => !open && setPending(null)}
                title={t('interface.file.replaceTitle')}
                description={t('interface.file.replaceDesc')}
                confirmLabel={t('interface.file.replace')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => pending && void importFile(pending)}
            />
            <InterfaceVersions
                pageId={pageId}
                title={title}
                editable={editable}
                open={versionsOpen}
                onClose={() => setVersionsOpen(false)}
                beforeRestore={saveAll}
                onRestored={() => {
                    stopped.current = true;
                    onReload(null, true);
                }}
            />
        </div>
    );
}
