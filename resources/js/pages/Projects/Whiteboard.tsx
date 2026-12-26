import { Head, router } from '@inertiajs/react';
import { Check, ChevronDown, Copy, MoreHorizontal, Pencil, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { EmptyState } from '@/components/empty/EmptyState';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { TemplatePicker } from '@/components/whiteboard/TemplatePicker';
import { WhiteboardCanvas } from '@/components/whiteboard/WhiteboardCanvas';
import { WhiteboardSaveState, WhiteboardUndo } from '@/components/whiteboard/WhiteboardHistory';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { apiRequest } from '@/lib/http';
import { cn } from '@/lib/utils';
import { copyElements } from '@/lib/whiteboard/elements';
import { templateElements, templateName } from '@/lib/whiteboard/templates';
import { useWhiteboard } from '@/lib/whiteboard/useWhiteboard';
import type { Project } from '@/types/org';
import type { WhiteboardPayload, WhiteboardSummary } from '@/types/whiteboard';

interface Props {
    project: Project;
    whiteboards: WhiteboardSummary[];
    board: WhiteboardPayload | null;
    canEdit: boolean;
    canCreateIssues: boolean;
}

export default function Whiteboard({ project, whiteboards, board, canEdit, canCreateIssues }: Props) {
    const { t } = useTranslation();
    const [creating, setCreating] = useState(false);
    return (
        <ProjectLayout project={project} tabs wide fitViewport activeTab="whiteboard">
            <Head title={`${project.key} · ${t('projects.views.whiteboard')}`} />
            {board ? (
                <OpenBoard
                    key={board.whiteboard.id}
                    project={project}
                    whiteboards={whiteboards}
                    board={board}
                    canEdit={canEdit}
                    canCreateIssues={canCreateIssues}
                    onCreate={() => setCreating(true)}
                />
            ) : (
                <EmptyState
                    variant="board"
                    title={t('whiteboardHub.emptyTitle')}
                    description={t('whiteboardHub.empty')}
                    actionLabel={canEdit ? t('whiteboardHub.newBoard') : undefined}
                    onAction={() => setCreating(true)}
                />
            )}
            {creating && <CreateDialog project={project} onClose={() => setCreating(false)} />}
        </ProjectLayout>
    );
}

function openBoard(project: Project, id?: number) {
    router.visit(`/projects/${project.id}/whiteboards${id ? `?board=${id}` : ''}`);
}

function OpenBoard({
    project,
    whiteboards,
    board: payload,
    canEdit,
    canCreateIssues,
    onCreate,
}: Omit<Props, 'board'> & { board: WhiteboardPayload; onCreate: () => void }) {
    const { t } = useTranslation();
    const { id, title } = payload.whiteboard;
    const board = useWhiteboard(payload, canEdit, `/whiteboards/${id}`);
    const [renaming, setRenaming] = useState(false);
    const [deleting, setDeleting] = useState(false);
    const canDelete = whiteboards.find((item) => item.id === id)?.can_delete ?? false;

    const destroy = async () => {
        const res = await apiRequest(`/whiteboards/${id}`, { method: 'DELETE' });
        if (!res.ok) toast.error(res.error ?? t('errors.serverErrorTitle'));
        else {
            toast.success(t('whiteboardHub.deletedToast'));
            openBoard(project);
        }
    };

    const duplicate = async () => {
        const name = t('whiteboardHub.copyOf', { title: title.slice(0, 140) });
        const visible = board.elements.filter((el) => !el.hidden);
        const res = await createBoard(project, name, copyElements(visible, { x: 0, y: 0 }));
        if (res.ok && res.data) openBoard(project, res.data.whiteboard.id);
        else toast.error(res.error ?? t('errors.serverErrorTitle'));
    };

    return (
        <div className="flex min-h-0 flex-1 flex-col gap-3">
            <div className="flex flex-wrap items-center gap-2">
                <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="min-w-0 max-w-80 text-sm font-semibold"
                            data-testid="whiteboard-switcher"
                        >
                            <span className="truncate">{title}</span>
                            <ChevronDown className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                        </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="start" className="max-h-80 w-72 overflow-y-auto">
                        {whiteboards.map((item) => (
                            <DropdownMenuItem
                                key={item.id}
                                onSelect={() => item.id !== id && openBoard(project, item.id)}
                            >
                                <Check className={cn('h-4 w-4 shrink-0', item.id !== id && 'invisible')} />
                                <span className="truncate">{item.title}</span>
                            </DropdownMenuItem>
                        ))}
                    </DropdownMenuContent>
                </DropdownMenu>
                {canEdit && <WhiteboardSaveState board={board} />}
                {canEdit && (
                    <div className="ml-auto flex items-center gap-2">
                        <WhiteboardUndo board={board} />
                        <Button type="button" size="sm" onClick={onCreate} data-testid="whiteboard-create-btn">
                            <Plus className="h-3.5 w-3.5" />
                            {t('whiteboardHub.newBoard')}
                        </Button>
                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    aria-label={t('whiteboardHub.boardActions')}
                                >
                                    <MoreHorizontal className="h-4 w-4" />
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end">
                                <DropdownMenuItem onSelect={() => setRenaming(true)}>
                                    <Pencil className="h-4 w-4" />
                                    {t('whiteboardHub.rename')}
                                </DropdownMenuItem>
                                <DropdownMenuItem
                                    onSelect={() => void duplicate()}
                                    data-testid="whiteboard-duplicate-board"
                                >
                                    <Copy className="h-4 w-4" />
                                    {t('whiteboardHub.duplicateBoard')}
                                </DropdownMenuItem>
                                {canDelete && (
                                    <>
                                        <DropdownMenuSeparator />
                                        <DropdownMenuItem
                                            className="text-[var(--danger-fg)]"
                                            onSelect={() => setDeleting(true)}
                                        >
                                            <Trash2 className="h-4 w-4" />
                                            {t('whiteboardHub.deleteBoard')}
                                        </DropdownMenuItem>
                                    </>
                                )}
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </div>
                )}
            </div>
            <WhiteboardCanvas
                boardKey={`/whiteboards/${id}`}
                title={title}
                address={`/projects/${project.id}/whiteboards?board=${id}`}
                projectId={project.id}
                board={board}
                editable={canEdit}
                issueProjects={canCreateIssues ? [project] : []}
            />
            {renaming && <RenameDialog id={id} title={title} onClose={() => setRenaming(false)} />}
            <ConfirmDialog
                open={deleting}
                onOpenChange={setDeleting}
                title={t('whiteboardHub.deleteBoard')}
                description={t('whiteboardHub.deleteBoardConfirm', { title })}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => void destroy()}
            />
        </div>
    );
}

const createBoard = (project: Project, title: string, elements: unknown[]) =>
    apiRequest<{ whiteboard: { id: number } }>(`/projects/${project.id}/whiteboards`, {
        method: 'POST',
        body: { title, elements_json: elements },
    });

function CreateDialog({ project, onClose }: { project: Project; onClose: () => void }) {
    const { t, locale } = useTranslation();
    const [title, setTitle] = useState('');
    const [template, setTemplate] = useState('');
    const [busy, setBusy] = useState(false);

    // A board made from a template can keep its name.
    const name = title.trim() || templateName(template, locale);

    const create = async (event: React.FormEvent) => {
        event.preventDefault();
        if (!name || busy) return;
        setBusy(true);
        const res = await createBoard(project, name, templateElements(template, locale));
        if (res.ok && res.data) {
            onClose();
            openBoard(project, res.data.whiteboard.id);
            return;
        }
        setBusy(false);
        toast.error(res.error ?? t('errors.serverErrorTitle'));
    };

    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="flex h-[85dvh] max-w-5xl flex-col">
                <DialogHeader>
                    <DialogTitle>{t('whiteboardHub.newBoard')}</DialogTitle>
                    <DialogDescription>{t('whiteboardHub.newBoardHint')}</DialogDescription>
                </DialogHeader>
                <form onSubmit={(event) => void create(event)} className="flex min-h-0 flex-1 flex-col gap-4">
                    <div className="space-y-1.5">
                        <Label htmlFor="whiteboard-title">{t('whiteboardHub.boardTitlePlaceholder')}</Label>
                        <Input
                            id="whiteboard-title"
                            autoFocus
                            maxLength={160}
                            value={title}
                            placeholder={templateName(template, locale)}
                            onChange={(event) => setTitle(event.target.value)}
                            data-testid="whiteboard-title-input"
                        />
                    </div>
                    <TemplatePicker blank value={template} onPick={setTemplate} className="flex-1" />
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="ghost" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={busy || !name}>
                            {t('whiteboardHub.newBoard')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

function RenameDialog({ id, title, onClose }: { id: number; title: string; onClose: () => void }) {
    const { t } = useTranslation();
    const [value, setValue] = useState(title);
    const [busy, setBusy] = useState(false);
    const rename = async (event: React.FormEvent) => {
        event.preventDefault();
        if (!value.trim() || busy) return;
        setBusy(true);
        const res = await apiRequest(`/whiteboards/${id}`, { method: 'PATCH', body: { title: value.trim() } });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        onClose();
        router.reload({ only: ['whiteboards', 'board'] });
    };
    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="max-w-sm">
                <DialogHeader>
                    <DialogTitle>{t('whiteboardHub.rename')}</DialogTitle>
                </DialogHeader>
                <form onSubmit={(event) => void rename(event)} className="space-y-4">
                    <Input
                        autoFocus
                        required
                        maxLength={160}
                        value={value}
                        aria-label={t('whiteboardHub.boardTitlePlaceholder')}
                        onChange={(event) => setValue(event.target.value)}
                    />
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="ghost" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={busy || !value.trim()}>
                            {t('common.save')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
