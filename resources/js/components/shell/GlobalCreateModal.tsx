import { Link, router, useForm, usePage } from '@inertiajs/react';
import { Brush, FolderPlus, Layers } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { TipTapEditor } from '@/components/editor/TipTapEditor';
import { DurationHint } from '@/components/issues/DurationHint';
import { CreateDocForm } from '@/components/shell/CreateDocForm';
import { IssueAiDraft, type SuggestedIssue } from '@/components/shell/IssueAiDraft';
import {
    clearCreateDraft,
    createDraftKey,
    readCreateDraft,
    saveCreateDraft,
    type UnsentIssue,
} from '@/components/shell/createDraft';
import { CustomFieldInput } from '@/components/issues/CustomFieldRenderer';
import { type AppliedIssueTemplate, IssueTemplateSelector } from '@/components/issues/IssueTemplateSelector';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { IssueCreateDraft } from '@/layouts/AppShell';
import { markdownToTipTap } from '@/lib/markdownAst';
import { resolveIssueCreateProject } from '@/lib/issue-create-project';
import { defaultIssueType, issueTypesForProject } from '@/lib/project-issue-types';
import type { SharedPageProps, UserSummary } from '@/types/auth';
import type { IssueTemplateDto, IssueTypeDto, PriorityDto } from '@/types/issue';
import type { CustomFieldDto, IssueSecurityLevelDto } from '@/types/search';
import type { Project, TeamDto } from '@/types/org';
import { DocsLineIcon } from '@/components/icons/DocsIcons';
import { CreateDesignForm } from '@/components/design/CreateDesignForm';

interface CreateMetaResponse {
    projects: Project[];
    issueTypes: IssueTypeDto[];
    priorities: PriorityDto[];
    users: UserSummary[];
    teams: TeamDto[];
    aiEnabled?: boolean;
    epics: { id: number; project_id: number; key: string; summary: string }[];
    parentCandidates: { id: number; project_id: number; key: string; summary: string }[];
    securityLevels?: IssueSecurityLevelDto[];
    issueTemplates?: IssueTemplateDto[];
}

type CreateTab = 'issue' | 'doc' | 'design' | 'project';

function initialIssue(draft: IssueCreateDraft): UnsentIssue {
    return {
        projectId: draft.projectId ? String(draft.projectId) : '',
        issueTypeId: draft.issue_type_id ? String(draft.issue_type_id) : '',
        priorityId: draft.priority_id ? String(draft.priority_id) : '',
        summary: draft.summary ?? '',
        descriptionJson: draft.description_json ?? null,
        assigneeId: draft.assignee_id ? String(draft.assignee_id) : 'unassigned',
        teamId: 'none',
        epicId: draft.epic_id ? String(draft.epic_id) : 'none',
        parentId: draft.parent_id ? String(draft.parent_id) : 'none',
        labelsText: '',
        storyPoints: '',
        originalEstimate: '',
        startDate: draft.start_date ?? '',
        dueDate: draft.due_date ?? '',
        securityLevelId: 'none',
        customFieldValues: {},
    };
}

export function GlobalCreateModal({
    open,
    onOpenChange,
    draft,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    draft: IssueCreateDraft;
}) {
    const { t } = useTranslation();
    const { auth, canCreateProject } = usePage<SharedPageProps>().props;
    // A dialog opened with its own content (a subtask, a sprint, a calendar day) must not mix with the kept issue.
    const [draftKey] = useState(() =>
        auth.user && auth.activeOrganization && Object.keys(draft).every((k) => k === 'projectId')
            ? createDraftKey(auth.user.id, auth.activeOrganization.id)
            : null,
    );
    const [restored] = useState(() => (draftKey ? readCreateDraft(draftKey) : null));
    const [showRestored, setShowRestored] = useState(restored !== null);
    const [start] = useState<UnsentIssue>(() => ({ ...initialIssue(draft), ...restored }));
    const created = useRef(false);
    const lockProject = draft.lockProject === true;
    const lockedProjectId = lockProject ? String(draft.projectId ?? '') : null;
    const canSwitchToProjectForm = canCreateProject && !lockProject;
    // Opened from the header among documents or designs, the dialog starts on a new one.
    const [tab, setTab] = useState<CreateTab>(() => {
        if (lockProject || !Object.keys(draft).every((k) => k === 'projectId')) return 'issue';
        if (window.location.pathname.includes('/designs')) return 'design';
        return window.location.pathname.includes('/docs') ? 'doc' : 'issue';
    });
    const [meta, setMeta] = useState<CreateMetaResponse | null>(null);
    const [loadingMeta, setLoadingMeta] = useState(false);
    const [metaFailed, setMetaFailed] = useState(false);
    const [fields, setFields] = useState<{ selection: string; data: CustomFieldDto[] }>();
    const [failedFields, setFailedFields] = useState('');

    const projectForm = useForm({
        name: '',
        key: '',
        description: '',
        template: 'scrum',
        avatar_color: '#0C66E4',
    });

    const [issueProjectId, setIssueProjectId] = useState(start.projectId);
    const [issueTypeId, setIssueTypeId] = useState(start.issueTypeId);
    const [priorityId, setPriorityId] = useState(start.priorityId);
    const [summary, setSummary] = useState(start.summary);
    const [descriptionJson, setDescriptionJson] = useState(start.descriptionJson);
    const [assigneeId, setAssigneeId] = useState(start.assigneeId);
    const [teamId, setTeamId] = useState(start.teamId);
    const [epicId, setEpicId] = useState(start.epicId);
    const [parentId, setParentId] = useState(start.parentId);
    const [labelsText, setLabelsText] = useState(start.labelsText);
    const [storyPoints, setStoryPoints] = useState(start.storyPoints);
    const [originalEstimate, setOriginalEstimate] = useState(start.originalEstimate);
    const [startDate, setStartDate] = useState(start.startDate);
    const [dueDate, setDueDate] = useState(start.dueDate);
    const [securityLevelId, setSecurityLevelId] = useState(start.securityLevelId);
    const [customFieldValues, setCustomFieldValues] = useState(start.customFieldValues);
    const [submittingIssue, setSubmittingIssue] = useState(false);
    const [issueError, setIssueError] = useState<string | null>(null);
    const [estimateError, setEstimateError] = useState<string>();
    const [templateRevision, setTemplateRevision] = useState(0);

    useEffect(() => {
        if (!draftKey || created.current) return;
        saveCreateDraft(draftKey, {
            projectId: issueProjectId,
            issueTypeId,
            priorityId,
            summary,
            descriptionJson,
            assigneeId,
            teamId,
            epicId,
            parentId,
            labelsText,
            storyPoints,
            originalEstimate,
            startDate,
            dueDate,
            securityLevelId,
            customFieldValues,
        });
    }, [
        draftKey,
        issueProjectId,
        issueTypeId,
        priorityId,
        summary,
        descriptionJson,
        assigneeId,
        teamId,
        epicId,
        parentId,
        labelsText,
        storyPoints,
        originalEstimate,
        startDate,
        dueDate,
        securityLevelId,
        customFieldValues,
    ]);

    const discardDraft = () => {
        const blank = initialIssue(draft);
        setSummary('');
        setDescriptionJson(null);
        setTemplateRevision((revision) => revision + 1);
        setAssigneeId(blank.assigneeId);
        setTeamId(blank.teamId);
        setEpicId(blank.epicId);
        setParentId(blank.parentId);
        setLabelsText('');
        setStoryPoints('');
        setOriginalEstimate('');
        setEstimateError(undefined);
        setStartDate('');
        setDueDate('');
        setSecurityLevelId(blank.securityLevelId);
        setCustomFieldValues({});
        setIssueError(null);
        setShowRestored(false);
    };

    const handleAiDraft = (suggested: SuggestedIssue) => {
        const before = { summary, descriptionJson, issueTypeId, priorityId, labelsText };
        const restore = () => {
            setSummary(before.summary);
            setDescriptionJson(before.descriptionJson);
            setIssueTypeId(before.issueTypeId);
            setPriorityId(before.priorityId);
            setLabelsText(before.labelsText);
            setTemplateRevision((revision) => revision + 1);
        };
        setSummary(suggested.summary);
        if (suggested.description_markdown) {
            setDescriptionJson(markdownToTipTap(suggested.description_markdown) as unknown as Record<string, unknown>);
            setTemplateRevision((revision) => revision + 1);
        }
        if (suggested.issue_type_id && projectIssueTypes.some((it) => it.id === suggested.issue_type_id)) {
            setIssueTypeId(String(suggested.issue_type_id));
        }
        if (suggested.priority_id && meta?.priorities.some((p) => p.id === suggested.priority_id)) {
            setPriorityId(String(suggested.priority_id));
        }
        if (suggested.labels.length > 0) {
            setLabelsText((current) => {
                const existing = current
                    .split(',')
                    .map((label) => label.trim())
                    .filter(Boolean);
                return Array.from(new Set([...existing, ...suggested.labels])).join(', ');
            });
        }
        return restore;
    };

    const handleApplyTemplate = (applied: AppliedIssueTemplate) => {
        if (applied.issue_type_id && projectIssueTypes.some((it) => it.id === applied.issue_type_id)) {
            setIssueTypeId(String(applied.issue_type_id));
        }
        if (applied.summary_prefix) {
            setSummary((prev) => {
                const trimmed = prev.trim();
                if (!trimmed) return applied.summary_prefix ?? '';
                if (trimmed.startsWith(applied.summary_prefix!.trim())) return prev;
                return `${applied.summary_prefix}${prev}`;
            });
        }
        if (applied.description_json) {
            setDescriptionJson(applied.description_json);
            setTemplateRevision((r) => r + 1);
        } else if (applied.description_html) {
            const plain = applied.description_html.replace(/<[^>]+>/g, '').trim();
            if (plain) {
                setDescriptionJson({
                    type: 'doc',
                    content: [{ type: 'paragraph', content: [{ type: 'text', text: plain }] }],
                });
                setTemplateRevision((r) => r + 1);
            }
        }
        if (applied.default_priority_id && meta?.priorities.some((p) => p.id === applied.default_priority_id)) {
            setPriorityId(String(applied.default_priority_id));
        }
        if (applied.default_labels && applied.default_labels.length > 0) {
            setLabelsText((prev) => {
                const existing = prev
                    .split(',')
                    .map((s) => s.trim())
                    .filter(Boolean);
                const merged = Array.from(new Set([...existing, ...applied.default_labels]));
                return merged.join(', ');
            });
        }
    };

    useEffect(() => {
        if (!open) return;
        let cancelled = false;
        setLoadingMeta(true);
        void fetch('/issues/create-meta', { headers: { Accept: 'application/json' } })
            .then(async (res) => {
                if (!res.ok) throw new Error();
                const data = (await res.json()) as CreateMetaResponse;
                if (cancelled) return;
                setMeta(data);
                setIssueProjectId((current) => resolveIssueCreateProject(data.projects, current, lockedProjectId));
                if (canSwitchToProjectForm && data.projects.length === 0) {
                    setTab('project');
                }
                if (data.priorities.length > 0) {
                    const defPrio = data.priorities.find((p) => p.is_default) ?? data.priorities[0];
                    setPriorityId((prev) => prev || String(defPrio.id));
                }
            })
            .catch(() => {
                if (!cancelled) setMetaFailed(true);
            })
            .finally(() => {
                if (!cancelled) setLoadingMeta(false);
            });
        return () => {
            cancelled = true;
        };
    }, [open, canSwitchToProjectForm, lockedProjectId]);

    const projectIssueTypes = useMemo(
        () => (meta ? issueTypesForProject(meta.projects, meta.issueTypes, issueProjectId) : []),
        [meta, issueProjectId],
    );

    useEffect(() => {
        if (projectIssueTypes.length === 0) return;
        if (projectIssueTypes.some((it) => String(it.id) === issueTypeId)) return;
        const preferred = defaultIssueType(projectIssueTypes) ?? projectIssueTypes[0];
        setIssueTypeId(String(preferred.id));
    }, [projectIssueTypes, issueTypeId]);

    const selectedType = projectIssueTypes.find((it) => String(it.id) === issueTypeId);
    const selectedProject = meta?.projects.find((p) => String(p.id) === issueProjectId);
    const lockedProjectUnavailable =
        lockProject && (!lockedProjectId || issueProjectId !== lockedProjectId || !selectedProject);
    const isSubtask = Boolean(selectedType?.is_subtask || selectedType?.hierarchy_level === 0);
    const isEpic = Boolean(selectedType && selectedType.hierarchy_level >= 2);
    const rawProjectEpics = (meta?.epics ?? []).filter((e) => String(e.project_id) === issueProjectId);
    const projectEpics =
        draft.epic_option &&
        String(draft.projectId ?? '') === issueProjectId &&
        !rawProjectEpics.some((e) => e.id === draft.epic_option?.id)
            ? [{ ...draft.epic_option, project_id: Number(issueProjectId) }, ...rawProjectEpics]
            : rawProjectEpics;
    const rawProjectParents = (meta?.parentCandidates ?? []).filter((p) => String(p.project_id) === issueProjectId);
    const projectParents =
        draft.parent_option &&
        String(draft.projectId ?? '') === issueProjectId &&
        !rawProjectParents.some((p) => p.id === draft.parent_option?.id)
            ? [{ ...draft.parent_option, project_id: Number(issueProjectId) }, ...rawProjectParents]
            : rawProjectParents;

    const projectSecurityLevels = (meta?.securityLevels ?? []).filter(
        (lv) =>
            selectedProject?.issue_security_scheme_id &&
            lv.issue_security_scheme_id === selectedProject.issue_security_scheme_id,
    );

    const selection = selectedProject && selectedType ? `${issueProjectId}:${issueTypeId}` : '';
    const applicableCustomFields = fields?.selection === selection ? fields.data : undefined;
    useEffect(() => {
        if (!selection) return;
        const controller = new AbortController();
        const loadFields = async () => {
            setFailedFields('');
            try {
                const response = await fetch(
                    `/projects/${issueProjectId}/issue-create-fields?issue_type_id=${issueTypeId}`,
                    {
                        signal: controller.signal,
                        headers: { Accept: 'application/json' },
                    },
                );
                if (!response.ok) throw new Error();
                const data: CustomFieldDto[] = await response.json();
                if (!controller.signal.aborted) setFields({ selection, data });
            } catch {
                if (!controller.signal.aborted) setFailedFields(selection);
            }
        };
        void loadFields();
        return () => controller.abort();
    }, [issueProjectId, issueTypeId, selection]);

    const submitProject = (e: React.FormEvent) => {
        e.preventDefault();
        projectForm.post('/projects', {
            onSuccess: () => {
                projectForm.reset();
                onOpenChange(false);
            },
        });
    };

    const submitIssue = (e: React.FormEvent) => {
        e.preventDefault();
        if (lockedProjectUnavailable || submittingIssue || !applicableCustomFields || !summary.trim()) return;
        setSubmittingIssue(true);
        setIssueError(null);
        setEstimateError(undefined);

        const labels = labelsText
            .split(',')
            .map((s) => s.trim())
            .filter(Boolean);
        const sameProject = Number(issueProjectId) === draft.projectId;
        const sameType = Number(issueTypeId) === draft.issue_type_id;

        router.post(
            `/projects/${issueProjectId}/issues`,
            {
                issue_type_id: Number(issueTypeId),
                status_id: sameProject && sameType ? draft.status_id : undefined,
                sprint_id: sameProject ? draft.sprint_id : undefined,
                fix_version_ids: sameProject ? draft.fix_version_ids : undefined,
                redirect_back: draft.redirect_back,
                priority_id: priorityId ? Number(priorityId) : null,
                summary: summary.trim(),
                description_json: descriptionJson,
                assignee_id: assigneeId !== 'unassigned' ? Number(assigneeId) : null,
                team_id: teamId !== 'none' ? Number(teamId) : null,
                epic_id: !isEpic && !isSubtask && epicId !== 'none' ? Number(epicId) : null,
                parent_id: isSubtask && parentId !== 'none' ? Number(parentId) : null,
                labels,
                story_points: storyPoints ? Number(storyPoints) : null,
                original_estimate: originalEstimate.trim() || null,
                start_date: startDate || null,
                due_date: dueDate || null,
                security_level_id: securityLevelId !== 'none' ? Number(securityLevelId) : null,
                custom_fields: Object.fromEntries(
                    applicableCustomFields.flatMap(({ id }) => {
                        const key = `cf_${id}`;
                        return Object.hasOwn(customFieldValues, key) ? [[key, customFieldValues[key]]] : [];
                    }),
                ),
            } as never,
            {
                onSuccess: (page) => {
                    created.current = true;
                    if (draftKey) clearCreateDraft(draftKey);
                    const id = (page.flash as Record<string, unknown> | undefined)?.createdIssueId;
                    draft.onCreated?.(typeof id === 'number' ? id : null);
                    setSummary('');
                    setDescriptionJson(null);
                    setLabelsText('');
                    setStoryPoints('');
                    setOriginalEstimate('');
                    setStartDate('');
                    setDueDate('');
                    setSecurityLevelId('none');
                    setCustomFieldValues({});
                    setParentId('none');
                    setEpicId('none');
                    onOpenChange(false);
                },
                onError: (errors) => {
                    const { original_estimate: estimate, ...others } = errors;
                    setEstimateError(estimate);
                    const first = Object.values(others)[0];
                    if (estimate && !first) return;
                    setIssueError(typeof first === 'string' ? first : t('ui.issueCreateFailed'));
                },
                onFinish: () => setSubmittingIssue(false),
            },
        );
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                className="max-w-2xl"
                data-testid="global-create-modal"
                header={
                    <DialogHeader>
                        <DialogTitle>{t('globalCreate.title')}</DialogTitle>
                        <DialogDescription>{t('globalCreate.subtitle')}</DialogDescription>
                    </DialogHeader>
                }
            >
                <Tabs
                    value={tab === 'project' && !canSwitchToProjectForm ? 'issue' : tab}
                    onValueChange={(v) => setTab(v as CreateTab)}
                >
                    <TabsList className="w-full">
                        <TabsTrigger value="issue" className="flex-1 gap-1.5" data-testid="global-create-issue-tab">
                            <Layers className="h-3.5 w-3.5" />
                            <span>{t('globalCreate.issueTab')}</span>
                        </TabsTrigger>
                        {!lockProject && (
                            <TabsTrigger value="doc" className="flex-1 gap-1.5" data-testid="global-create-doc-tab">
                                <DocsLineIcon className="h-3.5 w-3.5" />
                                <span>{t('globalCreate.docTab')}</span>
                            </TabsTrigger>
                        )}
                        {!lockProject && (
                            <TabsTrigger
                                value="design"
                                className="flex-1 gap-1.5"
                                data-testid="global-create-design-tab"
                            >
                                <Brush className="h-3.5 w-3.5" />
                                <span>{t('globalCreate.doc.design')}</span>
                            </TabsTrigger>
                        )}
                        {canSwitchToProjectForm && (
                            <TabsTrigger
                                value="project"
                                className="flex-1 gap-1.5"
                                data-testid="global-create-project-tab"
                            >
                                <FolderPlus className="h-3.5 w-3.5" />
                                <span>{t('globalCreate.projectTab')}</span>
                            </TabsTrigger>
                        )}
                    </TabsList>

                    <TabsContent value="doc" className="pt-2">
                        <CreateDocForm projectId={draft.projectId} onCreated={() => onOpenChange(false)} />
                    </TabsContent>

                    <TabsContent value="design" className="pt-2">
                        <CreateDesignForm projectId={draft.projectId} onCreated={() => onOpenChange(false)} />
                    </TabsContent>

                    <TabsContent value="issue" className="pt-2">
                        {loadingMeta && !meta ? (
                            <div className="py-8 text-center text-xs text-[var(--text-muted)]">
                                {t('common.loading')}
                            </div>
                        ) : metaFailed || (meta && lockedProjectUnavailable) ? (
                            <p role="alert" className="py-4 text-sm text-[var(--danger-fg)]">
                                {t('ui.issueCreateFailed')}
                            </p>
                        ) : !meta || meta.projects.length === 0 ? (
                            <div className="rounded-md border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] p-5 text-center space-y-3">
                                <p className="text-sm text-[var(--text-secondary)]">
                                    {t('globalCreate.issueProjectRequiredHint')}
                                </p>
                                {canSwitchToProjectForm && (
                                    <Button type="button" variant="outline" size="sm" onClick={() => setTab('project')}>
                                        {t('projects.createProject')}
                                    </Button>
                                )}
                            </div>
                        ) : (
                            <form onSubmit={submitIssue} className="space-y-3.5">
                                {showRestored && (
                                    <div
                                        role="status"
                                        data-testid="create-draft-restored"
                                        className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-1.5 text-xs text-[var(--text-secondary)]"
                                    >
                                        <span>{t('globalCreate.draftRestored')}</span>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            className="h-7 text-xs"
                                            onClick={discardDraft}
                                            data-testid="create-draft-discard"
                                        >
                                            {t('globalCreate.discardDraft')}
                                        </Button>
                                    </div>
                                )}
                                {issueError && (
                                    <div className="rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                        {issueError}
                                    </div>
                                )}
                                <div className="grid gap-3 sm:grid-cols-2">
                                    <div className="space-y-1">
                                        <Label>{t('globalCreate.projectLabel')}</Label>
                                        <Select
                                            disabled={lockProject}
                                            value={issueProjectId}
                                            onValueChange={(nextProjectId) => {
                                                if (lockProject) return;
                                                setIssueProjectId(nextProjectId);
                                                setEpicId('none');
                                                setParentId('none');
                                                setSecurityLevelId('none');
                                                setCustomFieldValues({});
                                            }}
                                        >
                                            <SelectTrigger data-testid="create-issue-project">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {meta.projects.map((p) => (
                                                    <SelectItem key={p.id} value={String(p.id)}>
                                                        {p.name} ({p.key})
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>

                                    <div className="space-y-1">
                                        <Label>{t('globalCreate.issueTypeLabel')}</Label>
                                        <Select
                                            value={issueTypeId}
                                            onValueChange={(nextTypeId) => {
                                                setIssueTypeId(nextTypeId);
                                                setCustomFieldValues({});
                                                setParentId('none');
                                                setEpicId('none');
                                            }}
                                        >
                                            <SelectTrigger data-testid="create-issue-type">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {projectIssueTypes.map((it) => (
                                                    <SelectItem key={it.id} value={String(it.id)}>
                                                        {it.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                </div>

                                {meta.aiEnabled && issueProjectId && (
                                    <IssueAiDraft projectId={issueProjectId} onDraft={handleAiDraft} />
                                )}

                                <IssueTemplateSelector
                                    projectId={issueProjectId ? Number(issueProjectId) : null}
                                    issueTypeId={issueTypeId ? Number(issueTypeId) : null}
                                    templates={meta.issueTemplates}
                                    onApply={handleApplyTemplate}
                                />

                                <div className="space-y-1">
                                    <Label htmlFor="gi-summary">{t('globalCreate.summaryLabel')}</Label>
                                    <Input
                                        id="gi-summary"
                                        data-testid="create-issue-summary"
                                        value={summary}
                                        onChange={(e) => setSummary(e.target.value)}
                                        placeholder={t('globalCreate.summaryPlaceholder')}
                                        required
                                    />
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('globalCreate.descriptionLabel')}</Label>
                                    <TipTapEditor
                                        key={`gi-desc-${templateRevision}`}
                                        value={descriptionJson}
                                        onChange={setDescriptionJson}
                                        placeholder={t('issues.descriptionPlaceholder')}
                                        minHeight="100px"
                                        testId="create-issue-description"
                                        aiEnabled={meta.aiEnabled ?? false}
                                        aiProjectId={issueProjectId ? Number(issueProjectId) : undefined}
                                        aiContextTitle={summary}
                                    />
                                </div>

                                <div className="grid gap-3 sm:grid-cols-3">
                                    <div className="space-y-1">
                                        <Label>{t('globalCreate.priorityLabel')}</Label>
                                        <Select value={priorityId} onValueChange={setPriorityId}>
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {meta.priorities.map((pr) => (
                                                    <SelectItem key={pr.id} value={String(pr.id)}>
                                                        {pr.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>

                                    <div className="space-y-1">
                                        <Label>{t('globalCreate.assigneeLabel')}</Label>
                                        <Select value={assigneeId} onValueChange={setAssigneeId}>
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="unassigned">
                                                    {t('globalCreate.unassigned')}
                                                </SelectItem>
                                                {meta.users.map((u) => (
                                                    <SelectItem key={u.id} value={String(u.id)}>
                                                        {u.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>

                                    <div className="space-y-1">
                                        <Label>{t('globalCreate.teamLabel')}</Label>
                                        <Select value={teamId} onValueChange={setTeamId}>
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="none">{t('globalCreate.noTeam')}</SelectItem>
                                                {meta.teams.map((tm) => (
                                                    <SelectItem key={tm.id} value={String(tm.id)}>
                                                        {tm.name} (@{tm.handle})
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                </div>

                                <div className="grid gap-3 sm:grid-cols-2">
                                    {isSubtask ? (
                                        <div className="space-y-1">
                                            <Label>{t('globalCreate.parentLabel')}</Label>
                                            <Select value={parentId} onValueChange={setParentId}>
                                                <SelectTrigger>
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="none">{t('globalCreate.noParent')}</SelectItem>
                                                    {projectParents.map((p) => (
                                                        <SelectItem key={p.id} value={String(p.id)}>
                                                            {p.key} — {p.summary}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    ) : (
                                        !isEpic && (
                                            <div className="space-y-1">
                                                <Label>{t('globalCreate.epicLabel')}</Label>
                                                <Select value={epicId} onValueChange={setEpicId}>
                                                    <SelectTrigger>
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value="none">{t('globalCreate.noEpic')}</SelectItem>
                                                        {projectEpics.map((ep) => (
                                                            <SelectItem key={ep.id} value={String(ep.id)}>
                                                                {ep.key} — {ep.summary}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            </div>
                                        )
                                    )}

                                    <div className="space-y-1">
                                        <Label htmlFor="gi-labels">{t('globalCreate.labelsLabel')}</Label>
                                        <Input
                                            id="gi-labels"
                                            value={labelsText}
                                            onChange={(e) => setLabelsText(e.target.value)}
                                            placeholder={t('globalCreate.labelsPlaceholder')}
                                        />
                                    </div>
                                </div>

                                <div className="grid gap-3 sm:grid-cols-4">
                                    <div className="space-y-1">
                                        <Label htmlFor="gi-sp">{t('globalCreate.storyPointsLabel')}</Label>
                                        <Input
                                            id="gi-sp"
                                            type="number"
                                            step="0.5"
                                            min="0"
                                            value={storyPoints}
                                            onChange={(e) => setStoryPoints(e.target.value)}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="gi-est">{t('globalCreate.originalEstimateLabel')}</Label>
                                        <Input
                                            id="gi-est"
                                            value={originalEstimate}
                                            onChange={(e) => {
                                                setOriginalEstimate(e.target.value);
                                                setEstimateError(undefined);
                                            }}
                                            placeholder="2h 30m"
                                            aria-describedby="create-issue-estimate-hint"
                                            aria-invalid={Boolean(estimateError)}
                                        />
                                        <DurationHint
                                            id="create-issue-estimate-hint"
                                            value={originalEstimate}
                                            error={estimateError}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="gi-start">{t('globalCreate.startDateLabel')}</Label>
                                        <Input
                                            id="gi-start"
                                            type="date"
                                            value={startDate}
                                            onChange={(e) => setStartDate(e.target.value)}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="gi-due">{t('globalCreate.dueDateLabel')}</Label>
                                        <Input
                                            id="gi-due"
                                            type="date"
                                            value={dueDate}
                                            onChange={(e) => setDueDate(e.target.value)}
                                        />
                                    </div>
                                </div>

                                {projectSecurityLevels.length > 0 && (
                                    <div className="space-y-1">
                                        <Label>{t('search.admin.securityLevel')}</Label>
                                        <Select value={securityLevelId} onValueChange={setSecurityLevelId}>
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="none">
                                                    {t('search.admin.noSecurityLevel')}
                                                </SelectItem>
                                                {projectSecurityLevels.map((lv) => (
                                                    <SelectItem key={lv.id} value={String(lv.id)}>
                                                        {lv.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                )}

                                {selection && !applicableCustomFields && (
                                    <p role={failedFields === selection ? 'alert' : 'status'}>
                                        {failedFields === selection ? t('ui.issueCreateFailed') : t('common.loading')}
                                    </p>
                                )}
                                {!!applicableCustomFields?.length && (
                                    <div className="space-y-2.5 border-t border-[var(--border-subtle)] pt-3">
                                        {applicableCustomFields.map((cf) => (
                                            <div key={cf.id} className="space-y-1">
                                                <Label className="text-xs">
                                                    {cf.name}
                                                    {cf.is_required && <span className="ml-1 text-rose-500">*</span>}
                                                </Label>
                                                <CustomFieldInput
                                                    field={cf}
                                                    value={
                                                        Object.hasOwn(customFieldValues, `cf_${cf.id}`)
                                                            ? customFieldValues[`cf_${cf.id}`]
                                                            : cf.default_value
                                                    }
                                                    users={meta?.users ?? []}
                                                    onChange={(val) =>
                                                        setCustomFieldValues((prev) => ({
                                                            ...prev,
                                                            [`cf_${cf.id}`]: val,
                                                        }))
                                                    }
                                                />
                                            </div>
                                        ))}
                                    </div>
                                )}

                                <div className="flex justify-end gap-2 pt-2">
                                    <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                                        {t('common.cancel')}
                                    </Button>
                                    <Button
                                        type="submit"
                                        disabled={submittingIssue || !applicableCustomFields || !summary.trim()}
                                        data-testid="create-issue-submit"
                                    >
                                        {submittingIssue ? t('common.creating') : t('globalCreate.createIssueButton')}
                                    </Button>
                                </div>
                            </form>
                        )}
                    </TabsContent>

                    <TabsContent value="project" className="pt-2">
                        <form onSubmit={submitProject} className="space-y-3.5">
                            <div className="space-y-1">
                                <Label htmlFor="gc-name">{t('projects.nameLabel')}</Label>
                                <Input
                                    id="gc-name"
                                    value={projectForm.data.name}
                                    onChange={(e) => {
                                        const name = e.target.value;
                                        projectForm.setData((prev) => ({
                                            ...prev,
                                            name,
                                            key:
                                                prev.key ||
                                                name
                                                    .replace(/[^A-Za-z0-9]/g, '')
                                                    .slice(0, 4)
                                                    .toUpperCase(),
                                        }));
                                    }}
                                    placeholder="Apollo Delivery"
                                    required
                                />
                                {projectForm.errors.name && (
                                    <p className="text-xs text-[var(--danger-fg)]">{projectForm.errors.name}</p>
                                )}
                            </div>

                            <div className="grid grid-cols-2 gap-3">
                                <div className="space-y-1">
                                    <Label htmlFor="gc-key">{t('projects.keyLabel')}</Label>
                                    <Input
                                        id="gc-key"
                                        value={projectForm.data.key}
                                        onChange={(e) => projectForm.setData('key', e.target.value.toUpperCase())}
                                        placeholder="APOLLO"
                                        maxLength={10}
                                        required
                                    />
                                    {projectForm.errors.key && (
                                        <p className="text-xs text-[var(--danger-fg)]">{projectForm.errors.key}</p>
                                    )}
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.templateLabel')}</Label>
                                    <Select
                                        value={projectForm.data.template}
                                        onValueChange={(val) => projectForm.setData('template', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="scrum">{t('projects.scrum')}</SelectItem>
                                            <SelectItem value="kanban">{t('projects.kanban')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>

                            <div className="space-y-1">
                                <Label htmlFor="gc-desc">{t('projects.descriptionLabel')}</Label>
                                <Textarea
                                    id="gc-desc"
                                    value={projectForm.data.description}
                                    onChange={(e) => projectForm.setData('description', e.target.value)}
                                    rows={2}
                                />
                            </div>

                            <div className="flex items-center justify-between pt-2">
                                <Link
                                    href="/projects/create"
                                    onClick={() => onOpenChange(false)}
                                    className="text-xs font-medium text-[var(--accent-fg)] hover:underline"
                                >
                                    {t('globalCreate.goToCreateProject')}
                                </Link>
                                <div className="flex gap-2">
                                    <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                                        {t('common.cancel')}
                                    </Button>
                                    <Button type="submit" disabled={projectForm.processing}>
                                        {projectForm.processing ? t('common.creating') : t('common.create')}
                                    </Button>
                                </div>
                            </div>
                        </form>
                    </TabsContent>
                </Tabs>
            </DialogContent>
        </Dialog>
    );
}
