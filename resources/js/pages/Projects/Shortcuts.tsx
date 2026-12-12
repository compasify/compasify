import { Head, Link, router } from '@inertiajs/react';
import {
    BarChart3,
    BookOpen,
    Code2,
    ExternalLink,
    Folder,
    Globe,
    Link2,
    type LucideIcon,
    Pencil,
    Plus,
    Rocket,
    Shield,
    Trash2,
} from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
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
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { Project, ProjectShortcut } from '@/types/org';

const SHORTCUT_ICONS: Array<{ key: string; label: string; Icon: LucideIcon }> = [
    { key: 'link', label: 'Link', Icon: Link2 },
    { key: 'book', label: 'Docs / Runbook', Icon: BookOpen },
    { key: 'code', label: 'Repository / Code', Icon: Code2 },
    { key: 'chart', label: 'Dashboard / Metrics', Icon: BarChart3 },
    { key: 'globe', label: 'Website', Icon: Globe },
    { key: 'folder', label: 'Folder / Drive', Icon: Folder },
    { key: 'rocket', label: 'Deployments', Icon: Rocket },
    { key: 'shield', label: 'Security', Icon: Shield },
];

function ShortcutIcon({ icon }: { icon: string }) {
    const matched = SHORTCUT_ICONS.find((i) => i.key === icon);
    const IconComp = matched?.Icon ?? Link2;
    return <IconComp className="h-4 w-4 text-[var(--accent-fg)]" />;
}

function isSafeHttpUrl(raw: string | null | undefined): boolean {
    if (!raw) return false;
    const trimmed = raw.trim();
    if (!trimmed) return false;
    for (let i = 0; i < trimmed.length; i += 1) {
        if (trimmed.charCodeAt(i) < 32) return false;
    }
    const lower = trimmed.toLowerCase();
    if (lower.startsWith('https://') || lower.startsWith('http://')) return true;
    return trimmed.startsWith('/') && !trimmed.startsWith('//');
}

export default function ProjectShortcuts({
    project,
    shortcuts = [],
    canAdminister = false,
}: {
    project: Project;
    shortcuts?: ProjectShortcut[];
    canAdminister?: boolean;
}) {
    const { t } = useTranslation();
    const [dialogOpen, setDialogOpen] = useState(false);
    const [editing, setEditing] = useState<ProjectShortcut | null>(null);
    const [deleteTarget, setDeleteTarget] = useState<ProjectShortcut | null>(null);

    const [name, setName] = useState('');
    const [url, setUrl] = useState('');
    const [description, setDescription] = useState('');
    const [icon, setIcon] = useState('link');
    const [error, setError] = useState<string | null>(null);
    const [submitting, setSubmitting] = useState(false);

    const openCreate = () => {
        setEditing(null);
        setName('');
        setUrl('');
        setDescription('');
        setIcon('link');
        setError(null);
        setDialogOpen(true);
    };

    const openEdit = (sc: ProjectShortcut) => {
        setEditing(sc);
        setName(sc.name);
        setUrl(sc.url);
        setDescription(sc.description ?? '');
        setIcon(sc.icon || 'link');
        setError(null);
        setDialogOpen(true);
    };

    const submitForm = (e: React.FormEvent) => {
        e.preventDefault();
        setError(null);
        if (!name.trim()) return;
        if (!isSafeHttpUrl(url)) {
            setError(t('projects.shortcutsPage.invalidUrl'));
            return;
        }

        const payload = {
            name: name.trim(),
            url: url.trim(),
            description: description.trim() || null,
            icon,
        };

        setSubmitting(true);
        if (editing) {
            router.patch(`/projects/${project.id}/shortcuts/${editing.id}`, payload, {
                preserveScroll: true,
                onSuccess: () => {
                    toast.success(t('projects.shortcutsPage.updated'));
                    setDialogOpen(false);
                },
                onError: (errs) => {
                    const first = Object.values(errs)[0];
                    setError(typeof first === 'string' ? first : t('projects.shortcutsPage.invalidUrl'));
                },
                onFinish: () => setSubmitting(false),
            });
        } else {
            router.post(`/projects/${project.id}/shortcuts`, payload, {
                preserveScroll: true,
                onSuccess: () => {
                    toast.success(t('projects.shortcutsPage.created'));
                    setDialogOpen(false);
                },
                onError: (errs) => {
                    const first = Object.values(errs)[0];
                    setError(typeof first === 'string' ? first : t('projects.shortcutsPage.invalidUrl'));
                },
                onFinish: () => setSubmitting(false),
            });
        }
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/projects/${project.id}/shortcuts/${deleteTarget.id}`, {
            preserveScroll: true,
            onSuccess: () => toast.success(t('projects.shortcutsPage.deleted')),
            onFinish: () => setDeleteTarget(null),
        });
    };

    return (
        <ProjectLayout project={project} activeTab="shortcuts" tabs>
            <Head title={`${project.key} · ${t('projects.shortcutsPage.title')}`} />
            <div className="space-y-5" data-testid="project-shortcuts-page">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="shortcuts-title">
                            {t('projects.shortcutsPage.title')}
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {t('projects.shortcutsPage.subtitle', { name: project.name })}
                        </p>
                    </div>
                    {canAdminister && (
                        <Button type="button" size="sm" onClick={openCreate} data-testid="add-shortcut-btn">
                            <Plus className="h-4 w-4" />
                            <span>{t('projects.shortcutsPage.addShortcut')}</span>
                        </Button>
                    )}
                </div>

                {shortcuts.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('projects.shortcutsPage.emptyTitle')}
                        description={t('projects.shortcutsPage.emptyDesc')}
                        actionLabel={canAdminister ? t('projects.shortcutsPage.addShortcut') : undefined}
                        onAction={canAdminister ? openCreate : undefined}
                    />
                ) : (
                    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                        {shortcuts.map((sc) => {
                            const safeUrl = isSafeHttpUrl(sc.url) ? sc.url.trim() : null;
                            const isInternal = Boolean(safeUrl && safeUrl.startsWith('/') && !safeUrl.startsWith('//'));
                            return (
                                <Card
                                    key={sc.id}
                                    data-testid={`shortcut-card-${sc.id}`}
                                    className="group transition-colors hover:border-[var(--accent-primary)]"
                                >
                                    <CardContent className="flex items-start justify-between gap-3 p-4">
                                        <div className="flex min-w-0 items-start gap-3">
                                            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)]">
                                                <ShortcutIcon icon={sc.icon} />
                                            </span>
                                            <div className="min-w-0 space-y-1">
                                                {safeUrl && isInternal ? (
                                                    <Link
                                                        href={safeUrl}
                                                        className="inline-flex items-center gap-1 font-semibold text-sm text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline"
                                                    >
                                                        <span className="truncate">{sc.name}</span>
                                                    </Link>
                                                ) : safeUrl ? (
                                                    <a
                                                        href={safeUrl}
                                                        target="_blank"
                                                        rel="noreferrer"
                                                        className="inline-flex items-center gap-1 font-semibold text-sm text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline"
                                                    >
                                                        <span className="truncate">{sc.name}</span>
                                                        <ExternalLink className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                                    </a>
                                                ) : (
                                                    <span className="inline-flex items-center gap-1 font-semibold text-sm text-[var(--text-primary)]">
                                                        <span className="truncate">{sc.name}</span>
                                                    </span>
                                                )}
                                                {sc.description && (
                                                    <p className="line-clamp-2 text-xs text-[var(--text-muted)]">
                                                        {sc.description}
                                                    </p>
                                                )}
                                                <p className="truncate font-mono text-[11px] text-[var(--text-muted)]">
                                                    {sc.url}
                                                </p>
                                            </div>
                                        </div>

                                        {canAdminister && (
                                            <div className="flex shrink-0 items-center gap-0.5">
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    onClick={() => openEdit(sc)}
                                                    data-testid={`edit-shortcut-${sc.id}`}
                                                    aria-label={t('projects.shortcutsPage.editShortcut')}
                                                    className="h-7 w-7"
                                                >
                                                    <Pencil className="h-3.5 w-3.5" />
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    onClick={() => setDeleteTarget(sc)}
                                                    data-testid={`delete-shortcut-${sc.id}`}
                                                    aria-label={t('projects.shortcutsPage.deleteShortcut')}
                                                    className="h-7 w-7 text-[var(--danger-fg)]"
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            </div>
                                        )}
                                    </CardContent>
                                </Card>
                            );
                        })}
                    </div>
                )}
            </div>

            <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
                <DialogContent className="max-w-md" data-testid="shortcut-modal">
                    <DialogHeader>
                        <DialogTitle>
                            {editing
                                ? t('projects.shortcutsPage.editShortcut')
                                : t('projects.shortcutsPage.addShortcut')}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitForm} className="space-y-3.5">
                        {error && (
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {error}
                            </div>
                        )}
                        <div className="space-y-1">
                            <Label htmlFor="sc-name">{t('projects.shortcutsPage.nameLabel')}</Label>
                            <Input
                                id="sc-name"
                                value={name}
                                onChange={(e) => setName(e.target.value)}
                                placeholder={t('projects.shortcutsPage.namePlaceholder')}
                                maxLength={120}
                                required
                                data-testid="shortcut-name-input"
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="sc-url">{t('projects.shortcutsPage.urlLabel')}</Label>
                            <Input
                                id="sc-url"
                                value={url}
                                onChange={(e) => setUrl(e.target.value)}
                                placeholder={t('projects.shortcutsPage.urlPlaceholder')}
                                maxLength={1000}
                                required
                                data-testid="shortcut-url-input"
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('projects.shortcutsPage.iconLabel')}</Label>
                            <Select value={icon} onValueChange={setIcon}>
                                <SelectTrigger data-testid="shortcut-icon-select">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {SHORTCUT_ICONS.map(({ key, label, Icon }) => (
                                        <SelectItem key={key} value={key}>
                                            <span className="inline-flex items-center gap-2">
                                                <Icon className="h-3.5 w-3.5" />
                                                <span>{label}</span>
                                            </span>
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="sc-desc">{t('projects.shortcutsPage.descriptionLabel')}</Label>
                            <Textarea
                                id="sc-desc"
                                rows={2}
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                                placeholder={t('projects.shortcutsPage.descriptionPlaceholder')}
                                maxLength={255}
                                data-testid="shortcut-desc-input"
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setDialogOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={submitting} data-testid="shortcut-submit-btn">
                                {submitting ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent data-testid="delete-shortcut-dialog">
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {deleteTarget
                                ? t('projects.shortcutsPage.deleteTitle', { name: deleteTarget.name })
                                : t('common.confirmDeleteTitle')}
                        </AlertDialogTitle>
                        <AlertDialogDescription>{t('projects.shortcutsPage.deleteDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmDelete} data-testid="confirm-delete-shortcut-btn">
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
