import { Head, Link, router, useForm } from '@inertiajs/react';
import { toast } from 'sonner';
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
    const { t, locale } = useTranslation();
    const search = useProjectSearch();
    const visible = plans.filter((p) => search.matches(p.name, ...p.projects));
    const form = useForm({ name: '' });
    const url = `/projects/${project.id}/plans`;
    const remove = (id: number) => {
        if (confirm(`${t('projects.views.plan')} #${id}: ${t('common.confirmDeleteDesc')}`))
            router.delete(`${url}/${id}`);
    };
    const prune = locale === 'vi' ? 'Gỡ dự án không còn truy cập được' : 'Remove unavailable projects';
    const warning =
        locale === 'vi'
            ? 'Kế hoạch sẽ chuyển sang riêng tư và xóa bộ lọc.'
            : 'The plan will become private and its filters will be cleared.';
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
                                <Button variant="outline" onClick={() => remove(p.id)}>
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
                                    onClick={() => {
                                        if (confirm(`${prune}? ${warning}`))
                                            router.delete(`${url}/${item.id}/unavailable-sources`);
                                    }}
                                >
                                    {prune}
                                </Button>
                            )}
                            <Button variant="destructive" onClick={() => remove(item.id)}>
                                {t('common.delete')}
                            </Button>
                        </div>
                    </div>
                ))}
            </section>
        </ProjectLayout>
    );
}
