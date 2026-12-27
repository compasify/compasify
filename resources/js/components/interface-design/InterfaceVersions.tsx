import { Download, Pencil, RotateCcw } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import { fileName } from '@/lib/whiteboard/export';
import type { DesignVersion } from '@/types/design';

/** Earlier states of an interface design. A named one is kept for good. */
export function InterfaceVersions({
    pageId,
    title,
    editable,
    open,
    onClose,
    beforeRestore,
    onRestored,
}: {
    pageId: number;
    title: string;
    editable: boolean;
    open: boolean;
    onClose: () => void;
    /** Saves what is open; false when it could not, and nothing may be restored over it. */
    beforeRestore: () => Promise<boolean>;
    onRestored: () => void;
}) {
    const { t, locale } = useTranslation();
    const [versions, setVersions] = useState<DesignVersion[] | null>(null);
    const [naming, setNaming] = useState<number | null>(null);
    const [restoring, setRestoring] = useState(false);
    const endpoint = `/docs/${pageId}/interface/versions`;

    useEffect(() => {
        if (!open) return;
        let active = true;
        setVersions(null);
        void apiRequest<{ versions: DesignVersion[] }>(endpoint).then((res) => {
            if (!active) return;
            setVersions(res.data?.versions ?? []);
            if (!res.ok) toast.error(res.error);
        });
        return () => {
            active = false;
        };
    }, [open, endpoint]);

    const rename = async (id: number, text: string) => {
        setNaming(null);
        const res = await apiRequest<{ name: string | null }>(`${endpoint}/${id}`, {
            method: 'PATCH',
            body: { name: text },
        });
        if (!res.ok || !res.data) {
            toast.error(res.error);
            return;
        }
        const { name } = res.data;
        setVersions((list) => list?.map((version) => (version.id === id ? { ...version, name } : version)) ?? null);
    };

    const restore = async (id: number) => {
        setRestoring(true);
        if (!(await beforeRestore())) {
            setRestoring(false);
            return;
        }
        const res = await apiRequest(`${endpoint}/${id}/restore`, { method: 'POST' });
        setRestoring(false);
        if (!res.ok) {
            toast.error(res.error);
            return;
        }
        toast.success(t('interface.versions.restored'));
        onClose();
        onRestored();
    };

    return (
        <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('interface.versions.title')}</DialogTitle>
                        <DialogDescription>{t('interface.versions.hint')}</DialogDescription>
                    </DialogHeader>
                }
            >
                {versions === null && <Skeleton className="h-40 w-full" />}
                {versions?.length === 0 && <EmptyState title={t('interface.versions.none')} />}
                <ul className="divide-y divide-[var(--border-subtle)]">
                    {versions?.map((version, index) => {
                        const at = new Date(version.created_at).toLocaleString(locale);
                        return (
                            <li key={version.id} className="flex items-center gap-1 py-2">
                                <div className="min-w-0 flex-1">
                                    {naming === version.id ? (
                                        <Input
                                            autoFocus
                                            maxLength={120}
                                            defaultValue={version.name ?? ''}
                                            aria-label={t('interface.versions.name')}
                                            placeholder={t('interface.versions.name')}
                                            className="h-8"
                                            onBlur={(event) => void rename(version.id, event.target.value)}
                                            onKeyDown={(event) => {
                                                if (event.key === 'Enter') event.currentTarget.blur();
                                            }}
                                        />
                                    ) : (
                                        <p className="truncate text-sm font-medium">{version.name ?? at}</p>
                                    )}
                                    <p className="truncate text-xs text-[var(--text-secondary)]">
                                        {[
                                            index === 0 && t('interface.versions.current'),
                                            version.name && at,
                                            version.author,
                                        ]
                                            .filter(Boolean)
                                            .join(' · ')}
                                    </p>
                                </div>
                                {editable && (
                                    <Button
                                        variant="ghost"
                                        size="icon"
                                        title={t('interface.versions.name')}
                                        aria-label={t('interface.versions.name')}
                                        onClick={() => setNaming(version.id)}
                                    >
                                        <Pencil className="h-4 w-4" />
                                    </Button>
                                )}
                                <Button variant="ghost" size="icon" asChild>
                                    <a
                                        href={`${endpoint}/${version.id}/file`}
                                        download={fileName(title, 'fig')}
                                        title={t('interface.file.download')}
                                        aria-label={t('interface.file.download')}
                                    >
                                        <Download className="h-4 w-4" />
                                    </a>
                                </Button>
                                {editable && index > 0 && (
                                    <Button
                                        variant="ghost"
                                        size="icon"
                                        disabled={restoring}
                                        title={t('interface.versions.restore')}
                                        aria-label={t('interface.versions.restore')}
                                        onClick={() => void restore(version.id)}
                                    >
                                        <RotateCcw className="h-4 w-4" />
                                    </Button>
                                )}
                            </li>
                        );
                    })}
                </ul>
            </DialogContent>
        </Dialog>
    );
}
