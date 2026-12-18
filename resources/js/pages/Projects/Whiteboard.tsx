import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, ArrowRight, ArrowUpRight, Pencil, PenTool, Plus, StickyNote, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { apiRequest } from '@/lib/http';
import type { Project } from '@/types/org';

type StickyColor = 'yellow' | 'blue' | 'green' | 'pink';

interface StickyElement {
    id: string;
    type: string;
    x: number;
    y: number;
    text: string;
    color?: StickyColor;
    linked_issue_id?: number;
    issue_key?: string;
}

interface WhiteboardDto {
    id: number;
    title: string;
    version: number;
    elements_json: StickyElement[];
}

const STICKY_COLORS: Record<StickyColor, string> = {
    yellow: 'border-amber-400/60 bg-amber-100/80 text-amber-950 dark:bg-amber-950/45 dark:text-amber-100',
    blue: 'border-sky-400/60 bg-sky-100/80 text-sky-950 dark:bg-sky-950/45 dark:text-sky-100',
    green: 'border-emerald-400/60 bg-emerald-100/80 text-emerald-950 dark:bg-emerald-950/45 dark:text-emerald-100',
    pink: 'border-pink-400/60 bg-pink-100/80 text-pink-950 dark:bg-pink-950/45 dark:text-pink-100',
};

function recalcCoords(items: StickyElement[]): StickyElement[] {
    return items.map((item, idx) => ({
        ...item,
        x: 40 + (idx % 4) * 220,
        y: 40 + Math.floor(idx / 4) * 160,
    }));
}

export default function Whiteboard({
    project,
    whiteboards,
    canEdit = false,
}: {
    project: Project;
    whiteboards: WhiteboardDto[];
    canEdit?: boolean;
}) {
    const { t } = useTranslation();
    const [boardTitle, setBoardTitle] = useState('');
    const [stickyText, setStickyText] = useState('');
    const [activeId, setActiveId] = useState<number | null>(whiteboards[0]?.id ?? null);
    const [busy, setBusy] = useState(false);

    const [editingSticky, setEditingSticky] = useState<StickyElement | null>(null);
    const [editText, setEditText] = useState('');
    const [editColor, setEditColor] = useState<StickyColor>('yellow');
    const [deleteStickyTarget, setDeleteStickyTarget] = useState<StickyElement | null>(null);

    useEffect(() => {
        if (whiteboards.length === 0) {
            setActiveId(null);
            return;
        }
        if (!activeId || !whiteboards.some((w) => w.id === activeId)) {
            setActiveId(whiteboards[0].id);
        }
    }, [whiteboards, activeId]);

    const activeBoard = whiteboards.find((w) => w.id === activeId) ?? whiteboards[0] ?? null;
    const elements = activeBoard && Array.isArray(activeBoard.elements_json) ? activeBoard.elements_json : [];

    const createBoard = async (e?: React.FormEvent) => {
        e?.preventDefault();
        if (!boardTitle.trim() || busy) return;
        setBusy(true);
        const res = await apiRequest<{ whiteboard: WhiteboardDto }>(`/projects/${project.id}/whiteboards`, {
            method: 'POST',
            body: { title: boardTitle.trim(), elements_json: [] },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok || !res.data?.whiteboard) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setActiveId(res.data.whiteboard.id);
        setBoardTitle('');
        toast.success(t('whiteboardHub.boardCreatedToast'));
        router.reload({ only: ['whiteboards'] });
    };

    const persistElements = async (nextElements: StickyElement[], toastMessage?: string) => {
        if (!activeBoard || busy) return false;
        setBusy(true);
        const res = await apiRequest(`/whiteboards/${activeBoard.id}`, {
            method: 'PATCH',
            body: { elements_json: recalcCoords(nextElements) },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return false;
        }
        if (toastMessage) {
            toast.success(toastMessage);
        }
        router.reload({ only: ['whiteboards'] });
        return true;
    };

    const addSticky = async (e?: React.FormEvent) => {
        e?.preventDefault();
        if (!activeBoard || !stickyText.trim() || busy) return;
        const nextEl: StickyElement = {
            id: `sticky-${Date.now()}`,
            type: 'sticky',
            x: 40 + (elements.length % 4) * 220,
            y: 40 + Math.floor(elements.length / 4) * 160,
            text: stickyText.trim(),
            color: 'yellow',
        };
        const ok = await persistElements([...elements, nextEl], t('whiteboardHub.stickyAddedToast'));
        if (ok) {
            setStickyText('');
        }
    };

    const openEditSticky = (el: StickyElement) => {
        setEditingSticky(el);
        setEditText(el.text);
        setEditColor(el.color ?? 'yellow');
    };

    const saveStickyEdit = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!editingSticky || !editText.trim()) return;
        const next = elements.map((el) =>
            el.id === editingSticky.id ? { ...el, text: editText.trim(), color: editColor } : el,
        );
        const ok = await persistElements(next, t('whiteboardHub.savedToast'));
        if (ok) {
            setEditingSticky(null);
        }
    };

    const moveSticky = async (index: number, delta: -1 | 1) => {
        const target = index + delta;
        if (target < 0 || target >= elements.length) return;
        const next = [...elements];
        const [moved] = next.splice(index, 1);
        next.splice(target, 0, moved);
        await persistElements(next, t('whiteboardHub.savedToast'));
    };

    const confirmDeleteSticky = async () => {
        if (!deleteStickyTarget) return;
        const next = elements.filter((el) => el.id !== deleteStickyTarget.id);
        const ok = await persistElements(next, t('whiteboardHub.savedToast'));
        if (ok) {
            setDeleteStickyTarget(null);
        }
    };

    const convertSticky = async (el: StickyElement) => {
        if (!activeBoard || busy) return;
        setBusy(true);
        const res = await apiRequest(`/whiteboards/${activeBoard.id}/sticky-to-issue`, {
            method: 'POST',
            body: { sticky_id: el.id, text: el.text },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        toast.success(t('whiteboardHub.stickyConvertedToast'));
        router.reload({ only: ['whiteboards'] });
    };

    return (
        <ProjectLayout project={project} tabs activeTab="whiteboard">
            <Head title={`${project.key} · ${t('whiteboardHub.title')}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-4">
                    <div>
                        <h1 className="flex items-center gap-2 text-xl font-bold tracking-tight text-[var(--text-primary)]">
                            <PenTool className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('whiteboardHub.title')}</span>
                        </h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('whiteboardHub.subtitle')}</p>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        {whiteboards.length > 0 && activeBoard && (
                            <Select value={String(activeBoard.id)} onValueChange={(v) => setActiveId(Number(v))}>
                                <SelectTrigger className="w-52" data-testid="whiteboard-switcher">
                                    <SelectValue placeholder={t('whiteboardHub.selectBoard')} />
                                </SelectTrigger>
                                <SelectContent>
                                    {whiteboards.map((wb) => (
                                        <SelectItem key={wb.id} value={String(wb.id)}>
                                            {wb.title}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                        {canEdit && (
                            <form onSubmit={(e) => void createBoard(e)} className="flex gap-2">
                                <Input
                                    value={boardTitle}
                                    onChange={(e) => setBoardTitle(e.target.value)}
                                    placeholder={t('whiteboardHub.boardTitlePlaceholder')}
                                    className="w-52"
                                    data-testid="whiteboard-title-input"
                                />
                                <Button
                                    type="submit"
                                    disabled={busy || !boardTitle.trim()}
                                    data-testid="whiteboard-create-btn"
                                >
                                    <Plus className="mr-1 h-4 w-4" />
                                    <span>{t('whiteboardHub.newBoard')}</span>
                                </Button>
                            </form>
                        )}
                    </div>
                </div>

                {whiteboards.length === 0 ? (
                    <Card>
                        <CardContent className="flex flex-col items-center justify-center gap-4 py-12 text-center">
                            <PenTool className="h-8 w-8 text-[var(--text-muted)]" />
                            <p className="max-w-md text-sm text-[var(--text-muted)]">{t('whiteboardHub.empty')}</p>
                            {canEdit && (
                                <form
                                    onSubmit={(e) => void createBoard(e)}
                                    className="flex flex-wrap justify-center gap-2"
                                >
                                    <Input
                                        value={boardTitle}
                                        onChange={(e) => setBoardTitle(e.target.value)}
                                        placeholder={t('whiteboardHub.boardTitlePlaceholder')}
                                        className="w-64"
                                    />
                                    <Button type="submit" disabled={busy || !boardTitle.trim()}>
                                        <Plus className="mr-1 h-4 w-4" />
                                        <span>{t('whiteboardHub.newBoard')}</span>
                                    </Button>
                                </form>
                            )}
                        </CardContent>
                    </Card>
                ) : (
                    activeBoard && (
                        <Card>
                            <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3">
                                <CardTitle className="flex items-center gap-2 text-base">
                                    <span>{activeBoard.title}</span>
                                    <Badge variant="outline">v{activeBoard.version}</Badge>
                                </CardTitle>
                                {canEdit && (
                                    <form onSubmit={(e) => void addSticky(e)} className="flex flex-wrap gap-2">
                                        <Input
                                            value={stickyText}
                                            onChange={(e) => setStickyText(e.target.value)}
                                            placeholder={t('whiteboardHub.stickyPlaceholder')}
                                            className="w-64"
                                            data-testid="whiteboard-sticky-input"
                                        />
                                        <Button
                                            type="submit"
                                            size="sm"
                                            disabled={busy || !stickyText.trim()}
                                            data-testid="whiteboard-add-sticky-btn"
                                        >
                                            <StickyNote className="mr-1 h-4 w-4" />
                                            <span>{t('whiteboardHub.addSticky')}</span>
                                        </Button>
                                    </form>
                                )}
                            </CardHeader>
                            <CardContent>
                                <div className="grid min-h-[340px] gap-4 rounded-lg border border-dashed border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-6 sm:grid-cols-2 lg:grid-cols-4">
                                    {elements.map((el, idx) => {
                                        const colorClass = STICKY_COLORS[el.color ?? 'yellow'] ?? STICKY_COLORS.yellow;
                                        return (
                                            <div
                                                key={el.id}
                                                className={`flex flex-col justify-between rounded-md border p-3 text-sm shadow-sm ${colorClass}`}
                                                data-testid={`whiteboard-sticky-${el.id}`}
                                            >
                                                <div className="space-y-2">
                                                    <p className="font-medium break-words">{el.text}</p>
                                                </div>
                                                <div className="mt-3 space-y-2">
                                                    <div className="flex flex-wrap items-center justify-between gap-1.5">
                                                        {el.issue_key ? (
                                                            <Link
                                                                href={`/browse/${el.issue_key}`}
                                                                className="inline-flex items-center"
                                                            >
                                                                <Badge variant="primary" className="hover:underline">
                                                                    {el.issue_key}
                                                                </Badge>
                                                            </Link>
                                                        ) : canEdit ? (
                                                            <Button
                                                                type="button"
                                                                size="sm"
                                                                variant="outline"
                                                                disabled={busy}
                                                                onClick={() => void convertSticky(el)}
                                                            >
                                                                <ArrowUpRight className="mr-1 h-3.5 w-3.5" />
                                                                <span>{t('whiteboardHub.convertSticky')}</span>
                                                            </Button>
                                                        ) : (
                                                            <span />
                                                        )}
                                                    </div>
                                                    {canEdit && (
                                                        <div className="flex items-center justify-end gap-1 border-t border-current/15 pt-1.5">
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                className="h-6 w-6"
                                                                disabled={busy || idx === 0}
                                                                onClick={() => void moveSticky(idx, -1)}
                                                                aria-label={t('whiteboardHub.moveStickyLeft')}
                                                            >
                                                                <ArrowLeft className="h-3 w-3" />
                                                            </Button>
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                className="h-6 w-6"
                                                                disabled={busy || idx === elements.length - 1}
                                                                onClick={() => void moveSticky(idx, 1)}
                                                                aria-label={t('whiteboardHub.moveStickyRight')}
                                                            >
                                                                <ArrowRight className="h-3 w-3" />
                                                            </Button>
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                className="h-6 w-6"
                                                                disabled={busy}
                                                                onClick={() => openEditSticky(el)}
                                                                aria-label={t('whiteboardHub.editSticky')}
                                                            >
                                                                <Pencil className="h-3 w-3" />
                                                            </Button>
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                className="h-6 w-6 text-[var(--danger-fg)]"
                                                                disabled={busy}
                                                                onClick={() => setDeleteStickyTarget(el)}
                                                                aria-label={t('whiteboardHub.deleteSticky')}
                                                            >
                                                                <Trash2 className="h-3 w-3" />
                                                            </Button>
                                                        </div>
                                                    )}
                                                </div>
                                            </div>
                                        );
                                    })}
                                </div>
                            </CardContent>
                        </Card>
                    )
                )}
            </div>

            <Dialog open={editingSticky !== null} onOpenChange={(o) => !o && setEditingSticky(null)}>
                <DialogContent className="max-w-sm">
                    <DialogHeader>
                        <DialogTitle>{t('whiteboardHub.editSticky')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void saveStickyEdit(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('whiteboardHub.stickyPlaceholder')}</Label>
                            <Textarea
                                rows={3}
                                value={editText}
                                onChange={(e) => setEditText(e.target.value)}
                                required
                            />
                        </div>
                        <div className="space-y-1">
                            <Select value={editColor} onValueChange={(v) => setEditColor(v as StickyColor)}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="yellow">{t('whiteboardHub.colorYellow')}</SelectItem>
                                    <SelectItem value="blue">{t('whiteboardHub.colorBlue')}</SelectItem>
                                    <SelectItem value="green">{t('whiteboardHub.colorGreen')}</SelectItem>
                                    <SelectItem value="pink">{t('whiteboardHub.colorPink')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setEditingSticky(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={busy || !editText.trim()}>
                                {busy ? t('common.saving') : t('whiteboardHub.saveChanges')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={deleteStickyTarget !== null} onOpenChange={(o) => !o && setDeleteStickyTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('whiteboardHub.deleteSticky')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('common.confirmDeleteDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction disabled={busy} onClick={() => void confirmDeleteSticky()}>
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
