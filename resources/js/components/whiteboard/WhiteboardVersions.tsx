import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import { readElements } from '@/lib/whiteboard/elements';
import { pictureOf } from '@/lib/whiteboard/export';
import type { WhiteboardIssue, WhiteboardPerson } from '@/types/whiteboard';

interface Version {
    id: number;
    saved_at: string;
    saved_by: WhiteboardPerson | null;
    items: number;
}

/** Earlier states of the board, with a look at each before it is brought back. */
export function VersionsPanel({
    roomId,
    issues,
    canRestore,
    onRestore,
}: {
    roomId: number;
    issues: Map<number, WhiteboardIssue>;
    canRestore: boolean;
    onRestore: (id: number) => Promise<boolean>;
}) {
    const { t, locale } = useTranslation();
    const [versions, setVersions] = useState<Version[] | null>(null);
    const [failed, setFailed] = useState(false);
    const [open, setOpen] = useState<Version | null>(null);
    useEffect(() => {
        let active = true;
        void apiRequest<{ versions: Version[] }>(`/whiteboard-rooms/${roomId}/versions`).then((res) => {
            if (!active) return;
            setVersions(res.data?.versions ?? []);
            setFailed(!res.ok);
        });
        return () => {
            active = false;
        };
    }, [roomId]);
    const when = (version: Version) =>
        new Date(version.saved_at).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' });
    if (!versions) return <Skeleton className="h-24 w-full" />;
    return (
        <>
            {versions.length === 0 && (
                <p className="text-sm text-[var(--text-muted)]">
                    {t(failed ? 'errors.serverErrorTitle' : 'whiteboardHub.versions.none')}
                </p>
            )}
            <ul className="space-y-1">
                {versions.map((version, i) => (
                    <li key={version.id}>
                        <button
                            type="button"
                            onClick={() => setOpen(version)}
                            className="w-full cursor-pointer rounded-md p-2 text-left text-sm hover:bg-[var(--bg-hover)]"
                            data-testid="whiteboard-version"
                        >
                            <span className="block font-medium">
                                {when(version)}
                                {i === 0 && (
                                    <span className="ml-2 text-xs font-normal text-[var(--text-muted)]">
                                        {t('whiteboardHub.versions.latest')}
                                    </span>
                                )}
                            </span>
                            <span className="block text-xs text-[var(--text-muted)]">
                                {[version.saved_by?.name, t('whiteboardHub.versions.items', { count: version.items })]
                                    .filter(Boolean)
                                    .join(' · ')}
                            </span>
                        </button>
                    </li>
                ))}
            </ul>
            {open && (
                <VersionPreview
                    title={when(open)}
                    url={`/whiteboard-rooms/${roomId}/versions/${open.id}`}
                    issues={issues}
                    onRestore={canRestore ? () => onRestore(open.id) : undefined}
                    onClose={() => setOpen(null)}
                />
            )}
        </>
    );
}

function VersionPreview({
    title,
    url,
    issues,
    onRestore,
    onClose,
}: {
    title: string;
    url: string;
    issues: Map<number, WhiteboardIssue>;
    onRestore?: () => Promise<boolean>;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const [picture, setPicture] = useState<string | null>(null);
    const [message, setMessage] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    useEffect(() => {
        let active = true;
        void (async () => {
            const res = await apiRequest<{ elements_json: unknown }>(url);
            if (!active) return;
            const elements = readElements(res.data?.elements_json);
            if (!res.ok || elements.length === 0) {
                setMessage(res.ok ? t('whiteboardHub.versions.empty') : (res.error ?? t('errors.serverErrorTitle')));
                return;
            }
            const { svg } = await pictureOf({ title, elements, issues });
            if (active) setPicture(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`);
        })();
        return () => {
            active = false;
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [url]);
    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="flex h-[85dvh] max-w-5xl flex-col" data-testid="whiteboard-version-preview">
                <DialogHeader>
                    <DialogTitle>{title}</DialogTitle>
                    <DialogDescription>{t('whiteboardHub.versions.hint')}</DialogDescription>
                </DialogHeader>
                <div className="flex min-h-0 flex-1 items-center justify-center rounded-lg border border-[var(--border-default)] bg-white">
                    {picture ? (
                        <img src={picture} alt={title} className="h-full w-full object-contain" />
                    ) : message ? (
                        <p className="text-sm text-neutral-600">{message}</p>
                    ) : (
                        <Skeleton className="h-full w-full" />
                    )}
                </div>
                {onRestore && (
                    <div className="flex justify-end">
                        <Button
                            type="button"
                            disabled={busy}
                            onClick={async () => {
                                setBusy(true);
                                const ok = await onRestore();
                                setBusy(false);
                                if (ok) onClose();
                            }}
                            data-testid="whiteboard-version-restore"
                        >
                            {t('whiteboardHub.versions.restore')}
                        </Button>
                    </div>
                )}
            </DialogContent>
        </Dialog>
    );
}
