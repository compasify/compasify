import { Head, Link, router, usePage } from '@inertiajs/react';
import { Archive, FolderPlus, Plus, Search, Star } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { CreateDesignForm } from '@/components/design/CreateDesignForm';
import { DesignThumbnail } from '@/components/design/DesignThumbnail';
import { EmptyState } from '@/components/empty/EmptyState';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { docsRequest, GENERAL_DOCS_KEY } from '@/lib/docsApi';
import { cn } from '@/lib/utils';
import type { SharedPageProps } from '@/types/auth';
import type { DesignKind, DesignSummary } from '@/types/design';
import type { PageSpaceDto } from '@/types/docs';
import type { Project } from '@/types/org';

const EVERYWHERE = 'all';

export default function DesignsIndex({
    designs,
    places,
    project,
    archived,
}: {
    designs: DesignSummary[];
    places: PageSpaceDto[];
    project: Project | null;
    archived: boolean;
}) {
    const { t } = useTranslation();
    const { canCreateProject } = usePage<SharedPageProps>().props;
    const [query, setQuery] = useState('');
    const [where, setWhere] = useState(EVERYWHERE);
    const [onlyFavorites, setOnlyFavorites] = useState(false);
    const [favorites, setFavorites] = useState<Record<number, boolean>>({});
    const [kind, setKind] = useState<DesignKind | typeof EVERYWHERE>(EVERYWHERE);
    const [creating, setCreating] = useState(false);
    const [file, setFile] = useState<File | null>(null);
    const openForm = (isOpen: boolean) => {
        setCreating(isOpen);
        if (!isOpen) setFile(null);
    };

    const isFavorite = (design: DesignSummary) => favorites[design.id] ?? design.is_favorite;
    const projects = [
        ...new Map(designs.flatMap((design) => (design.project ? [[design.project.id, design.project]] : []))).values(),
    ].sort((a, b) => a.name.localeCompare(b.name));
    const wanted = query.trim().toLocaleLowerCase();
    const shown = designs.filter(
        (design) =>
            design.title.toLocaleLowerCase().includes(wanted) &&
            (where === EVERYWHERE || where === (design.project ? String(design.project.id) : GENERAL_DOCS_KEY)) &&
            (kind === EVERYWHERE || kind === design.kind) &&
            (!onlyFavorites || isFavorite(design)),
    );

    const toggleFavorite = async (design: DesignSummary) => {
        const next = !isFavorite(design);
        setFavorites((previous) => ({ ...previous, [design.id]: next }));
        const res = await docsRequest(next ? 'POST' : 'DELETE', `/docs/${design.id}/favorite`);
        if (res.ok) return;
        setFavorites((previous) => ({ ...previous, [design.id]: !next }));
        toast.error(res.message ?? t('docs.errors.generic'));
    };

    const content = (
        <div
            className="min-h-0 min-w-0 flex-1 overflow-y-auto px-4 py-5 scrollbar-thin sm:px-6"
            data-testid="designs"
            onDragOver={(event) => {
                if (places.length > 0 && event.dataTransfer.types.includes('Files')) event.preventDefault();
            }}
            onDrop={(event) => {
                const dropped = [...event.dataTransfer.files].find(({ name }) => /\.fig$/i.test(name));
                if (places.length === 0 || event.dataTransfer.files.length === 0) return;
                event.preventDefault();
                if (!dropped) {
                    toast.error(t('design.library.dropOnly'));
                    return;
                }
                setFile(dropped);
                setCreating(true);
            }}
        >
            <Head title={project ? `${t('design.library.title')} · ${project.name}` : t('design.library.title')} />
            <div className="mx-auto max-w-7xl space-y-5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <h1 className="text-xl font-semibold text-[var(--text-primary)]">{t('design.library.title')}</h1>
                    <div className="flex flex-wrap gap-2">
                        {!project && canCreateProject && (
                            <Button asChild variant="outline">
                                <Link href="/projects/create?blueprint=designs">
                                    <FolderPlus className="h-4 w-4" />
                                    {t('design.library.newProject')}
                                </Link>
                            </Button>
                        )}
                        {places.length > 0 && (
                            <Button onClick={() => setCreating(true)} data-testid="designs-create">
                                <Plus className="h-4 w-4" />
                                {t('design.library.create')}
                            </Button>
                        )}
                    </div>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                    <div className="relative min-w-48 flex-1 sm:max-w-xs">
                        <Search className="absolute top-1/2 left-2.5 h-4 w-4 -translate-y-1/2 text-[var(--text-muted)]" />
                        <Input
                            type="search"
                            value={query}
                            className="pl-8"
                            placeholder={t('design.library.search')}
                            aria-label={t('design.library.search')}
                            onChange={(event) => setQuery(event.target.value)}
                        />
                    </div>
                    <Select value={kind} onValueChange={(value) => setKind(value as typeof kind)}>
                        <SelectTrigger className="w-40" aria-label={t('design.library.kindLabel')}>
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value={EVERYWHERE}>{t('design.library.everyKind')}</SelectItem>
                            <SelectItem value="design">{t('design.library.kind.design')}</SelectItem>
                            <SelectItem value="interface">{t('design.library.kind.interface')}</SelectItem>
                        </SelectContent>
                    </Select>
                    {!project && (
                        <Select value={where} onValueChange={setWhere}>
                            <SelectTrigger className="w-52" aria-label={t('globalCreate.doc.project')}>
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value={EVERYWHERE}>{t('design.library.everywhere')}</SelectItem>
                                <SelectItem value={GENERAL_DOCS_KEY}>{t('docs.general')}</SelectItem>
                                {projects.map((option) => (
                                    <SelectItem key={option.id} value={String(option.id)}>
                                        {option.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    )}
                    <Button
                        variant={onlyFavorites ? 'secondary' : 'ghost'}
                        aria-pressed={onlyFavorites}
                        onClick={() => setOnlyFavorites(!onlyFavorites)}
                    >
                        <Star className="h-4 w-4" />
                        {t('design.library.favorites')}
                    </Button>
                    <Button
                        variant={archived ? 'secondary' : 'ghost'}
                        aria-pressed={archived}
                        onClick={() =>
                            router.get(window.location.pathname, archived ? {} : { archived: true }, {
                                preserveScroll: true,
                            })
                        }
                    >
                        <Archive className="h-4 w-4" />
                        {t('design.library.archived')}
                    </Button>
                </div>
                {shown.length > 0 ? (
                    <div className="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-4">
                        {shown.map((design) => {
                            const starred = isFavorite(design);
                            const label = t(starred ? 'design.library.unfavorite' : 'design.library.favorite');
                            return (
                                <DesignThumbnail
                                    key={design.id}
                                    design={design}
                                    detail={
                                        !project && (
                                            <p className="truncate text-xs text-[var(--text-secondary)]">
                                                {design.project?.name ?? t('docs.general')}
                                            </p>
                                        )
                                    }
                                    actions={
                                        <Button
                                            type="button"
                                            variant="outline"
                                            size="icon"
                                            title={label}
                                            aria-label={label}
                                            aria-pressed={starred}
                                            className={cn(
                                                'size-7',
                                                !starred &&
                                                    'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 pointer-coarse:opacity-100',
                                            )}
                                            onClick={() => void toggleFavorite(design)}
                                        >
                                            <Star className={cn('h-4 w-4', starred && 'fill-current')} />
                                        </Button>
                                    }
                                />
                            );
                        })}
                    </div>
                ) : (
                    <EmptyState
                        title={t(designs.length > 0 ? 'design.library.noMatch' : 'design.library.empty')}
                        description={designs.length > 0 || archived ? undefined : t('design.library.emptyHint')}
                        actionLabel={
                            designs.length === 0 && !archived && places.length > 0
                                ? t('design.library.create')
                                : undefined
                        }
                        onAction={() => setCreating(true)}
                    />
                )}
            </div>
            <Dialog open={creating} onOpenChange={openForm}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('design.library.create')}</DialogTitle>
                            <DialogDescription>{t('design.library.createHint')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <CreateDesignForm
                        projectId={project?.id}
                        places={places}
                        file={file}
                        onCreated={() => openForm(false)}
                    />
                </DialogContent>
            </Dialog>
        </div>
    );

    return project ? (
        <ProjectLayout project={project} tabs wide fitViewport flush activeTab="designs">
            {content}
        </ProjectLayout>
    ) : (
        <AppShell fullBleed="viewport">{content}</AppShell>
    );
}
