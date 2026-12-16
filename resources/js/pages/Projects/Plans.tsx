import { Head, Link, router, useForm } from '@inertiajs/react';
import { useState } from 'react';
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
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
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
    const search = useProjectSearch();
    const visible = plans.filter((p) => search.matches(p.name, ...p.projects));
    const form = useForm({ name: '' });
    const url = `/projects/${project.id}/plans`;
    const [pendingAction, setPendingAction] = useState<{ kind: 'delete' | 'prune'; id: number } | null>(null);
    const prune = t('planning.pruneUnavailable');
    const warning = t('planning.pruneWarning');
    return (
        <ProjectLayout project={project} wide tabs>
            <Head title={t('planning.portfolio')} />
            <section className="mx-auto max-w-3xl space-y-5 p-6">
                {canEdit && (
                    <form
                        className="flex gap-2"
                        onSubmit={(e) => {
                            e.preventDefault();
                            form.post(url);
                        }}
                    >
                        <Input
                            required
                            maxLength={120}
                            aria-label={t('planning.name')}
                            placeholder={t('planning.name')}
                            value={form.data.name}
                            onChange={(e) => form.setData('name', e.target.value)}
                        />
                        <Button disabled={form.processing || !form.data.name.trim()}>{t('planning.create')}</Button>
                    </form>
                )}
                {form.errors.name && <p role="alert">{form.errors.name}</p>}
                {plans.length > 0 && <ProjectSearch {...search.controls} empty={!visible.length} />}
                {visible.map((p) => (
                    <div key={p.id} className="flex items-center justify-between gap-4 border-b py-3">
                        <div>
                            <strong>{p.name}</strong>
                            {!p.owner && ` · ${t('planning.readOnly')}`}
                            <p className="text-muted-foreground text-sm">{p.projects.join(' · ')}</p>
                        </div>
                        <div className="flex flex-wrap gap-2">
                            {p.included ? (
                                <Button variant="outline" asChild>
                                    <Link href={`${url}/${p.id}`}>{t('projects.views.timeline')}</Link>
                                </Button>
                            ) : (
                                p.canAttach && (
                                    <Button
                                        onClick={() =>
                                            router.post(
                                                url,
                                                { plan_id: p.id },
                                                { onError: (errors) => toast.error(Object.values(errors).join(' ')) },
                                            )
                                        }
                                    >
                                        {t('planning.add', { name: project.name })}
                                    </Button>
                                )
                            )}
                            {p.owner && (
                                <Button
                                    variant="outline"
                                    onClick={() => setPendingAction({ kind: 'delete', id: p.id })}
                                >
                                    {t('common.delete')}
                                </Button>
                            )}
                        </div>
                    </div>
                ))}
                {recovery.map((item) => (
                    <div key={item.id} className="flex flex-wrap items-center justify-between gap-3 border-b py-3">
                        <strong>
                            {t('projects.views.plan')} #{item.id}
                        </strong>
                        <div className="flex flex-wrap gap-2">
                            {item.canPrune && (
                                <Button
                                    variant="outline"
                                    onClick={() => setPendingAction({ kind: 'prune', id: item.id })}
                                >
                                    {prune}
                                </Button>
                            )}
                            <Button
                                variant="destructive"
                                onClick={() => setPendingAction({ kind: 'delete', id: item.id })}
                            >
                                {t('common.delete')}
                            </Button>
                        </div>
                    </div>
                ))}
            </section>
            <AlertDialog open={!!pendingAction} onOpenChange={(open) => !open && setPendingAction(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {pendingAction?.kind === 'prune'
                                ? prune
                                : `${t('projects.views.plan')} #${pendingAction?.id ?? ''}`}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {pendingAction?.kind === 'prune' ? warning : t('common.confirmDeleteDesc')}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            variant={pendingAction?.kind === 'delete' ? 'destructive' : 'default'}
                            onClick={() => {
                                if (!pendingAction) return;
                                const target =
                                    pendingAction.kind === 'prune'
                                        ? `${url}/${pendingAction.id}/unavailable-sources`
                                        : `${url}/${pendingAction.id}`;
                                setPendingAction(null);
                                router.delete(target);
                            }}
                        >
                            {pendingAction?.kind === 'prune' ? prune : t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
