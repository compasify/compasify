import { Head, Link, router, useForm } from '@inertiajs/react';
import { ChevronRight, FolderKanban, MoreHorizontal, Plus, TriangleAlert } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { EmptyState } from '@/components/empty/EmptyState';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { resolveProjectTabs } from '@/components/shell/projectViews';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { Project } from '@/types/org';

interface Plan {
    id: number;
    name: string;
    owner: boolean;
    canAttach: boolean;
    included: boolean;
    projects: string[];
}

interface Props {
    project: Project;
    plans: Plan[];
    canEdit: boolean;
    recovery: { id: number; canPrune: boolean }[];
}

export default function Plans({ project, plans, canEdit, recovery }: Props) {
    const { t } = useTranslation();
    const isTab = resolveProjectTabs(project, t).some((tab) => tab.key === 'plans');
    const search = useProjectSearch();
    const visible = plans.filter((p) => search.matches(p.name, ...p.projects));
    const form = useForm({ name: '' });
    const url = `/projects/${project.id}/plans`;
    const [creating, setCreating] = useState(false);
    const [pendingAction, setPendingAction] = useState<{ kind: 'delete' | 'prune'; id: number; name: string } | null>(
        null,
    );
    const prune = pendingAction?.kind === 'prune';
    const showErrors = (errors: Record<string, string>) => toast.error(Object.values(errors).join(' '));
    const createButton = canEdit && (
        <Button size="sm" onClick={() => setCreating(true)} data-testid="plan-create-open">
            <Plus className="h-3.5 w-3.5" />
            {t('planning.create')}
        </Button>
    );
    const row = 'flex items-center gap-3 px-4 py-3';
    return (
        <ProjectLayout project={project} wide tabs activeTab="plans">
            <Head title={t('planning.portfolio')} />
            <section className="space-y-4">
                <div className="flex flex-wrap items-center gap-2">
                    {!isTab && <h2 className="mr-2 text-base font-semibold">{t('planning.portfolio')}</h2>}
                    {plans.length > 0 && <ProjectSearch {...search.controls} />}
                    {plans.length > 0 && <div className="ml-auto">{createButton}</div>}
                </div>

                {plans.length === 0 ? (
                    <EmptyState
                        title={t('planning.listEmpty')}
                        description={t('planning.listEmptyDesc')}
                        secondaryAction={createButton}
                    />
                ) : visible.length === 0 ? (
                    <EmptyState variant="filters" title={t('common.noResults')} />
                ) : (
                    <ul className="divide-y divide-[var(--border-subtle)] overflow-hidden rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)]">
                        {visible.map((p) => {
                            const details = (
                                <>
                                    <FolderKanban className="size-4 shrink-0 text-[var(--text-muted)]" />
                                    <span className="min-w-0 flex-1">
                                        <span className="flex items-center gap-2">
                                            <span className="truncate text-sm font-medium">{p.name}</span>
                                            {!p.owner && <Badge variant="outline">{t('planning.readOnly')}</Badge>}
                                            {!p.included && (
                                                <Badge variant="outline">{t('planning.notIncluded')}</Badge>
                                            )}
                                        </span>
                                        <span className="mt-0.5 block truncate text-xs text-[var(--text-muted)]">
                                            {t('planning.projectCount', { n: p.projects.length })}:{' '}
                                            {p.projects.join(', ')}
                                        </span>
                                    </span>
                                </>
                            );
                            return (
                                <li key={p.id} className="flex items-center pr-3 hover:bg-[var(--bg-hover)]">
                                    {p.included ? (
                                        <Link href={`${url}/${p.id}`} className={`${row} min-w-0 flex-1`}>
                                            {details}
                                            <ChevronRight className="size-4 shrink-0 text-[var(--text-muted)]" />
                                        </Link>
                                    ) : (
                                        <div className={`${row} min-w-0 flex-1`}>{details}</div>
                                    )}
                                    {!p.included && p.canAttach && (
                                        <Button
                                            size="sm"
                                            variant="outline"
                                            onClick={() => router.post(url, { plan_id: p.id }, { onError: showErrors })}
                                        >
                                            <Plus className="h-3.5 w-3.5" />
                                            {t('planning.add', { name: project.name })}
                                        </Button>
                                    )}
                                    {p.owner && (
                                        <DropdownMenu modal={false}>
                                            <DropdownMenuTrigger asChild>
                                                <Button
                                                    size="icon"
                                                    variant="ghost"
                                                    className="ml-1 size-8 shrink-0"
                                                    aria-label={`${t('common.moreOptions')}: ${p.name}`}
                                                >
                                                    <MoreHorizontal className="size-4" />
                                                </Button>
                                            </DropdownMenuTrigger>
                                            <DropdownMenuContent align="end">
                                                <DropdownMenuItem
                                                    className="text-[var(--danger-fg)]"
                                                    onSelect={() =>
                                                        setPendingAction({ kind: 'delete', id: p.id, name: p.name })
                                                    }
                                                >
                                                    {t('planning.deletePlan')}
                                                </DropdownMenuItem>
                                            </DropdownMenuContent>
                                        </DropdownMenu>
                                    )}
                                </li>
                            );
                        })}
                    </ul>
                )}

                {recovery.length > 0 && (
                    <section className="space-y-2">
                        <h3 className="text-sm font-semibold">{t('planning.unavailable')}</h3>
                        <ul className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)]">
                            {recovery.map((item) => {
                                const name = `${t('projects.views.plan')} #${item.id}`;
                                return (
                                    <li key={item.id} className={`${row} flex-wrap`}>
                                        <TriangleAlert className="size-4 shrink-0 text-[var(--warning-fg)]" />
                                        <div className="min-w-0 flex-1">
                                            <p className="text-sm font-medium">{name}</p>
                                            <p className="text-xs text-[var(--text-muted)]">
                                                {t('planning.unavailableDesc')}
                                            </p>
                                        </div>
                                        {item.canPrune && (
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                onClick={() => setPendingAction({ kind: 'prune', id: item.id, name })}
                                            >
                                                {t('planning.pruneUnavailable')}
                                            </Button>
                                        )}
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            className="text-[var(--danger-fg)]"
                                            onClick={() => setPendingAction({ kind: 'delete', id: item.id, name })}
                                        >
                                            {t('common.delete')}
                                        </Button>
                                    </li>
                                );
                            })}
                        </ul>
                    </section>
                )}
            </section>

            <Dialog open={creating} onOpenChange={setCreating}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('planning.create')}</DialogTitle>
                        <DialogDescription>{t('planning.createDesc', { name: project.name })}</DialogDescription>
                    </DialogHeader>
                    <form
                        className="space-y-3"
                        onSubmit={(e) => {
                            e.preventDefault();
                            form.post(url);
                        }}
                    >
                        <div className="space-y-1">
                            <Label htmlFor="plan-name">{t('planning.name')}</Label>
                            <Input
                                id="plan-name"
                                required
                                autoFocus
                                maxLength={120}
                                value={form.data.name}
                                onChange={(e) => form.setData('name', e.target.value)}
                            />
                            {form.errors.name && (
                                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                    {form.errors.name}
                                </p>
                            )}
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCreating(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={form.processing || !form.data.name.trim()}>
                                {form.processing ? t('common.creating') : t('planning.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <ConfirmDialog
                open={!!pendingAction}
                onOpenChange={(open) => !open && setPendingAction(null)}
                title={`${t(prune ? 'planning.pruneUnavailable' : 'planning.deletePlan')}: ${pendingAction?.name ?? ''}`}
                description={t(prune ? 'planning.pruneWarning' : 'planning.deletePlanDesc')}
                confirmLabel={t(prune ? 'planning.pruneUnavailable' : 'common.delete')}
                cancelLabel={t('common.cancel')}
                destructive={!prune}
                onConfirm={() => {
                    if (!pendingAction) return;
                    const target = `${url}/${pendingAction.id}`;
                    setPendingAction(null);
                    router.delete(prune ? `${target}/unavailable-sources` : target, { onError: showErrors });
                }}
            />
        </ProjectLayout>
    );
}
