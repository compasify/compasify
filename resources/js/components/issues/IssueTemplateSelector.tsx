import { FileCode2, Pencil, Plus, Sparkles, Star, Trash2 } from 'lucide-react';
import { lazy, Suspense, useCallback, useEffect, useMemo, useState } from 'react';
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
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { IssueTemplateDto, IssueTypeDto, PriorityDto } from '@/types/issue';
import type { Project } from '@/types/org';

const TipTapEditor = lazy(() => import('@/components/editor/TipTapEditor').then((m) => ({ default: m.TipTapEditor })));

export interface AppliedIssueTemplate {
    template_id: number;
    name: string;
    issue_type_id: number | null;
    summary_prefix: string | null;
    description_json: Record<string, unknown> | null;
    description_html: string | null;
    default_priority_id: number | null;
    default_labels: string[];
}

export function IssueTemplateSelector({
    projectId,
    issueTypeId,
    templates: providedTemplates,
    onApply,
}: {
    projectId: number | null;
    issueTypeId?: number | null;
    templates?: IssueTemplateDto[];
    onApply: (applied: AppliedIssueTemplate) => void;
}) {
    const { t } = useTranslation();
    const [fetchedTemplates, setFetchedTemplates] = useState<IssueTemplateDto[]>([]);
    const [selectedValue, setSelectedValue] = useState<string>('none');
    const [applying, setApplying] = useState(false);

    useEffect(() => {
        setSelectedValue('none');
    }, [projectId]);

    useEffect(() => {
        if (!projectId) {
            setFetchedTemplates([]);
            return;
        }
        if (providedTemplates !== undefined) return;
        let cancelled = false;
        const query = issueTypeId ? `?issue_type_id=${issueTypeId}` : '';
        void fetch(`/projects/${projectId}/issue-templates${query}`, {
            headers: { Accept: 'application/json' },
        })
            .then(async (res) => {
                if (!res.ok || cancelled) return;
                const data = (await res.json()) as { templates?: IssueTemplateDto[] };
                if (!cancelled) {
                    setFetchedTemplates(data.templates ?? []);
                }
            })
            .catch(() => {});
        return () => {
            cancelled = true;
        };
    }, [projectId, issueTypeId, providedTemplates]);

    const availableTemplates = useMemo(() => {
        const source = providedTemplates ?? fetchedTemplates;
        if (!projectId) return [];
        const scoped = source.filter((tpl) => tpl.project_id === null || tpl.project_id === projectId);
        return scoped.sort((a, b) => {
            const aMatch = issueTypeId && a.issue_type_id === issueTypeId ? 1 : 0;
            const bMatch = issueTypeId && b.issue_type_id === issueTypeId ? 1 : 0;
            if (aMatch !== bMatch) return bMatch - aMatch;
            if (a.is_default !== b.is_default) return a.is_default ? -1 : 1;
            return a.name.localeCompare(b.name);
        });
    }, [providedTemplates, fetchedTemplates, projectId, issueTypeId]);

    if (!projectId || availableTemplates.length === 0) {
        return null;
    }

    const handleSelect = async (value: string) => {
        setSelectedValue(value);
        if (value === 'none') return;
        const tplId = Number(value);
        const localTpl = availableTemplates.find((tpl) => tpl.id === tplId);
        if (!localTpl) return;

        setApplying(true);
        try {
            const res = await fetch(`/projects/${projectId}/issue-templates/${tplId}/apply`, {
                headers: { Accept: 'application/json' },
            });
            if (res.ok) {
                const payload = (await res.json()) as AppliedIssueTemplate;
                onApply(payload);
                toast.success(t('issueTemplates.appliedToast', { name: payload.name }));
                return;
            }
            onApply({
                template_id: localTpl.id,
                name: localTpl.name,
                issue_type_id: localTpl.issue_type_id,
                summary_prefix: localTpl.summary_prefix,
                description_json: localTpl.description_json,
                description_html: localTpl.description_html,
                default_priority_id: localTpl.default_priority_id,
                default_labels: localTpl.default_labels ?? [],
            });
            toast.success(t('issueTemplates.appliedToast', { name: localTpl.name }));
        } finally {
            setApplying(false);
        }
    };

    return (
        <div className="space-y-1" data-testid="issue-template-selector">
            <Label className="flex items-center gap-1.5 text-xs">
                <Sparkles className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                <span>{t('issueTemplates.selectorLabel')}</span>
            </Label>
            <Select value={selectedValue} onValueChange={(v) => void handleSelect(v)} disabled={applying}>
                <SelectTrigger data-testid="issue-template-select-trigger">
                    <SelectValue placeholder={t('issueTemplates.selectorPlaceholder')} />
                </SelectTrigger>
                <SelectContent>
                    <SelectItem value="none">{t('issueTemplates.noneOption')}</SelectItem>
                    {availableTemplates.map((tpl) => (
                        <SelectItem key={tpl.id} value={String(tpl.id)}>
                            <span className="flex items-center gap-1.5">
                                <span>{tpl.name}</span>
                                {tpl.is_default && (
                                    <span className="text-[10px] text-[var(--accent-fg)]">
                                        ({t('issueTemplates.defaultBadge')})
                                    </span>
                                )}
                            </span>
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
        </div>
    );
}

export function ProjectIssueTemplatesPanel({
    project,
    initialTemplates,
    issueTypes,
    priorities = [],
    canManage,
}: {
    project: Project;
    initialTemplates?: IssueTemplateDto[];
    issueTypes: IssueTypeDto[];
    priorities?: PriorityDto[];
    canManage: boolean;
}) {
    const { t } = useTranslation();
    const [templates, setTemplates] = useState<IssueTemplateDto[]>(initialTemplates ?? []);
    const [loading, setLoading] = useState(initialTemplates === undefined);
    const [dialogOpen, setDialogOpen] = useState(false);
    const [editing, setEditing] = useState<IssueTemplateDto | null>(null);
    const [deleteTarget, setDeleteTarget] = useState<IssueTemplateDto | null>(null);
    const [saving, setSaving] = useState(false);

    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [scope, setScope] = useState<'project' | 'organization'>('project');
    const [issueTypeId, setIssueTypeId] = useState<string>('any');
    const [summaryPrefix, setSummaryPrefix] = useState('');
    const [defaultPriorityId, setDefaultPriorityId] = useState<string>('none');
    const [defaultLabelsText, setDefaultLabelsText] = useState('');
    const [descriptionJson, setDescriptionJson] = useState<Record<string, unknown> | null>(null);
    const [isDefault, setIsDefault] = useState(false);

    const loadTemplates = useCallback(async () => {
        setLoading(true);
        try {
            const res = await fetch(`/projects/${project.id}/issue-templates`, {
                headers: { Accept: 'application/json' },
            });
            if (res.ok) {
                const data = (await res.json()) as { templates?: IssueTemplateDto[] };
                setTemplates(data.templates ?? []);
            }
        } finally {
            setLoading(false);
        }
    }, [project.id]);

    useEffect(() => {
        if (initialTemplates !== undefined) {
            setTemplates(initialTemplates);
            setLoading(false);
            return;
        }
        void loadTemplates();
    }, [initialTemplates, loadTemplates]);

    const openCreate = () => {
        setEditing(null);
        setName('');
        setDescription('');
        setScope('project');
        setIssueTypeId('any');
        setSummaryPrefix('');
        setDefaultPriorityId('none');
        setDefaultLabelsText('');
        setDescriptionJson(null);
        setIsDefault(false);
        setDialogOpen(true);
    };

    const openEdit = (tpl: IssueTemplateDto) => {
        setEditing(tpl);
        setName(tpl.name);
        setDescription(tpl.description ?? '');
        setScope(tpl.project_id === null ? 'organization' : 'project');
        setIssueTypeId(tpl.issue_type_id ? String(tpl.issue_type_id) : 'any');
        setSummaryPrefix(tpl.summary_prefix ?? '');
        setDefaultPriorityId(tpl.default_priority_id ? String(tpl.default_priority_id) : 'none');
        setDefaultLabelsText((tpl.default_labels ?? []).join(', '));
        setDescriptionJson(tpl.description_json ?? null);
        setIsDefault(Boolean(tpl.is_default));
        setDialogOpen(true);
    };

    const handleSave = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!name.trim() || saving) return;
        setSaving(true);
        try {
            const labels = defaultLabelsText
                .split(',')
                .map((s) => s.trim())
                .filter(Boolean);

            const payload = {
                name: name.trim(),
                description: description.trim() || null,
                scope,
                issue_type_id: issueTypeId !== 'any' ? Number(issueTypeId) : null,
                summary_prefix: summaryPrefix.trim() || null,
                default_priority_id: defaultPriorityId !== 'none' ? Number(defaultPriorityId) : null,
                default_labels: labels,
                description_json: descriptionJson,
                is_default: isDefault,
            };

            const url = editing
                ? `/projects/${project.id}/issue-templates/${editing.id}`
                : `/projects/${project.id}/issue-templates`;
            const res = await fetch(url, {
                method: editing ? 'PATCH' : 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify(payload),
            });

            if (!res.ok) {
                const body = (await res.json().catch(() => ({}))) as { message?: string; error?: string };
                toast.error(body.message || body.error || t('issueTemplates.saveFailed'));
                return;
            }

            const data = (await res.json()) as { template: IssueTemplateDto };
            setTemplates((prev) => {
                const next = editing
                    ? prev.map((row) => (row.id === data.template.id ? data.template : row))
                    : [data.template, ...prev];
                if (data.template.is_default) {
                    return next.map((row) =>
                        row.id !== data.template.id &&
                        row.project_id === data.template.project_id &&
                        row.issue_type_id === data.template.issue_type_id
                            ? { ...row, is_default: false }
                            : row,
                    );
                }
                return next;
            });
            toast.success(editing ? t('issueTemplates.updatedToast') : t('issueTemplates.createdToast'));
            setDialogOpen(false);
        } finally {
            setSaving(false);
        }
    };

    const confirmDelete = async () => {
        if (!deleteTarget) return;
        const target = deleteTarget;
        const res = await fetch(`/projects/${project.id}/issue-templates/${target.id}`, {
            method: 'DELETE',
            headers: buildJsonHeaders(),
        });
        if (!res.ok) {
            toast.error(t('issueTemplates.saveFailed'));
            setDeleteTarget(null);
            return;
        }
        setTemplates((prev) => prev.filter((row) => row.id !== target.id));
        toast.success(t('issueTemplates.deletedToast'));
        setDeleteTarget(null);
    };

    const issueTypeName = (id: number | null) => {
        if (!id) return t('issueTemplates.anyType');
        return issueTypes.find((it) => it.id === id)?.name ?? t('issueTemplates.anyType');
    };

    const priorityName = (id: number | null) => {
        if (!id) return null;
        return priorities.find((pr) => pr.id === id)?.name ?? null;
    };

    return (
        <>
            <Card data-testid="project-issue-templates-panel">
                <CardHeader className="flex flex-row flex-wrap items-start justify-between gap-3 space-y-0">
                    <div className="space-y-1">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <FileCode2 className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('issueTemplates.panelTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('issueTemplates.panelDesc')}</CardDescription>
                    </div>
                    {canManage && (
                        <Button
                            type="button"
                            size="sm"
                            onClick={openCreate}
                            data-testid="create-issue-template-btn"
                            className="gap-1.5"
                        >
                            <Plus className="h-3.5 w-3.5" />
                            <span>{t('issueTemplates.createButton')}</span>
                        </Button>
                    )}
                </CardHeader>

                <CardContent>
                    {loading ? (
                        <div className="py-6 text-center text-xs text-[var(--text-muted)]">{t('common.loading')}</div>
                    ) : templates.length === 0 ? (
                        <div className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-6 text-center">
                            <p className="text-sm font-medium text-[var(--text-primary)]">
                                {t('issueTemplates.emptyTitle')}
                            </p>
                            <p className="mt-1 text-xs text-[var(--text-muted)]">{t('issueTemplates.emptyDesc')}</p>
                        </div>
                    ) : (
                        <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)]">
                            {templates.map((tpl) => {
                                const prio = priorityName(tpl.default_priority_id);
                                return (
                                    <div
                                        key={tpl.id}
                                        data-testid={`issue-template-row-${tpl.id}`}
                                        className="flex flex-wrap items-start justify-between gap-3 bg-[var(--bg-elevated)] px-3.5 py-3"
                                    >
                                        <div className="min-w-0 flex-1 space-y-1">
                                            <div className="flex flex-wrap items-center gap-1.5">
                                                <span className="text-sm font-semibold text-[var(--text-primary)]">
                                                    {tpl.name}
                                                </span>
                                                {tpl.is_default && (
                                                    <Badge className="h-5 gap-1 px-1.5 text-[10px]">
                                                        <Star className="h-2.5 w-2.5" />
                                                        {t('issueTemplates.defaultBadge')}
                                                    </Badge>
                                                )}
                                                <Badge variant="default" className="h-5 px-1.5 text-[10px]">
                                                    {tpl.project_id === null
                                                        ? t('issueTemplates.orgScopeBadge')
                                                        : t('issueTemplates.projectScopeBadge')}
                                                </Badge>
                                                <Badge variant="outline" className="h-5 px-1.5 text-[10px]">
                                                    {issueTypeName(tpl.issue_type_id)}
                                                </Badge>
                                                {prio && (
                                                    <Badge variant="outline" className="h-5 px-1.5 text-[10px]">
                                                        {prio}
                                                    </Badge>
                                                )}
                                            </div>
                                            {tpl.description && (
                                                <p className="text-xs text-[var(--text-secondary)]">
                                                    {tpl.description}
                                                </p>
                                            )}
                                            <div className="flex flex-wrap items-center gap-2 text-[11px] text-[var(--text-muted)]">
                                                {tpl.summary_prefix && (
                                                    <span className="rounded bg-[var(--bg-surface)] px-1.5 py-0.5 font-mono">
                                                        {tpl.summary_prefix}
                                                    </span>
                                                )}
                                                {(tpl.default_labels ?? []).map((lbl) => (
                                                    <span
                                                        key={lbl}
                                                        className="rounded-full border border-[var(--border-default)] px-2 py-0.5 text-[10px]"
                                                    >
                                                        #{lbl}
                                                    </span>
                                                ))}
                                            </div>
                                        </div>

                                        {canManage && (
                                            <div className="flex shrink-0 items-center gap-1">
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    size="icon"
                                                    className="h-8 w-8"
                                                    onClick={() => openEdit(tpl)}
                                                    title={t('issueTemplates.editButton')}
                                                    aria-label={t('issueTemplates.editButton')}
                                                    data-testid={`edit-issue-template-${tpl.id}`}
                                                >
                                                    <Pencil className="h-3.5 w-3.5" />
                                                </Button>
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    size="icon"
                                                    className="h-8 w-8 text-[var(--text-secondary)] hover:text-[var(--danger-fg)]"
                                                    onClick={() => setDeleteTarget(tpl)}
                                                    title={t('common.delete')}
                                                    aria-label={t('common.delete')}
                                                    data-testid={`delete-issue-template-${tpl.id}`}
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            </div>
                                        )}
                                    </div>
                                );
                            })}
                        </div>
                    )}
                </CardContent>
            </Card>

            <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
                <DialogContent className="max-w-2xl" data-testid="issue-template-dialog">
                    <DialogHeader>
                        <DialogTitle>
                            {editing ? t('issueTemplates.editButton') : t('issueTemplates.createButton')}
                        </DialogTitle>
                        <DialogDescription>{t('issueTemplates.panelDesc')}</DialogDescription>
                    </DialogHeader>

                    <form onSubmit={(e) => void handleSave(e)} className="space-y-3.5">
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label htmlFor="itpl-name">{t('issueTemplates.nameLabel')}</Label>
                                <Input
                                    id="itpl-name"
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                    placeholder={t('issueTemplates.namePlaceholder')}
                                    required
                                    data-testid="issue-template-name-input"
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('issueTemplates.scopeLabel')}</Label>
                                <Select value={scope} onValueChange={(v) => setScope(v as 'project' | 'organization')}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="project">{t('issueTemplates.scopeProject')}</SelectItem>
                                        <SelectItem value="organization">
                                            {t('issueTemplates.scopeOrganization')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>

                        <div className="space-y-1">
                            <Label htmlFor="itpl-desc">{t('issueTemplates.descriptionMetaLabel')}</Label>
                            <Input
                                id="itpl-desc"
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                                placeholder={t('issueTemplates.descriptionMetaPlaceholder')}
                            />
                        </div>

                        <div className="grid gap-3 sm:grid-cols-3">
                            <div className="space-y-1">
                                <Label>{t('issueTemplates.issueTypeLabel')}</Label>
                                <Select value={issueTypeId} onValueChange={setIssueTypeId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="any">{t('issueTemplates.anyType')}</SelectItem>
                                        {issueTypes.map((it) => (
                                            <SelectItem key={it.id} value={String(it.id)}>
                                                {it.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>

                            <div className="space-y-1">
                                <Label htmlFor="itpl-prefix">{t('issueTemplates.summaryPrefixLabel')}</Label>
                                <Input
                                    id="itpl-prefix"
                                    value={summaryPrefix}
                                    onChange={(e) => setSummaryPrefix(e.target.value)}
                                    placeholder={t('issueTemplates.summaryPrefixPlaceholder')}
                                    data-testid="issue-template-prefix-input"
                                />
                            </div>

                            <div className="space-y-1">
                                <Label>{t('issueTemplates.defaultPriorityLabel')}</Label>
                                <Select value={defaultPriorityId} onValueChange={setDefaultPriorityId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('issueTemplates.noPriority')}</SelectItem>
                                        {priorities.map((pr) => (
                                            <SelectItem key={pr.id} value={String(pr.id)}>
                                                {pr.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>

                        <div className="space-y-1">
                            <Label htmlFor="itpl-labels">{t('issueTemplates.defaultLabelsLabel')}</Label>
                            <Input
                                id="itpl-labels"
                                value={defaultLabelsText}
                                onChange={(e) => setDefaultLabelsText(e.target.value)}
                                placeholder={t('issueTemplates.defaultLabelsPlaceholder')}
                            />
                        </div>

                        <div className="space-y-1">
                            <Label>{t('issueTemplates.bodyTemplateLabel')}</Label>
                            <Suspense
                                fallback={
                                    <div className="h-28 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 text-xs text-[var(--text-muted)]">
                                        {t('common.loading')}
                                    </div>
                                }
                            >
                                <TipTapEditor
                                    value={descriptionJson}
                                    onChange={setDescriptionJson}
                                    placeholder={t('issueTemplates.bodyTemplatePlaceholder')}
                                    minHeight="120px"
                                    testId="issue-template-body-editor"
                                />
                            </Suspense>
                        </div>

                        <div className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5">
                            <div>
                                <p className="text-xs font-medium text-[var(--text-primary)]">
                                    {t('issueTemplates.isDefaultLabel')}
                                </p>
                                <p className="text-[11px] text-[var(--text-muted)]">
                                    {t('issueTemplates.isDefaultHint')}
                                </p>
                            </div>
                            <Switch checked={isDefault} onCheckedChange={setIsDefault} />
                        </div>

                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setDialogOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                disabled={saving || !name.trim()}
                                data-testid="issue-template-save-btn"
                            >
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('issueTemplates.deleteConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('issueTemplates.deleteConfirmDesc', { name: deleteTarget?.name ?? '' })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            onClick={() => void confirmDelete()}
                            className="bg-[var(--danger-fg)] text-white hover:bg-[var(--danger-fg)]/90"
                        >
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}
