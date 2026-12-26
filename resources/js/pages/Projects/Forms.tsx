import { Head, Link, router } from '@inertiajs/react';
import { ChevronDown, ClipboardList, MoreHorizontal } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { EmptyState } from '@/components/empty/EmptyState';
import { FormBuilder, type BuilderRequest } from '@/components/forms/FormBuilder';
import { BlankFormIcon, FORM_TEMPLATE_KEYS, FORM_TEMPLATES } from '@/components/forms/formDraft';
import { FormResponses } from '@/components/forms/FormResponses';
import { FormShare, formLinks, type FormFlag } from '@/components/forms/FormShare';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { ProjectFormDto, ProjectFormsPageProps } from '@/types/views';

type PageTab = 'forms' | 'responses';

export default function ProjectForms({
    project,
    forms,
    submissions,
    issueTypes,
    priorities,
    users,
    labels,
    components,
    versions,
    customFields,
    canAdminister,
    canCreateIssues,
}: ProjectFormsPageProps) {
    const { t, locale } = useTranslation();
    const search = useProjectSearch();
    const [tab, setTab] = useState<PageTab>('forms');
    const [responseForm, setResponseForm] = useState('all');
    const [builder, setBuilder] = useState<BuilderRequest | null>(null);
    const [deleting, setDeleting] = useState<ProjectFormDto | null>(null);
    const url = `/projects/${project.id}/forms`;
    const archived = Boolean(project.archived_at);
    const metadata = { priorities, users, labels, components, versions, customFields };
    const showErrors = (errors: Record<string, string>) =>
        toast.error(Object.values(errors)[0] || t('errors.serverErrorTitle'));

    /** Where someone who cannot change the form fills it in, or null when no link is open to them. */
    const fillLink = (form: ProjectFormDto) => {
        if (archived || !form.is_active) return null;
        if (form.internal_enabled && canCreateIssues) return formLinks(form).internal;
        return form.public_enabled ? formLinks(form).public : null;
    };
    const listed = canAdminister ? forms : forms.filter((form) => fillLink(form));
    const visible = listed
        .filter(
            (form) =>
                search.includes(form.is_active ? 'open' : 'closed') && search.matches(form.title, form.description),
        )
        .sort((a, b) => Date.parse(b.updated_at) - Date.parse(a.updated_at));
    const responseCount = forms.reduce((sum, form) => sum + (form.submission_count ?? 0), 0);

    const toggle = (form: ProjectFormDto, flag: FormFlag, value: boolean) =>
        router.patch(`${url}/${form.id}`, { [flag]: value }, { preserveScroll: true, onError: showErrors });

    const showResponses = (form: ProjectFormDto) => {
        setResponseForm(String(form.id));
        setTab('responses');
    };

    const tabs = canAdminister && forms.length > 0 && (
        <Tabs value={tab} onValueChange={(value) => setTab(value as PageTab)}>
            <TabsList className="gap-0.5 p-0.5">
                {(
                    [
                        ['forms', forms.length],
                        ['responses', responseCount],
                    ] as const
                ).map(([key, count]) => (
                    <TabsTrigger key={key} value={key} className="group h-7 gap-1.5 px-2.5 py-0 text-xs">
                        {t(`views.forms.tabs.${key}`)}
                        <span className="rounded bg-[var(--bg-canvas)]/70 px-1.5 py-0.5 text-[10px] leading-none font-semibold text-[var(--text-muted)] tabular-nums group-data-[state=active]:bg-[var(--accent-subtle)] group-data-[state=active]:text-[var(--accent-fg)]">
                            {count}
                        </span>
                    </TabsTrigger>
                ))}
            </TabsList>
        </Tabs>
    );

    const createMenu = (
        <DropdownMenu modal={false}>
            <DropdownMenuTrigger asChild>
                <Button size="sm" data-testid="create-form-btn">
                    {t('views.forms.newForm')}
                    <ChevronDown className="size-3.5" />
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-64">
                <DropdownMenuItem onSelect={() => setBuilder({ preset: 'blank' })}>
                    <BlankFormIcon className="size-4 text-[var(--text-muted)]" />
                    {t('projectUi.blank')}
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuLabel>{t('views.forms.fromTemplate')}</DropdownMenuLabel>
                {FORM_TEMPLATE_KEYS.map((key) => {
                    const Icon = FORM_TEMPLATES[key].icon;
                    return (
                        <DropdownMenuItem key={key} onSelect={() => setBuilder({ preset: key })}>
                            <Icon className="size-4 text-[var(--text-muted)]" />
                            {t(`projectUi.${key}`)}
                        </DropdownMenuItem>
                    );
                })}
            </DropdownMenuContent>
        </DropdownMenu>
    );

    const row = (form: ProjectFormDto) => {
        const type = form.issue_type ?? issueTypes.find((item) => item.id === form.issue_type_id);
        const link = fillLink(form);
        const channels = [
            form.internal_enabled && t('views.forms.channelInternal'),
            form.public_enabled && t('views.forms.channelPublic'),
        ].filter(Boolean);
        const facts = canAdminister
            ? [
                  t(form.route_to_inbox ? 'views.forms.toInbox' : 'views.forms.toBacklog'),
                  channels.length > 0 ? channels.join(', ') : t('views.forms.notShared'),
                  t('projectUi.edited', { date: new Date(form.updated_at).toLocaleDateString(locale) }),
              ]
            : [form.description].filter(Boolean);
        const main = 'flex min-w-0 flex-1 items-center gap-3 px-4 py-3 text-left';
        const details = (
            <>
                <ClipboardList className="size-4 shrink-0 text-[var(--text-muted)]" />
                <span className="min-w-0 flex-1">
                    <span className="flex items-center gap-2">
                        <span className="truncate text-sm font-medium">{form.title}</span>
                        {canAdminister && (
                            <Badge variant={form.is_active ? 'success' : 'default'} className="shrink-0">
                                {t(form.is_active ? 'views.forms.statusOpen' : 'views.forms.statusClosed')}
                            </Badge>
                        )}
                    </span>
                    <span className="mt-0.5 flex min-w-0 items-center gap-1.5 text-xs text-[var(--text-muted)]">
                        {canAdminister && type && (
                            <IssueTypeIcon slug={type.slug} icon={type.icon} color={type.color} size={12} />
                        )}
                        <span className="truncate">
                            {(canAdminister && type ? [type.name, ...facts] : facts).join(' · ')}
                        </span>
                    </span>
                </span>
            </>
        );
        return (
            <li
                key={form.id}
                className="flex items-center gap-1 pr-3 hover:bg-[var(--bg-hover)]"
                data-testid={`project-form-${form.id}`}
            >
                {canAdminister ? (
                    <button
                        type="button"
                        className={`${main} cursor-pointer rounded focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none focus-visible:ring-inset`}
                        onClick={() => setBuilder({ form })}
                        data-testid={`edit-form-${form.id}`}
                    >
                        {details}
                    </button>
                ) : (
                    <a href={link ?? undefined} className={main}>
                        {details}
                    </a>
                )}
                {canAdminister ? (
                    <>
                        {(form.submission_count ?? 0) > 0 && (
                            <Button
                                size="sm"
                                variant="ghost"
                                className="max-sm:hidden"
                                onClick={() => showResponses(form)}
                            >
                                {t('views.forms.responseCount', { n: form.submission_count ?? 0 })}
                            </Button>
                        )}
                        <FormShare
                            form={form}
                            archived={archived}
                            canCreateIssues={canCreateIssues}
                            onToggle={(flag, value) => toggle(form, flag, value)}
                        />
                        <DropdownMenu modal={false}>
                            <DropdownMenuTrigger asChild>
                                <Button
                                    size="icon"
                                    variant="ghost"
                                    className="size-8 shrink-0"
                                    aria-label={`${t('common.moreOptions')}: ${form.title}`}
                                    data-testid={`form-menu-${form.id}`}
                                >
                                    <MoreHorizontal className="size-4" />
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end">
                                <DropdownMenuItem onSelect={() => setBuilder({ form })}>
                                    {t('common.edit')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => setBuilder({ form, tab: 'preview' })}>
                                    {t('views.forms.tabs.preview')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => setBuilder({ copyOf: form })}>
                                    {t('views.forms.duplicate')}
                                </DropdownMenuItem>
                                <DropdownMenuSeparator />
                                <DropdownMenuItem
                                    className="text-[var(--danger-fg)]"
                                    onSelect={() => setDeleting(form)}
                                >
                                    {t('views.forms.deleteForm')}
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </>
                ) : (
                    link && (
                        <Button asChild size="sm" variant="outline">
                            <Link href={link}>{t('views.forms.fill')}</Link>
                        </Button>
                    )
                )}
            </li>
        );
    };

    const templates = (
        <div className="mx-auto grid max-w-4xl gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {(['blank', ...FORM_TEMPLATE_KEYS] as const).map((key) => {
                const Icon = key === 'blank' ? BlankFormIcon : FORM_TEMPLATES[key].icon;
                return (
                    <button
                        key={key}
                        type="button"
                        onClick={() => setBuilder({ preset: key })}
                        data-testid={`form-template-${key}`}
                        className="flex cursor-pointer items-start gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 text-left transition-colors hover:bg-[var(--bg-hover)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                    >
                        <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                            <Icon className="size-4" />
                        </span>
                        <span className="min-w-0">
                            <span className="block text-sm font-medium">{t(`projectUi.${key}`)}</span>
                            <span className="mt-0.5 block text-xs text-[var(--text-muted)]">
                                {t(`views.forms.templateDesc.${key}`)}
                            </span>
                        </span>
                    </button>
                );
            })}
        </div>
    );

    return (
        <ProjectLayout project={project} wide tabs activeTab="forms">
            <Head title={`${project.key} · ${t('views.forms.title')}`} />

            {tabs && tab === 'responses' ? (
                <FormResponses
                    tabs={tabs}
                    projectKey={project.key}
                    forms={forms}
                    submissions={submissions}
                    formFilter={forms.some((form) => String(form.id) === responseForm) ? responseForm : 'all'}
                    onFormFilter={setResponseForm}
                    metadata={metadata}
                />
            ) : listed.length === 0 ? (
                canAdminister ? (
                    <section className="space-y-5 py-4">
                        <div className="mx-auto max-w-xl text-center">
                            <h2 className="text-base font-semibold">{t('views.forms.emptyTitle')}</h2>
                            <p className="mt-1 text-sm text-[var(--text-muted)]">{t('views.forms.emptyDesc')}</p>
                        </div>
                        {templates}
                    </section>
                ) : (
                    <EmptyState
                        title={t('views.forms.emptyViewerTitle')}
                        description={t('views.forms.emptyViewerDesc')}
                    />
                )
            ) : (
                <section className="space-y-4">
                    <div className="flex flex-wrap items-center gap-2">
                        {tabs}
                        <div>
                            <ProjectSearch
                                {...search.controls}
                                options={
                                    canAdminister
                                        ? {
                                              open: t('views.forms.statusOpen'),
                                              closed: t('views.forms.statusClosed'),
                                          }
                                        : undefined
                                }
                            />
                        </div>
                        {canAdminister && <div className="ml-auto">{createMenu}</div>}
                    </div>
                    {visible.length === 0 ? (
                        <EmptyState variant="filters" title={t('common.noResults')} />
                    ) : (
                        <ul className="divide-y divide-[var(--border-subtle)] overflow-hidden rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)]">
                            {visible.map(row)}
                        </ul>
                    )}
                </section>
            )}

            {builder && (
                <FormBuilder
                    request={builder}
                    onClose={() => setBuilder(null)}
                    project={project}
                    issueTypes={issueTypes}
                    metadata={metadata}
                />
            )}

            <ConfirmDialog
                open={deleting !== null}
                onOpenChange={(open) => !open && setDeleting(null)}
                title={`${t('views.forms.deleteForm')}: ${deleting?.title ?? ''}`}
                description={t('views.forms.deleteDesc', { n: deleting?.submission_count ?? 0 })}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => {
                    if (!deleting) return;
                    setDeleting(null);
                    router.delete(`${url}/${deleting.id}`, { preserveScroll: true, onError: showErrors });
                }}
            />
        </ProjectLayout>
    );
}
