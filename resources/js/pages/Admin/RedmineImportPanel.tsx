import {
    AlertTriangle,
    ArrowRight,
    CheckCircle2,
    ChevronDown,
    ExternalLink,
    FileText,
    FolderInput,
    FolderPlus,
    Info,
    Loader2,
    Paperclip,
    Plus,
    RefreshCw,
    ShieldAlert,
    Sparkles,
    Users,
    X,
} from 'lucide-react';
import { type FormEvent, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation, type TranslationKey } from '@/i18n';
import { request } from '@/lib/sync';

type StatusCategory = 'to_do' | 'in_progress' | 'done';
type TextFormatting = 'markdown' | 'textile' | 'plain_text';
type NamedId = { id: number; name: string };
type SourceProjectOption = NamedId & {
    total_issues?: number;
    detailed_issues?: number;
    already_imported?: number;
    attachments?: number;
};
type TargetOption = { id: number; name: string; key?: string; category?: StatusCategory };
type TargetUserOption = { id: number; name: string; email: string; username?: string };

type ImportOptions = {
    connection_id: number;
    source: {
        projects: SourceProjectOption[];
        trackers: NamedId[];
        statuses: NamedId[];
        priorities: NamedId[];
        users: NamedId[];
        total_issues: number;
        detailed_issues: number;
        already_imported: number;
        attachments_available?: number;
    };
    targets: {
        projects: TargetOption[];
        issue_types: TargetOption[];
        statuses: TargetOption[];
        priorities: TargetOption[];
        users: TargetUserOption[];
    };
    suggested: {
        projects?: Record<string, number>;
        trackers: Record<string, number>;
        statuses: Record<string, number>;
        priorities: Record<string, number>;
        users?: Record<string, number>;
        text_formatting?: TextFormatting;
    };
};

type ImportPreview = {
    seal: string;
    total_issues: number;
    to_create: number;
    already_imported: number;
    detailed_issues: number;
    pending_details: number;
    comments_available: number;
    relations_available: number;
    attachments_available?: number;
};

type ReformatResult = {
    text_formatting: TextFormatting;
    descriptions_updated: number;
    descriptions_skipped_edited: number;
    comments_updated: number;
};

type ExtrasResult = {
    wiki_pages_imported: number;
    time_entries_imported: number;
    attachments_imported: number;
    attachments_failed?: number;
    descriptions_updated?: number;
    descriptions_skipped_edited?: number;
    comments_updated?: number;
};

type ImportResult = {
    created: number;
    skipped: number;
    comments_imported: number;
    links_imported: number;
    warnings: string[];
    target_projects: { id: number; key: string; name: string; url: string }[];
};

type MapState = Record<string, string>;

function toNumberRecord(map: MapState): Record<string, number> {
    const out: Record<string, number> = {};
    for (const [k, v] of Object.entries(map)) {
        const n = Number(v);
        if (Number.isSafeInteger(n) && n > 0) out[k] = n;
    }
    return out;
}

function guessStatusCategory(name: string): StatusCategory {
    const lower = name.trim().toLowerCase();
    if (/(resolved|closed|done|reject|cancel|complet|finish|hoàn thành|đóng|hủy|từ chối)/.test(lower)) {
        return 'done';
    }
    if (/(progress|assigned|review|test|qa|verif|doing|dev|active|implement|đang|kiểm thử|duyệt)/.test(lower)) {
        return 'in_progress';
    }
    return 'to_do';
}

function statusCategoryKey(category: StatusCategory | undefined): TranslationKey {
    switch (category) {
        case 'done':
            return 'redmine.import.statusCategories.done';
        case 'in_progress':
            return 'redmine.import.statusCategories.in_progress';
        default:
            return 'redmine.import.statusCategories.to_do';
    }
}

function formatUserOption(user: TargetUserOption): string {
    if (user.username) {
        return `${user.name} (@${user.username})`;
    }
    return user.email ? `${user.name} · ${user.email}` : user.name;
}

function suggestProjectKey(name: string): string {
    const ascii = name
        .normalize('NFD')
        .replace(/[\u0300-\u036f]/g, '')
        .replace(/đ/gi, 'D')
        .toUpperCase();
    const words = ascii.match(/[A-Z0-9]+/g) ?? [];
    const firstWord = words[0];
    if (!firstWord) return '';
    if (words.length === 1) {
        return firstWord.replace(/^[^A-Z]+/, '').slice(0, 10);
    }
    const firstAlpha = words.find((w) => /^[A-Z]/.test(w)) ?? firstWord;
    if (firstAlpha.length >= 2 && firstAlpha.length <= 6 && words.length <= 2) {
        return firstAlpha;
    }
    const initials = words
        .map((w) => w[0])
        .join('')
        .replace(/^[^A-Z]+/, '');
    if (initials.length >= 2) {
        return initials.slice(0, 10);
    }
    return words
        .join('')
        .replace(/^[^A-Z]+/, '')
        .slice(0, 6);
}

export default function RedmineImportPanel({
    connectionId,
    scannedTotal,
    scopeKey = '',
    streamCounts,
    onImported,
}: {
    connectionId: number;
    scannedTotal: number;
    scopeKey?: string;
    streamCounts?: Record<string, { issues: number; details: number }>;
    onImported?: () => void;
}) {
    const { t } = useTranslation();
    const [options, setOptions] = useState<ImportOptions>();
    const [loading, setLoading] = useState(false);
    const [submitting, setSubmitting] = useState(false);
    const [error, setError] = useState('');

    const [projectMap, setProjectMap] = useState<MapState>({});
    const [selectedProjects, setSelectedProjects] = useState<Record<string, boolean>>({});
    const [trackerMap, setTrackerMap] = useState<MapState>({});
    const [statusMap, setStatusMap] = useState<MapState>({});
    const [priorityMap, setPriorityMap] = useState<MapState>({});
    const [userMap, setUserMap] = useState<MapState>({});
    const [textFormatting, setTextFormatting] = useState<TextFormatting>('markdown');
    const formatTouchedRef = useRef(false);
    const [reformatting, setReformatting] = useState(false);
    const [reformatResult, setReformatResult] = useState<ReformatResult | null>(null);
    const [importingExtras, setImportingExtras] = useState(false);
    const [extrasResult, setExtrasResult] = useState<ExtrasResult | null>(null);

    const [showNewProject, setShowNewProject] = useState(false);
    const [creatingForSource, setCreatingForSource] = useState<NamedId | null>(null);
    const [newKey, setNewKey] = useState('');
    const [newName, setNewName] = useState('');
    const [newTemplate, setNewTemplate] = useState<'kanban' | 'scrum'>('scrum');
    const [creatingProject, setCreatingProject] = useState(false);
    const selectAllRef = useRef<HTMLInputElement>(null);
    const newProjectKeyRef = useRef<HTMLInputElement>(null);

    const [showNewIssueType, setShowNewIssueType] = useState(false);
    const [newIssueTypeName, setNewIssueTypeName] = useState('');
    const [issueTypeDialogError, setIssueTypeDialogError] = useState('');
    const [creatingIssueType, setCreatingIssueType] = useState(false);
    const [quickCreatingTrackerId, setQuickCreatingTrackerId] = useState<number | null>(null);

    const [showNewStatus, setShowNewStatus] = useState(false);
    const [newStatusName, setNewStatusName] = useState('');
    const [newStatusCategory, setNewStatusCategory] = useState<StatusCategory>('in_progress');
    const [pendingStatusSource, setPendingStatusSource] = useState<NamedId | null>(null);
    const [statusDialogError, setStatusDialogError] = useState('');
    const [creatingStatus, setCreatingStatus] = useState(false);

    const [preview, setPreview] = useState<ImportPreview>();
    const [result, setResult] = useState<ImportResult>();
    const [stepError, setStepError] = useState('');
    const resultRef = useRef<HTMLDivElement>(null);

    function getProjectTotal(project: SourceProjectOption): number | undefined {
        return project.total_issues ?? streamCounts?.[String(project.id)]?.issues;
    }

    function getProjectDetailed(project: SourceProjectOption): number | undefined {
        return project.detailed_issues ?? streamCounts?.[String(project.id)]?.details;
    }

    async function loadOptions() {
        setLoading(true);
        setError('');
        setPreview(undefined);
        try {
            const data = await request<ImportOptions>(`redmine/${connectionId}/import/options`);
            if (!formatTouchedRef.current && data.suggested.text_formatting) {
                setTextFormatting(data.suggested.text_formatting);
            }
            setOptions(data);
            setProjectMap((prev) => {
                const next = { ...prev };
                for (const p of data.source.projects) {
                    const key = String(p.id);
                    if (!next[key]) {
                        const suggested = data.suggested.projects?.[key];
                        if (suggested) {
                            next[key] = String(suggested);
                        } else if (data.targets.projects.length === 1 && data.source.projects.length === 1) {
                            next[key] = String(data.targets.projects[0].id);
                        }
                    }
                }
                return next;
            });
            setSelectedProjects((prev) => {
                const next: Record<string, boolean> = {};
                for (const p of data.source.projects) {
                    if ((getProjectTotal(p) ?? 1) <= 0) continue;
                    const key = String(p.id);
                    next[key] = key in prev ? prev[key] : true;
                }
                return next;
            });
            setTrackerMap((prev) => {
                const next: MapState = {};
                for (const item of data.source.trackers) {
                    const key = String(item.id);
                    next[key] = prev[key] || String(data.suggested.trackers[key] ?? '');
                }
                return next;
            });
            setStatusMap((prev) => {
                const next: MapState = {};
                for (const item of data.source.statuses) {
                    const key = String(item.id);
                    next[key] = prev[key] || String(data.suggested.statuses[key] ?? '');
                }
                return next;
            });
            setPriorityMap((prev) => {
                const next: MapState = {};
                for (const item of data.source.priorities) {
                    const key = String(item.id);
                    next[key] = prev[key] || String(data.suggested.priorities[key] ?? '');
                }
                return next;
            });
            setUserMap((prev) => {
                const next: MapState = { ...prev };
                for (const u of data.source.users) {
                    const key = String(u.id);
                    if (!(key in next)) {
                        const suggested = data.suggested.users?.[key];
                        if (suggested) {
                            next[key] = String(suggested);
                        }
                    }
                }
                return next;
            });
        } catch (code) {
            setError(code === 403 ? t('redmine.import.errors.loadForbidden') : t('redmine.import.errors.loadFailed'));
        } finally {
            setLoading(false);
        }
    }

    useEffect(() => {
        formatTouchedRef.current = false;
        setReformatResult(null);
        setExtrasResult(null);
    }, [connectionId]);

    useEffect(() => {
        if (scannedTotal > 0) {
            void loadOptions();
        }
    }, [connectionId, scannedTotal, scopeKey]);

    const selectableProjects = options ? options.source.projects.filter((p) => (getProjectTotal(p) ?? 1) > 0) : [];
    const selectedSourceProjects = selectableProjects.filter((p) => Boolean(selectedProjects[String(p.id)]));
    const selectedAlreadyImported = selectedSourceProjects.reduce((sum, p) => sum + (p.already_imported ?? 0), 0);
    const selectedAttachments = selectedSourceProjects.reduce((sum, p) => sum + (p.attachments ?? 0), 0);
    const selectedProjectsMapped =
        selectedSourceProjects.length > 0 && selectedSourceProjects.every((p) => Number(projectMap[String(p.id)]) > 0);
    const anyBusy = submitting || reformatting || importingExtras;
    const allSelectableChecked =
        selectableProjects.length > 0 && selectedSourceProjects.length === selectableProjects.length;
    const someSelectableChecked =
        selectedSourceProjects.length > 0 && selectedSourceProjects.length < selectableProjects.length;

    useEffect(() => {
        if (selectAllRef.current) {
            selectAllRef.current.indeterminate = someSelectableChecked;
        }
    }, [someSelectableChecked]);

    const mappingPayload = () => {
        const filteredProjects: MapState = {};
        if (options) {
            for (const p of options.source.projects) {
                const key = String(p.id);
                if ((getProjectTotal(p) ?? 1) > 0 && selectedProjects[key] && projectMap[key]) {
                    filteredProjects[key] = projectMap[key];
                }
            }
        }
        return {
            projects: toNumberRecord(filteredProjects),
            trackers: toNumberRecord(trackerMap),
            statuses: toNumberRecord(statusMap),
            priorities: toNumberRecord(priorityMap),
            users: toNumberRecord(userMap),
            text_formatting: textFormatting,
        };
    };

    const isMappingComplete =
        !!options &&
        options.source.total_issues > 0 &&
        selectedSourceProjects.length > 0 &&
        selectedSourceProjects.every((p) => Number(projectMap[String(p.id)]) > 0) &&
        options.source.trackers.every((item) => Number(trackerMap[String(item.id)]) > 0) &&
        options.source.statuses.every((item) => Number(statusMap[String(item.id)]) > 0) &&
        options.source.priorities.every((item) => Number(priorityMap[String(item.id)]) > 0);

    function openQuickCreateProject(src: SourceProjectOption) {
        setCreatingForSource({ id: src.id, name: src.name });
        setNewName(src.name.slice(0, 120));
        setNewKey(suggestProjectKey(src.name));
        setShowNewProject(true);
        requestAnimationFrame(() => {
            newProjectKeyRef.current?.focus();
            newProjectKeyRef.current?.select();
        });
    }

    async function handleCreateProject() {
        if (!newKey.trim() || !newName.trim() || creatingProject) return;
        setCreatingProject(true);
        setError('');
        try {
            const created = await request<{ id: number; key: string; name: string }>(
                `redmine/${connectionId}/import/project`,
                {
                    key: newKey.trim().toUpperCase(),
                    name: newName.trim(),
                    template: newTemplate,
                },
            );
            setOptions((prev) =>
                prev
                    ? {
                          ...prev,
                          targets: {
                              ...prev.targets,
                              projects: [...prev.targets.projects, created],
                          },
                      }
                    : prev,
            );
            // Auto-assign to the requested source row, or the first unmapped selected Redmine project
            if (options) {
                const targetSource =
                    (creatingForSource && options.source.projects.find((p) => p.id === creatingForSource.id)) ||
                    selectedSourceProjects.find((p) => !projectMap[String(p.id)]) ||
                    options.source.projects.find((p) => !projectMap[String(p.id)]) ||
                    options.source.projects[0];
                if (targetSource) {
                    const targetKey = String(targetSource.id);
                    setProjectMap((prev) => ({ ...prev, [targetKey]: String(created.id) }));
                    if ((getProjectTotal(targetSource) ?? 1) > 0) {
                        setSelectedProjects((prev) => ({ ...prev, [targetKey]: true }));
                    }
                }
            }
            setCreatingForSource(null);
            setShowNewProject(false);
            setPreview(undefined);
            setNewKey('');
            setNewName('');
        } catch (code) {
            setError(
                code === 422
                    ? t('redmine.import.errors.createProjectInvalid')
                    : t('redmine.import.errors.createProjectForbidden'),
            );
        } finally {
            setCreatingProject(false);
        }
    }

    function openCreateIssueTypeDialog() {
        setNewIssueTypeName('');
        setIssueTypeDialogError('');
        setShowNewIssueType(true);
    }

    async function handleCreateIssueType(nameInput?: string, bindTrackerId?: number) {
        const trimmed = (nameInput ?? newIssueTypeName).trim();
        if (!trimmed || creatingIssueType) return;
        setCreatingIssueType(true);
        if (bindTrackerId !== undefined) setQuickCreatingTrackerId(bindTrackerId);
        setError('');
        setIssueTypeDialogError('');
        try {
            const created = await request<{ id: number; name: string }>(`redmine/${connectionId}/import/issue-type`, {
                name: trimmed,
            });
            setOptions((prev) =>
                prev
                    ? {
                          ...prev,
                          targets: {
                              ...prev.targets,
                              issue_types: [...prev.targets.issue_types, created],
                          },
                      }
                    : prev,
            );
            if (bindTrackerId !== undefined) {
                setTrackerMap((prev) => ({ ...prev, [String(bindTrackerId)]: String(created.id) }));
            } else if (options) {
                const lower = created.name.trim().toLowerCase();
                const matching = options.source.trackers.filter((t) => t.name.trim().toLowerCase() === lower);
                if (matching.length > 0) {
                    setTrackerMap((prev) => {
                        const next = { ...prev };
                        for (const item of matching) {
                            next[String(item.id)] = String(created.id);
                        }
                        return next;
                    });
                }
            }
            if (nameInput === undefined) {
                setNewIssueTypeName('');
                setShowNewIssueType(false);
            }
            setPreview(undefined);
        } catch (code) {
            const message =
                code === 422
                    ? t('redmine.import.errors.createIssueTypeInvalid')
                    : t('redmine.import.errors.createIssueTypeForbidden');
            if (nameInput === undefined) {
                setIssueTypeDialogError(message);
            } else {
                setError(message);
            }
        } finally {
            setCreatingIssueType(false);
            setQuickCreatingTrackerId(null);
        }
    }

    function openCreateStatusFor(src?: NamedId) {
        setNewStatusName(src?.name ?? '');
        setNewStatusCategory(src ? guessStatusCategory(src.name) : 'in_progress');
        setPendingStatusSource(src ?? null);
        setStatusDialogError('');
        setShowNewStatus(true);
    }

    async function handleCreateStatus(event?: FormEvent) {
        event?.preventDefault();
        const trimmed = newStatusName.trim();
        if (!trimmed || creatingStatus) return;
        setCreatingStatus(true);
        setError('');
        setStatusDialogError('');
        try {
            const targetProjectIds = Array.from(
                new Set(
                    Object.values(projectMap)
                        .map(Number)
                        .filter((n) => Number.isSafeInteger(n) && n > 0),
                ),
            );
            const created = await request<{ id: number; name: string; category: StatusCategory }>(
                `redmine/${connectionId}/import/status`,
                {
                    name: trimmed,
                    category: newStatusCategory,
                    target_project_ids: targetProjectIds,
                },
            );
            setOptions((prev) =>
                prev
                    ? {
                          ...prev,
                          targets: {
                              ...prev.targets,
                              statuses: [...prev.targets.statuses, created],
                          },
                      }
                    : prev,
            );
            if (pendingStatusSource !== null) {
                setStatusMap((prev) => ({ ...prev, [String(pendingStatusSource.id)]: String(created.id) }));
            } else if (options) {
                const lower = created.name.trim().toLowerCase();
                const matching = options.source.statuses.filter((s) => s.name.trim().toLowerCase() === lower);
                if (matching.length > 0) {
                    setStatusMap((prev) => {
                        const next = { ...prev };
                        for (const item of matching) {
                            next[String(item.id)] = String(created.id);
                        }
                        return next;
                    });
                }
            }
            setNewStatusName('');
            setPendingStatusSource(null);
            setShowNewStatus(false);
            setPreview(undefined);
        } catch (code) {
            setStatusDialogError(
                code === 422
                    ? t('redmine.import.errors.createStatusInvalid')
                    : t('redmine.import.errors.createStatusForbidden'),
            );
        } finally {
            setCreatingStatus(false);
        }
    }

    async function handleReformat() {
        if (selectedSourceProjects.length === 0 || anyBusy) return;
        setReformatting(true);
        setError('');
        setStepError('');
        setReformatResult(null);
        try {
            const data = await request<ReformatResult>(`redmine/${connectionId}/import/reformat`, {
                project_ids: selectedSourceProjects.map((p) => p.id),
                text_formatting: textFormatting,
                users: toNumberRecord(userMap),
            });
            setReformatResult(data);
            toast.success(
                t('redmine.import.formatting.reformatToast', {
                    descriptions: data.descriptions_updated,
                    comments: data.comments_updated,
                }),
            );
        } catch (code) {
            const message =
                code === 403
                    ? t('redmine.import.errors.reformatForbidden')
                    : code === 408 || code === 503 || code === 504
                      ? t('redmine.import.errors.applyTimeout')
                      : t('redmine.import.errors.reformatFailed');
            setError(message);
            toast.error(message);
        } finally {
            setReformatting(false);
        }
    }

    async function handleImportExtras() {
        if (!selectedProjectsMapped || anyBusy) return;
        setImportingExtras(true);
        setError('');
        setStepError('');
        setExtrasResult(null);
        try {
            const data = await request<ExtrasResult>(`redmine/${connectionId}/import/extras`, {
                mapping: mappingPayload(),
            });
            setExtrasResult(data);
            toast.success(
                t('redmine.import.formatting.extrasToast', {
                    attachments: data.attachments_imported,
                    wikis: data.wiki_pages_imported,
                    worklogs: data.time_entries_imported,
                }),
            );
            onImported?.();
        } catch (code) {
            const message =
                code === 403
                    ? t('redmine.import.errors.extrasForbidden')
                    : code === 408 || code === 503 || code === 504
                      ? t('redmine.import.errors.applyTimeout')
                      : t('redmine.import.errors.extrasFailed');
            setError(message);
            toast.error(message);
        } finally {
            setImportingExtras(false);
        }
    }

    async function handlePreview() {
        if (!isMappingComplete || submitting) return;
        setSubmitting(true);
        setError('');
        setStepError('');
        setResult(undefined);
        try {
            const data = await request<ImportPreview>(`redmine/${connectionId}/import/preview`, {
                mapping: mappingPayload(),
            });
            setPreview(data);
        } catch (code) {
            const message =
                code === 403
                    ? t('redmine.import.errors.previewForbidden')
                    : code === 422
                      ? t('redmine.import.errors.previewInvalid')
                      : t('redmine.import.errors.previewFailed');
            setError(message);
            setStepError(message);
            toast.error(message);
        } finally {
            setSubmitting(false);
        }
    }

    async function handleApply() {
        if (!preview || !isMappingComplete || submitting) return;
        setSubmitting(true);
        setError('');
        setStepError('');
        try {
            const data = await request<ImportResult>(`redmine/${connectionId}/import/apply`, {
                mapping: mappingPayload(),
                seal: preview.seal,
            });
            setResult(data);
            setPreview(undefined);
            toast.success(
                t('redmine.import.importedToast', {
                    created: data.created,
                    skipped: data.skipped,
                }),
            );
            requestAnimationFrame(() => {
                resultRef.current?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
            });
            void loadOptions();
            onImported?.();
        } catch (code) {
            const message =
                code === 409
                    ? t('redmine.import.errors.applyStale')
                    : code === 403
                      ? t('redmine.import.errors.applyForbidden')
                      : code === 422
                        ? t('redmine.import.errors.previewInvalid')
                        : code === 408 || code === 503 || code === 504
                          ? t('redmine.import.errors.applyTimeout')
                          : typeof code === 'number'
                            ? t('redmine.import.errors.applyFailedWithCode', { code })
                            : t('redmine.import.errors.applyFailed');
            setError(message);
            setStepError(message);
            toast.error(message);
        } finally {
            setSubmitting(false);
        }
    }

    if (scannedTotal === 0) return null;

    return (
        <section
            className="overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] text-sm"
            data-testid="redmine-import-panel"
        >
            {/* Header */}
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3">
                <div className="flex flex-wrap items-center gap-2">
                    <FolderInput className="size-4 text-[var(--accent-fg)]" />
                    <h3 className="font-semibold text-[var(--text-primary)]">{t('redmine.import.title')}</h3>
                    {options && (
                        <>
                            <Badge variant="primary">
                                {t('redmine.import.issuesCount', { count: options.source.total_issues })}
                            </Badge>
                            <Badge
                                variant={
                                    options.source.detailed_issues === options.source.total_issues
                                        ? 'success'
                                        : 'warning'
                                }
                            >
                                {t('redmine.import.detailsCount', {
                                    detailed: options.source.detailed_issues,
                                    total: options.source.total_issues,
                                })}
                            </Badge>
                            {options.source.already_imported > 0 && (
                                <Badge variant="success">
                                    {t('redmine.import.importedCount', { count: options.source.already_imported })}
                                </Badge>
                            )}
                        </>
                    )}
                </div>
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={loading || submitting}
                    onClick={() => void loadOptions()}
                >
                    <RefreshCw className={`size-3.5 ${loading ? 'animate-spin' : ''}`} />
                    {t('redmine.import.refreshMapping')}
                </Button>
            </div>

            <div className="space-y-5 p-4 text-xs">
                {loading && !options && (
                    <p className="flex items-center gap-2 text-[var(--text-muted)]">
                        <Loader2 className="size-4 animate-spin" />
                        <span>{t('redmine.import.loading')}</span>
                    </p>
                )}

                {error && (
                    <p
                        role="alert"
                        className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3.5 py-2.5 text-xs text-[var(--danger-fg)]"
                    >
                        <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                        <span>{error}</span>
                    </p>
                )}

                {result && (
                    <div
                        ref={resultRef}
                        className="space-y-3 rounded-lg border border-[var(--status-done-fg)]/25 bg-[var(--status-done-bg)] p-4 text-[var(--status-done-fg)]"
                    >
                        <div className="flex items-center gap-2 text-sm font-semibold">
                            <CheckCircle2 className="size-4 shrink-0" />
                            <span>{t('redmine.import.resultTitle')}</span>
                        </div>
                        <div className="flex flex-wrap gap-3 text-xs">
                            <span>
                                {t('redmine.import.createdLabel')}: <strong>{result.created}</strong>
                            </span>
                            <span>
                                {t('redmine.import.skippedLabel')}: <strong>{result.skipped}</strong>
                            </span>
                            <span>
                                {t('redmine.import.commentsLabel')}: <strong>{result.comments_imported}</strong>
                            </span>
                            <span>
                                {t('redmine.import.linksLabel')}: <strong>{result.links_imported}</strong>
                            </span>
                        </div>
                        {result.target_projects.length > 0 && (
                            <div className="flex flex-wrap gap-2 pt-1">
                                {result.target_projects.map((p) => (
                                    <Button key={p.id} asChild size="sm" variant="outline">
                                        <a href={p.url}>
                                            <span>
                                                {t('redmine.import.openProject')} {p.key} · {p.name}
                                            </span>
                                            <ExternalLink className="size-3.5" />
                                        </a>
                                    </Button>
                                ))}
                                {selectedProjectsMapped && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        disabled={anyBusy}
                                        onClick={() => void handleImportExtras()}
                                    >
                                        {importingExtras ? (
                                            <Loader2 className="size-3.5 animate-spin" />
                                        ) : (
                                            <Paperclip className="size-3.5" />
                                        )}
                                        <span>
                                            {importingExtras
                                                ? t('redmine.import.formatting.importingExtrasButton')
                                                : t('redmine.import.formatting.importExtrasButton')}
                                        </span>
                                    </Button>
                                )}
                            </div>
                        )}
                        {result.warnings.length > 0 && (
                            <details className="rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-2.5 text-[var(--text-secondary)]">
                                <summary className="cursor-pointer font-medium">
                                    {t('redmine.import.workflowNotices')} ({result.warnings.length})
                                </summary>
                                <ul className="mt-2 list-disc space-y-1 pl-4">
                                    {result.warnings.map((w, i) => (
                                        <li key={i}>{w}</li>
                                    ))}
                                </ul>
                            </details>
                        )}
                    </div>
                )}

                {options && options.source.total_issues > 0 && (
                    <>
                        {options.source.detailed_issues < options.source.total_issues && (
                            <div className="flex items-start gap-2 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3.5 py-2.5 text-[var(--warning-fg)]">
                                <Info className="mt-0.5 size-4 shrink-0" />
                                <p>
                                    {t('redmine.import.partialDetailsBanner', {
                                        detailed: options.source.detailed_issues,
                                        total: options.source.total_issues,
                                    })}
                                </p>
                            </div>
                        )}

                        {/* Step 1: Target Projects */}
                        <div className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <div className="flex flex-wrap items-center gap-2">
                                    <h4 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('redmine.import.stepTargetProject')}
                                    </h4>
                                    {options.source.projects.length > 0 && (
                                        <Badge variant={selectedSourceProjects.length > 0 ? 'primary' : 'default'}>
                                            {t('redmine.import.selectedProjectsBadge', {
                                                selected: selectedSourceProjects.length,
                                                total: options.source.projects.length,
                                            })}
                                        </Badge>
                                    )}
                                </div>
                            </div>

                            <div className="max-h-96 overflow-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)]">
                                <table className="w-full text-left text-xs" data-testid="redmine-import-projects-table">
                                    <thead className="sticky top-0 z-10 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[11px] uppercase text-[var(--text-muted)]">
                                        <tr>
                                            <th className="w-10 px-3 py-2 text-center font-medium">
                                                <input
                                                    ref={selectAllRef}
                                                    type="checkbox"
                                                    className="size-3.5 cursor-pointer accent-[var(--accent-primary)] disabled:cursor-not-allowed disabled:opacity-50"
                                                    aria-label={t('redmine.import.projectTable.selectAll')}
                                                    disabled={selectableProjects.length === 0}
                                                    checked={allSelectableChecked}
                                                    onChange={(event) => {
                                                        const checked = event.target.checked;
                                                        const next: Record<string, boolean> = {};
                                                        for (const p of selectableProjects) {
                                                            next[String(p.id)] = checked;
                                                        }
                                                        setSelectedProjects(next);
                                                        setPreview(undefined);
                                                    }}
                                                    data-testid="redmine-import-select-all"
                                                />
                                            </th>
                                            <th className="px-3 py-2 font-medium">
                                                {t('redmine.import.projectTable.sourceProject')}
                                            </th>
                                            <th className="px-3 py-2 font-medium">
                                                {t('redmine.import.projectTable.stagedProgress')}
                                            </th>
                                            <th className="w-7 px-1 py-2" aria-hidden="true" />
                                            <th className="min-w-[240px] px-3 py-2 font-medium">
                                                {t('redmine.import.projectTable.targetProject')}
                                            </th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[var(--border-subtle)]">
                                        {options.source.projects.map((src) => {
                                            const key = String(src.id);
                                            const total = getProjectTotal(src);
                                            const detailed = getProjectDetailed(src);
                                            const imported = src.already_imported ?? 0;
                                            const hasIssues = (total ?? 1) > 0;
                                            const checked = hasIssues && Boolean(selectedProjects[key]);
                                            const allImported = total !== undefined && total > 0 && imported >= total;
                                            const partialDetails =
                                                total !== undefined && detailed !== undefined && detailed < total;
                                            return (
                                                <tr
                                                    key={src.id}
                                                    className={`transition-colors ${
                                                        checked
                                                            ? 'hover:bg-[var(--bg-hover)]/40'
                                                            : 'bg-[var(--bg-surface)]/40 opacity-70'
                                                    }`}
                                                >
                                                    <td className="px-3 py-2.5 text-center align-middle">
                                                        <input
                                                            type="checkbox"
                                                            className="size-3.5 cursor-pointer accent-[var(--accent-primary)] disabled:cursor-not-allowed disabled:opacity-50"
                                                            aria-label={`${src.name} #${src.id}`}
                                                            disabled={!hasIssues}
                                                            checked={checked}
                                                            onChange={(event) => {
                                                                const isChecked = event.target.checked;
                                                                setSelectedProjects((prev) => ({
                                                                    ...prev,
                                                                    [key]: isChecked,
                                                                }));
                                                                setPreview(undefined);
                                                            }}
                                                            data-testid={`redmine-import-select-${src.id}`}
                                                        />
                                                    </td>
                                                    <td className="px-3 py-2.5 align-middle">
                                                        <div className="min-w-0 font-medium text-[var(--text-primary)]">
                                                            <bdi>{src.name}</bdi>{' '}
                                                            <span className="font-mono font-normal text-[var(--text-muted)]">
                                                                #{src.id}
                                                            </span>
                                                        </div>
                                                    </td>
                                                    <td className="px-3 py-2.5 align-middle">
                                                        {!hasIssues ? (
                                                            <span className="text-[var(--text-muted)]">
                                                                {t('redmine.import.projectTable.notScanned')}
                                                            </span>
                                                        ) : total !== undefined ? (
                                                            <div className="flex flex-wrap items-center gap-1.5">
                                                                <span className="tabular-nums text-[var(--text-secondary)]">
                                                                    {src.already_imported !== undefined
                                                                        ? t('redmine.import.projectTable.counts', {
                                                                              total: total.toLocaleString(),
                                                                              imported: imported.toLocaleString(),
                                                                          })
                                                                        : t('redmine.import.issuesCount', {
                                                                              count: total.toLocaleString(),
                                                                          })}
                                                                </span>
                                                                {allImported && (
                                                                    <Badge variant="success">
                                                                        {t('redmine.import.projectTable.allImported')}
                                                                    </Badge>
                                                                )}
                                                                {partialDetails && (
                                                                    <Badge variant="warning">
                                                                        {t('redmine.import.detailsCount', {
                                                                            detailed: detailed.toLocaleString(),
                                                                            total: total.toLocaleString(),
                                                                        })}
                                                                    </Badge>
                                                                )}
                                                            </div>
                                                        ) : (
                                                            <span className="text-[var(--text-muted)]">—</span>
                                                        )}
                                                    </td>
                                                    <td className="px-1 py-2.5 text-center align-middle">
                                                        <ArrowRight className="mx-auto size-3.5 text-[var(--text-muted)]" />
                                                    </td>
                                                    <td className="px-3 py-2.5 align-middle">
                                                        <div className="flex min-w-0 items-center gap-1.5">
                                                            <Select
                                                                disabled={!checked}
                                                                value={projectMap[key] ?? ''}
                                                                onValueChange={(val) => {
                                                                    setProjectMap((prev) => ({
                                                                        ...prev,
                                                                        [key]: val,
                                                                    }));
                                                                    setPreview(undefined);
                                                                }}
                                                            >
                                                                <SelectTrigger
                                                                    className="min-w-0 flex-1"
                                                                    data-testid={`redmine-map-proj-${src.id}`}
                                                                >
                                                                    <SelectValue
                                                                        placeholder={
                                                                            checked
                                                                                ? t(
                                                                                      'redmine.import.selectProjectPlaceholder',
                                                                                  )
                                                                                : t(
                                                                                      'redmine.import.projectTable.skippedHint',
                                                                                  )
                                                                        }
                                                                    />
                                                                </SelectTrigger>
                                                                <SelectContent>
                                                                    {options.targets.projects.map((dst) => (
                                                                        <SelectItem key={dst.id} value={String(dst.id)}>
                                                                            {dst.key ? `${dst.key} · ` : ''}
                                                                            {dst.name}
                                                                        </SelectItem>
                                                                    ))}
                                                                </SelectContent>
                                                            </Select>
                                                            {hasIssues && (
                                                                <Button
                                                                    type="button"
                                                                    size="sm"
                                                                    variant="outline"
                                                                    className="shrink-0 px-2"
                                                                    title={t(
                                                                        'redmine.import.projectTable.quickCreateTitle',
                                                                        { name: src.name },
                                                                    )}
                                                                    aria-label={t(
                                                                        'redmine.import.projectTable.quickCreateTitle',
                                                                        { name: src.name },
                                                                    )}
                                                                    data-testid={`redmine-quick-create-proj-${src.id}`}
                                                                    onClick={() => openQuickCreateProject(src)}
                                                                >
                                                                    <Plus className="size-3.5 text-[var(--accent-fg)]" />
                                                                </Button>
                                                            )}
                                                        </div>
                                                        {hasIssues && !checked && (
                                                            <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                                                {t('redmine.import.projectTable.skippedHint')}
                                                            </p>
                                                        )}
                                                    </td>
                                                </tr>
                                            );
                                        })}
                                    </tbody>
                                </table>
                            </div>

                            <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)]">
                                <button
                                    type="button"
                                    aria-expanded={showNewProject}
                                    onClick={() => {
                                        setShowNewProject((open) => {
                                            if (open) setCreatingForSource(null);
                                            return !open;
                                        });
                                    }}
                                    className="flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-2 text-left text-xs font-medium text-[var(--text-primary)] select-none hover:bg-[var(--bg-hover)]/50"
                                >
                                    <span className="flex items-center gap-1.5">
                                        <FolderPlus className="size-3.5 text-[var(--accent-fg)]" />
                                        <span>{t('redmine.import.createProjectToggle')}</span>
                                    </span>
                                    <ChevronDown
                                        className={`size-3.5 text-[var(--text-muted)] transition-transform ${
                                            showNewProject ? 'rotate-180' : ''
                                        }`}
                                    />
                                </button>
                                {showNewProject && (
                                    <div className="space-y-2 border-t border-[var(--border-subtle)] p-3">
                                        {creatingForSource && (
                                            <div className="flex items-center gap-1.5">
                                                <span className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-0.5 text-[11px] text-[var(--text-secondary)]">
                                                    <span className="font-medium text-[var(--text-primary)]">
                                                        {creatingForSource.name}
                                                    </span>
                                                    <span className="font-mono text-[var(--text-muted)]">
                                                        #{creatingForSource.id}
                                                    </span>
                                                    <button
                                                        type="button"
                                                        onClick={() => setCreatingForSource(null)}
                                                        aria-label={t('common.close')}
                                                        className="ml-0.5 rounded-full p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                                    >
                                                        <X className="size-3" />
                                                    </button>
                                                </span>
                                            </div>
                                        )}
                                        <div className="flex flex-wrap items-center gap-2">
                                            <Input
                                                ref={newProjectKeyRef}
                                                className="max-w-32"
                                                placeholder={t('redmine.import.newProjectKeyPlaceholder')}
                                                value={newKey}
                                                maxLength={10}
                                                onChange={(e) => setNewKey(e.target.value.toUpperCase())}
                                            />
                                            <Input
                                                className="min-w-[180px] flex-1"
                                                placeholder={t('redmine.import.newProjectNamePlaceholder')}
                                                value={newName}
                                                maxLength={120}
                                                onChange={(e) => setNewName(e.target.value)}
                                            />
                                            <Select
                                                value={newTemplate}
                                                onValueChange={(v) => setNewTemplate(v as 'kanban' | 'scrum')}
                                            >
                                                <SelectTrigger className="w-28">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="scrum">Scrum</SelectItem>
                                                    <SelectItem value="kanban">Kanban</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={
                                                    creatingProject || newKey.trim().length < 2 || !newName.trim()
                                                }
                                                onClick={() => void handleCreateProject()}
                                            >
                                                {creatingProject
                                                    ? t('redmine.import.creating')
                                                    : t('redmine.import.createAndSelect')}
                                            </Button>
                                        </div>
                                    </div>
                                )}
                            </div>
                        </div>

                        {/* Step 2: Field mappings (Many-to-1 allowed) */}
                        <div className="grid gap-4 lg:grid-cols-3">
                            {/* Trackers */}
                            <div className="min-w-0 space-y-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                                <div className="flex items-center justify-between gap-2">
                                    <h4 className="truncate text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('redmine.import.stepTrackers')}
                                    </h4>
                                    <button
                                        type="button"
                                        onClick={openCreateIssueTypeDialog}
                                        className="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-2 py-0.5 text-[11px] font-medium text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)]"
                                        data-testid="redmine-open-new-type-dialog"
                                    >
                                        <Plus className="size-3 text-[var(--accent-fg)]" />
                                        <span>{t('redmine.import.createNew')}</span>
                                    </button>
                                </div>
                                {options.source.trackers.map((src) => {
                                    const hasExactType = options.targets.issue_types.some(
                                        (t) => t.name.trim().toLowerCase() === src.name.trim().toLowerCase(),
                                    );
                                    const isQuickCreating = quickCreatingTrackerId === src.id;
                                    return (
                                        <div key={src.id} className="space-y-1">
                                            <div className="flex items-center justify-between gap-2">
                                                <span className="truncate font-medium text-[var(--text-primary)]">
                                                    {src.name}
                                                </span>
                                                {!hasExactType && (
                                                    <button
                                                        type="button"
                                                        disabled={creatingIssueType}
                                                        title={t('redmine.import.quickCreateIssueTypeTitle', {
                                                            name: src.name,
                                                        })}
                                                        onClick={() => void handleCreateIssueType(src.name, src.id)}
                                                        className="inline-flex shrink-0 items-center gap-0.5 rounded px-1.5 py-0.5 text-[11px] font-medium text-[var(--accent-fg)] transition-colors hover:bg-[var(--accent-subtle)] disabled:opacity-50"
                                                        data-testid={`redmine-quick-type-${src.id}`}
                                                    >
                                                        {isQuickCreating ? (
                                                            <Loader2 className="size-3 animate-spin" />
                                                        ) : (
                                                            <Plus className="size-3" />
                                                        )}
                                                        <span>{t('redmine.import.createNew')}</span>
                                                    </button>
                                                )}
                                            </div>
                                            <Select
                                                value={trackerMap[String(src.id)] ?? ''}
                                                onValueChange={(val) => {
                                                    setTrackerMap((prev) => ({ ...prev, [String(src.id)]: val }));
                                                    setPreview(undefined);
                                                }}
                                            >
                                                <SelectTrigger className="h-8 w-full min-w-0 text-xs">
                                                    <SelectValue
                                                        placeholder={t('redmine.import.selectTypePlaceholder')}
                                                    />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {options.targets.issue_types.map((dst) => (
                                                        <SelectItem key={dst.id} value={String(dst.id)}>
                                                            {dst.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    );
                                })}
                            </div>

                            {/* Statuses */}
                            <div className="min-w-0 space-y-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                                <div className="flex items-center justify-between gap-2">
                                    <h4 className="truncate text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('redmine.import.stepStatuses')}
                                    </h4>
                                    <button
                                        type="button"
                                        onClick={() => openCreateStatusFor()}
                                        className="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-2 py-0.5 text-[11px] font-medium text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)]"
                                        data-testid="redmine-open-new-status-dialog"
                                    >
                                        <Plus className="size-3 text-[var(--accent-fg)]" />
                                        <span>{t('redmine.import.createNew')}</span>
                                    </button>
                                </div>
                                {options.source.statuses.map((src) => {
                                    const hasExactStatus = options.targets.statuses.some(
                                        (s) => s.name.trim().toLowerCase() === src.name.trim().toLowerCase(),
                                    );
                                    return (
                                        <div key={src.id} className="space-y-1">
                                            <div className="flex items-center justify-between gap-2">
                                                <span className="truncate font-medium text-[var(--text-primary)]">
                                                    {src.name}
                                                </span>
                                                {!hasExactStatus && (
                                                    <button
                                                        type="button"
                                                        disabled={creatingStatus}
                                                        title={t('redmine.import.quickCreateStatusTitle', {
                                                            name: src.name,
                                                        })}
                                                        onClick={() => openCreateStatusFor(src)}
                                                        className="inline-flex shrink-0 items-center gap-0.5 rounded px-1.5 py-0.5 text-[11px] font-medium text-[var(--accent-fg)] transition-colors hover:bg-[var(--accent-subtle)] disabled:opacity-50"
                                                        data-testid={`redmine-quick-status-${src.id}`}
                                                    >
                                                        <Plus className="size-3" />
                                                        <span>{t('redmine.import.createNew')}</span>
                                                    </button>
                                                )}
                                            </div>
                                            <Select
                                                value={statusMap[String(src.id)] ?? ''}
                                                onValueChange={(val) => {
                                                    setStatusMap((prev) => ({ ...prev, [String(src.id)]: val }));
                                                    setPreview(undefined);
                                                }}
                                            >
                                                <SelectTrigger className="h-8 w-full min-w-0 text-xs">
                                                    <SelectValue
                                                        placeholder={t('redmine.import.selectStatusPlaceholder')}
                                                    />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {options.targets.statuses.map((dst) => (
                                                        <SelectItem key={dst.id} value={String(dst.id)}>
                                                            {dst.name}
                                                            {dst.category
                                                                ? ` (${t(statusCategoryKey(dst.category))})`
                                                                : ''}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    );
                                })}
                            </div>

                            {/* Priorities */}
                            <div className="min-w-0 space-y-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                                <h4 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    {t('redmine.import.stepPriorities')}
                                </h4>
                                {options.source.priorities.map((src) => (
                                    <div key={src.id} className="space-y-1">
                                        <span className="block truncate font-medium text-[var(--text-primary)]">
                                            {src.name}
                                        </span>
                                        <Select
                                            value={priorityMap[String(src.id)] ?? ''}
                                            onValueChange={(val) => {
                                                setPriorityMap((prev) => ({ ...prev, [String(src.id)]: val }));
                                                setPreview(undefined);
                                            }}
                                        >
                                            <SelectTrigger className="h-8 w-full min-w-0 text-xs">
                                                <SelectValue
                                                    placeholder={t('redmine.import.selectPriorityPlaceholder')}
                                                />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {options.targets.priorities.map((dst) => (
                                                    <SelectItem key={dst.id} value={String(dst.id)}>
                                                        {dst.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                ))}
                            </div>
                        </div>

                        {/* Optional user mapping */}
                        {options.source.users.length > 0 &&
                            (() => {
                                const matchedCount = options.source.users.filter(
                                    (u) => Number(userMap[String(u.id)]) > 0,
                                ).length;
                                return (
                                    <details className="group rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]">
                                        <summary className="flex cursor-pointer list-none items-center justify-between gap-2 px-4 py-2.5 text-xs font-medium text-[var(--text-primary)] select-none hover:bg-[var(--bg-hover)]/50">
                                            <span className="flex flex-wrap items-center gap-2">
                                                <Users className="size-3.5 text-[var(--accent-fg)]" />
                                                <span>
                                                    {t('redmine.import.mapUsersSummary', {
                                                        count: options.source.users.length,
                                                    })}
                                                </span>
                                                <Badge variant={matchedCount > 0 ? 'success' : 'default'}>
                                                    {t('redmine.import.matchedUsersBadge', {
                                                        matched: matchedCount,
                                                        total: options.source.users.length,
                                                    })}
                                                </Badge>
                                            </span>
                                            <ChevronDown className="size-4 text-[var(--text-muted)] transition-transform group-open:rotate-180" />
                                        </summary>
                                        <div className="space-y-3 border-t border-[var(--border-subtle)] p-4">
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('redmine.import.mapUsersHint')}
                                            </p>
                                            <div className="grid gap-2.5 sm:grid-cols-2">
                                                {options.source.users.map((u) => {
                                                    const key = String(u.id);
                                                    const suggestedId = options.suggested.users?.[key];
                                                    const currentVal = userMap[key] || '__unmapped__';
                                                    const isAutoMatched =
                                                        suggestedId !== undefined && currentVal === String(suggestedId);
                                                    return (
                                                        <div key={u.id} className="space-y-1">
                                                            <div className="flex items-center justify-between gap-2">
                                                                <span className="truncate font-medium text-[var(--text-primary)]">
                                                                    {u.name}{' '}
                                                                    <span className="font-mono text-[var(--text-muted)]">
                                                                        #{u.id}
                                                                    </span>
                                                                </span>
                                                                {isAutoMatched && (
                                                                    <span className="inline-flex shrink-0 items-center gap-0.5 rounded bg-[var(--status-done-bg)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--status-done-fg)]">
                                                                        <Sparkles className="size-2.5" />
                                                                        {t('redmine.import.autoMatched')}
                                                                    </span>
                                                                )}
                                                            </div>
                                                            <Select
                                                                value={currentVal}
                                                                onValueChange={(val) => {
                                                                    setUserMap((prev) => ({
                                                                        ...prev,
                                                                        [key]: val,
                                                                    }));
                                                                    setPreview(undefined);
                                                                }}
                                                            >
                                                                <SelectTrigger className="h-8 w-full text-xs">
                                                                    <SelectValue />
                                                                </SelectTrigger>
                                                                <SelectContent>
                                                                    <SelectItem value="__unmapped__">
                                                                        {t('redmine.import.keepHistoricalAuthor')}
                                                                    </SelectItem>
                                                                    {options.targets.users.map((dst) => (
                                                                        <SelectItem key={dst.id} value={String(dst.id)}>
                                                                            {formatUserOption(dst)}
                                                                        </SelectItem>
                                                                    ))}
                                                                </SelectContent>
                                                            </Select>
                                                        </div>
                                                    );
                                                })}
                                            </div>
                                        </div>
                                    </details>
                                );
                            })()}

                        {/* Step 3: Content formatting & existing imported data */}
                        <div className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                            <div className="flex flex-wrap items-start justify-between gap-3">
                                <div className="min-w-0 flex-1 space-y-1">
                                    <div className="flex flex-wrap items-center gap-2">
                                        <h4 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                            <FileText className="size-3.5 text-[var(--accent-fg)]" />
                                            <span>{t('redmine.import.formatting.title')}</span>
                                        </h4>
                                        {options.suggested.text_formatting === textFormatting && (
                                            <span className="inline-flex items-center gap-0.5 rounded bg-[var(--status-done-bg)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--status-done-fg)]">
                                                <Sparkles className="size-2.5" />
                                                {t('redmine.import.formatting.suggestedBadge')}
                                            </span>
                                        )}
                                    </div>
                                    <p className="text-[11px] leading-relaxed text-[var(--text-muted)]">
                                        {t('redmine.import.formatting.hint')}
                                    </p>
                                </div>
                                <Select
                                    value={textFormatting}
                                    disabled={anyBusy}
                                    onValueChange={(val) => {
                                        formatTouchedRef.current = true;
                                        setTextFormatting(val as TextFormatting);
                                        setPreview(undefined);
                                        setReformatResult(null);
                                        setExtrasResult(null);
                                    }}
                                >
                                    <SelectTrigger
                                        className="h-8 w-full text-xs sm:w-72"
                                        data-testid="redmine-text-formatting"
                                        aria-label={t('redmine.import.formatting.title')}
                                    >
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="markdown">
                                            {t('redmine.import.formatting.options.markdown')}
                                        </SelectItem>
                                        <SelectItem value="textile">
                                            {t('redmine.import.formatting.options.textile')}
                                        </SelectItem>
                                        <SelectItem value="plain_text">
                                            {t('redmine.import.formatting.options.plain_text')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>

                            {selectedAlreadyImported > 0 && (
                                <div className="space-y-2.5 border-t border-[var(--border-subtle)] pt-3">
                                    <p className="text-[11px] text-[var(--text-secondary)]">
                                        {t('redmine.import.formatting.existingHint', {
                                            count: selectedAlreadyImported.toLocaleString(),
                                        })}
                                    </p>
                                    <div className="flex flex-wrap items-center gap-2">
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            disabled={anyBusy || selectedSourceProjects.length === 0}
                                            data-testid="redmine-import-reformat"
                                            onClick={() => void handleReformat()}
                                        >
                                            {reformatting ? (
                                                <Loader2 className="size-3.5 animate-spin" />
                                            ) : (
                                                <Sparkles className="size-3.5 text-[var(--accent-fg)]" />
                                            )}
                                            <span>
                                                {reformatting
                                                    ? t('redmine.import.formatting.reformattingButton')
                                                    : t('redmine.import.formatting.reformatButton')}
                                            </span>
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            disabled={anyBusy || !selectedProjectsMapped}
                                            data-testid="redmine-import-extras"
                                            onClick={() => void handleImportExtras()}
                                        >
                                            {importingExtras ? (
                                                <Loader2 className="size-3.5 animate-spin" />
                                            ) : (
                                                <Paperclip className="size-3.5 text-[var(--accent-fg)]" />
                                            )}
                                            <span>
                                                {importingExtras
                                                    ? t('redmine.import.formatting.importingExtrasButton')
                                                    : selectedAttachments > 0
                                                      ? t('redmine.import.formatting.importExtrasWithCount', {
                                                            count: selectedAttachments.toLocaleString(),
                                                        })
                                                      : t('redmine.import.formatting.importExtrasButton')}
                                            </span>
                                        </Button>
                                    </div>
                                    {reformatResult && (
                                        <p
                                            className="flex items-start gap-2 rounded-md border border-[var(--status-done-fg)]/25 bg-[var(--status-done-bg)] px-3 py-2 text-[11px] text-[var(--status-done-fg)]"
                                            data-testid="redmine-reformat-result"
                                        >
                                            <CheckCircle2 className="mt-0.5 size-3.5 shrink-0" />
                                            <span>
                                                {t('redmine.import.formatting.reformatSummary', {
                                                    descriptions: reformatResult.descriptions_updated,
                                                    comments: reformatResult.comments_updated,
                                                })}
                                                {reformatResult.descriptions_skipped_edited > 0
                                                    ? ` ${t('redmine.import.formatting.reformatSkippedEdited', {
                                                          count: reformatResult.descriptions_skipped_edited,
                                                      })}`
                                                    : ''}
                                            </span>
                                        </p>
                                    )}
                                    {extrasResult && (
                                        <p
                                            className="flex items-start gap-2 rounded-md border border-[var(--status-done-fg)]/25 bg-[var(--status-done-bg)] px-3 py-2 text-[11px] text-[var(--status-done-fg)]"
                                            data-testid="redmine-extras-result"
                                        >
                                            <CheckCircle2 className="mt-0.5 size-3.5 shrink-0" />
                                            <span>
                                                {t('redmine.import.formatting.extrasSummary', {
                                                    attachments: extrasResult.attachments_imported,
                                                    wikis: extrasResult.wiki_pages_imported,
                                                    worklogs: extrasResult.time_entries_imported,
                                                    descriptions: extrasResult.descriptions_updated ?? 0,
                                                    comments: extrasResult.comments_updated ?? 0,
                                                })}
                                                {(extrasResult.attachments_failed ?? 0) > 0
                                                    ? ` ${t('redmine.import.formatting.extrasFailedAttachments', {
                                                          count: extrasResult.attachments_failed ?? 0,
                                                      })}`
                                                    : ''}
                                            </span>
                                        </p>
                                    )}
                                </div>
                            )}
                        </div>

                        {/* Step 4: Preview & Apply */}
                        {stepError && !preview && (
                            <p
                                role="alert"
                                className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3.5 py-2.5 text-xs text-[var(--danger-fg)]"
                            >
                                <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                                <span>{stepError}</span>
                            </p>
                        )}
                        <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
                            <p className="text-[var(--text-muted)]">{t('redmine.import.manyToOneHint')}</p>
                            <Button
                                type="button"
                                size="sm"
                                variant={preview ? 'outline' : 'default'}
                                disabled={!isMappingComplete || anyBusy}
                                data-testid="redmine-import-preview"
                                onClick={() => void handlePreview()}
                            >
                                {submitting && !preview ? (
                                    <Loader2 className="size-3.5 animate-spin" />
                                ) : (
                                    <ArrowRight className="size-3.5" />
                                )}
                                {t('redmine.import.previewButton')}
                            </Button>
                        </div>

                        {preview && (
                            <div className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4">
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <h4 className="text-sm font-semibold text-[var(--text-primary)]">
                                        {t('redmine.import.confirmBeforeImporting')}
                                    </h4>
                                    <div className="flex flex-wrap gap-1.5">
                                        <Badge variant="success">
                                            {t('redmine.import.previewCreateBadge', { count: preview.to_create })}
                                        </Badge>
                                        <Badge variant="default">
                                            {t('redmine.import.previewSkipBadge', {
                                                count: preview.already_imported,
                                            })}
                                        </Badge>
                                        <Badge variant="outline">
                                            {t('redmine.import.previewCommentsBadge', {
                                                count: preview.comments_available,
                                            })}
                                        </Badge>
                                        <Badge variant="outline">
                                            {t('redmine.import.previewLinksBadge', {
                                                count: preview.relations_available,
                                            })}
                                        </Badge>
                                        {(preview.attachments_available ?? 0) > 0 && (
                                            <Badge variant="outline">
                                                {t('redmine.import.previewAttachmentsBadge', {
                                                    count: preview.attachments_available ?? 0,
                                                })}
                                            </Badge>
                                        )}
                                    </div>
                                </div>
                                {preview.pending_details > 0 && (
                                    <p className="flex items-start gap-2 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3 py-2 text-[var(--warning-fg)]">
                                        <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                                        <span>
                                            {t('redmine.import.pendingDetailsNotice', {
                                                count: preview.pending_details,
                                            })}
                                        </span>
                                    </p>
                                )}
                                {stepError && (
                                    <p
                                        role="alert"
                                        className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                                    >
                                        <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                                        <span>{stepError}</span>
                                    </p>
                                )}
                                <div className="flex justify-end">
                                    <Button
                                        type="button"
                                        size="sm"
                                        disabled={anyBusy}
                                        data-testid="redmine-import-apply"
                                        onClick={() => void handleApply()}
                                    >
                                        {submitting && <Loader2 className="size-3.5 animate-spin" />}
                                        {submitting
                                            ? t('redmine.import.importingButton', { count: preview.to_create })
                                            : t('redmine.import.confirmApplyButton', { count: preview.to_create })}
                                    </Button>
                                </div>
                            </div>
                        )}
                    </>
                )}
            </div>

            {/* Create Issue Type Dialog */}
            <Dialog
                open={showNewIssueType}
                onOpenChange={(open) => {
                    setShowNewIssueType(open);
                    if (!open) setIssueTypeDialogError('');
                }}
            >
                <DialogContent className="max-w-md" data-testid="redmine-new-type-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('redmine.import.newIssueTypeToggle')}</DialogTitle>
                        <DialogDescription>{t('redmine.import.newIssueTypeDescription')}</DialogDescription>
                    </DialogHeader>
                    <form
                        className="space-y-4"
                        onSubmit={(event) => {
                            event.preventDefault();
                            void handleCreateIssueType();
                        }}
                    >
                        {issueTypeDialogError && (
                            <p
                                role="alert"
                                className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                            >
                                <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                                <span>{issueTypeDialogError}</span>
                            </p>
                        )}
                        <label className="block space-y-1.5">
                            <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                {t('redmine.import.issueTypeNameLabel')}
                            </span>
                            <Input
                                autoFocus
                                placeholder={t('redmine.import.newIssueTypePlaceholder')}
                                value={newIssueTypeName}
                                maxLength={60}
                                onChange={(e) => setNewIssueTypeName(e.target.value)}
                            />
                        </label>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button
                                type="button"
                                variant="outline"
                                disabled={creatingIssueType}
                                onClick={() => setShowNewIssueType(false)}
                            >
                                {t('redmine.cancel')}
                            </Button>
                            <Button type="submit" disabled={creatingIssueType || !newIssueTypeName.trim()}>
                                {creatingIssueType && quickCreatingTrackerId === null && (
                                    <Loader2 className="mr-1.5 size-3.5 animate-spin" />
                                )}
                                {t('redmine.import.createButton')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Create Status Dialog */}
            <Dialog
                open={showNewStatus}
                onOpenChange={(open) => {
                    setShowNewStatus(open);
                    if (!open) {
                        setPendingStatusSource(null);
                        setStatusDialogError('');
                    }
                }}
            >
                <DialogContent className="max-w-md" data-testid="redmine-new-status-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('redmine.import.newStatusToggle')}</DialogTitle>
                        <DialogDescription>
                            {pendingStatusSource
                                ? t('redmine.import.newStatusForSource', { name: pendingStatusSource.name })
                                : t('redmine.import.newStatusHint')}
                        </DialogDescription>
                    </DialogHeader>
                    <form className="space-y-4" onSubmit={(event) => void handleCreateStatus(event)}>
                        {statusDialogError && (
                            <p
                                role="alert"
                                className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                            >
                                <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                                <span>{statusDialogError}</span>
                            </p>
                        )}
                        <label className="block space-y-1.5">
                            <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                {t('redmine.import.statusNameLabel')}
                            </span>
                            <Input
                                autoFocus
                                placeholder={t('redmine.import.newStatusPlaceholder')}
                                value={newStatusName}
                                maxLength={80}
                                onChange={(e) => setNewStatusName(e.target.value)}
                            />
                        </label>
                        <div className="space-y-1.5">
                            <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                {t('redmine.import.statusCategoryLabel')}
                            </span>
                            <Select
                                value={newStatusCategory}
                                onValueChange={(v) => setNewStatusCategory(v as StatusCategory)}
                            >
                                <SelectTrigger className="w-full" data-testid="redmine-new-status-category">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent className="z-[60]">
                                    <SelectItem value="to_do">
                                        {t('redmine.import.statusCategoryOptions.to_do')}
                                    </SelectItem>
                                    <SelectItem value="in_progress">
                                        {t('redmine.import.statusCategoryOptions.in_progress')}
                                    </SelectItem>
                                    <SelectItem value="done">
                                        {t('redmine.import.statusCategoryOptions.done')}
                                    </SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        {pendingStatusSource && (
                            <p className="text-xs leading-relaxed text-[var(--text-muted)]">
                                {t('redmine.import.newStatusHint')}
                            </p>
                        )}
                        <div className="flex justify-end gap-2 pt-2">
                            <Button
                                type="button"
                                variant="outline"
                                disabled={creatingStatus}
                                onClick={() => setShowNewStatus(false)}
                            >
                                {t('redmine.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                data-testid="redmine-new-status-submit"
                                disabled={creatingStatus || !newStatusName.trim()}
                            >
                                {creatingStatus && <Loader2 className="mr-1.5 size-3.5 animate-spin" />}
                                {pendingStatusSource !== null
                                    ? t('redmine.import.createAndSelect')
                                    : t('redmine.import.createButton')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </section>
    );
}
