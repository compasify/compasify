import {
    AlertTriangle,
    ArrowRight,
    CheckCircle2,
    ChevronDown,
    ExternalLink,
    FolderInput,
    FolderPlus,
    Info,
    Loader2,
    Plus,
    RefreshCw,
    ShieldAlert,
    Sparkles,
    Users,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation, type TranslationKey } from '@/i18n';
import { request } from '@/lib/sync';

type StatusCategory = 'to_do' | 'in_progress' | 'done';
type NamedId = { id: number; name: string };
type TargetOption = { id: number; name: string; key?: string; category?: StatusCategory };
type TargetUserOption = { id: number; name: string; email: string; username?: string };

type ImportOptions = {
    connection_id: number;
    source: {
        projects: NamedId[];
        trackers: NamedId[];
        statuses: NamedId[];
        priorities: NamedId[];
        users: NamedId[];
        total_issues: number;
        detailed_issues: number;
        already_imported: number;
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

export default function RedmineImportPanel({
    connectionId,
    scannedTotal,
}: {
    connectionId: number;
    scannedTotal: number;
}) {
    const { t } = useTranslation();
    const [options, setOptions] = useState<ImportOptions>();
    const [loading, setLoading] = useState(false);
    const [submitting, setSubmitting] = useState(false);
    const [error, setError] = useState('');

    const [projectMap, setProjectMap] = useState<MapState>({});
    const [trackerMap, setTrackerMap] = useState<MapState>({});
    const [statusMap, setStatusMap] = useState<MapState>({});
    const [priorityMap, setPriorityMap] = useState<MapState>({});
    const [userMap, setUserMap] = useState<MapState>({});

    const [newKey, setNewKey] = useState('');
    const [newName, setNewName] = useState('');
    const [newTemplate, setNewTemplate] = useState<'kanban' | 'scrum'>('scrum');
    const [creatingProject, setCreatingProject] = useState(false);

    const [newIssueTypeName, setNewIssueTypeName] = useState('');
    const [creatingIssueType, setCreatingIssueType] = useState(false);
    const [quickCreatingTrackerId, setQuickCreatingTrackerId] = useState<number | null>(null);

    const [showNewStatus, setShowNewStatus] = useState(false);
    const [newStatusName, setNewStatusName] = useState('');
    const [newStatusCategory, setNewStatusCategory] = useState<StatusCategory>('in_progress');
    const [pendingStatusSourceId, setPendingStatusSourceId] = useState<number | null>(null);
    const [creatingStatus, setCreatingStatus] = useState(false);

    const [preview, setPreview] = useState<ImportPreview>();
    const [result, setResult] = useState<ImportResult>();

    async function loadOptions() {
        setLoading(true);
        setError('');
        setPreview(undefined);
        try {
            const data = await request<ImportOptions>(`redmine/${connectionId}/import/options`);
            setOptions(data);
            setProjectMap((prev) => {
                const next = { ...prev };
                for (const p of data.source.projects) {
                    const key = String(p.id);
                    if (!next[key]) {
                        const suggested = data.suggested.projects?.[key];
                        if (suggested) {
                            next[key] = String(suggested);
                        } else if (data.targets.projects.length === 1) {
                            next[key] = String(data.targets.projects[0].id);
                        }
                    }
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
        if (scannedTotal > 0) {
            void loadOptions();
        }
    }, [connectionId, scannedTotal]);

    const mappingPayload = () => ({
        projects: toNumberRecord(projectMap),
        trackers: toNumberRecord(trackerMap),
        statuses: toNumberRecord(statusMap),
        priorities: toNumberRecord(priorityMap),
        users: toNumberRecord(userMap),
    });

    const isMappingComplete =
        !!options &&
        options.source.total_issues > 0 &&
        options.source.projects.every((p) => Number(projectMap[String(p.id)]) > 0) &&
        options.source.trackers.every((item) => Number(trackerMap[String(item.id)]) > 0) &&
        options.source.statuses.every((item) => Number(statusMap[String(item.id)]) > 0) &&
        options.source.priorities.every((item) => Number(priorityMap[String(item.id)]) > 0);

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
            // Auto-assign to the first unmapped Redmine project (or only project)
            if (options) {
                const targetSource =
                    options.source.projects.find((p) => !projectMap[String(p.id)]) ?? options.source.projects[0];
                if (targetSource) {
                    setProjectMap((prev) => ({ ...prev, [String(targetSource.id)]: String(created.id) }));
                }
            }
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

    async function handleCreateIssueType(nameInput?: string, bindTrackerId?: number) {
        const trimmed = (nameInput ?? newIssueTypeName).trim();
        if (!trimmed || creatingIssueType) return;
        setCreatingIssueType(true);
        if (bindTrackerId !== undefined) setQuickCreatingTrackerId(bindTrackerId);
        setError('');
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
            if (nameInput === undefined) setNewIssueTypeName('');
            setPreview(undefined);
        } catch (code) {
            setError(
                code === 422
                    ? t('redmine.import.errors.createIssueTypeInvalid')
                    : t('redmine.import.errors.createIssueTypeForbidden'),
            );
        } finally {
            setCreatingIssueType(false);
            setQuickCreatingTrackerId(null);
        }
    }

    function openCreateStatusFor(src: NamedId) {
        setNewStatusName(src.name);
        setNewStatusCategory(guessStatusCategory(src.name));
        setPendingStatusSourceId(src.id);
        setShowNewStatus(true);
    }

    async function handleCreateStatus() {
        const trimmed = newStatusName.trim();
        if (!trimmed || creatingStatus) return;
        setCreatingStatus(true);
        setError('');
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
            if (pendingStatusSourceId !== null) {
                setStatusMap((prev) => ({ ...prev, [String(pendingStatusSourceId)]: String(created.id) }));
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
            setPendingStatusSourceId(null);
            setShowNewStatus(false);
            setPreview(undefined);
        } catch (code) {
            setError(
                code === 422
                    ? t('redmine.import.errors.createStatusInvalid')
                    : t('redmine.import.errors.createStatusForbidden'),
            );
        } finally {
            setCreatingStatus(false);
        }
    }

    async function handlePreview() {
        if (!isMappingComplete || submitting) return;
        setSubmitting(true);
        setError('');
        setResult(undefined);
        try {
            const data = await request<ImportPreview>(`redmine/${connectionId}/import/preview`, {
                mapping: mappingPayload(),
            });
            setPreview(data);
        } catch (code) {
            setError(
                code === 403
                    ? t('redmine.import.errors.previewForbidden')
                    : code === 422
                      ? t('redmine.import.errors.previewInvalid')
                      : t('redmine.import.errors.previewFailed'),
            );
        } finally {
            setSubmitting(false);
        }
    }

    async function handleApply() {
        if (!preview || !isMappingComplete || submitting) return;
        setSubmitting(true);
        setError('');
        try {
            const data = await request<ImportResult>(`redmine/${connectionId}/import/apply`, {
                mapping: mappingPayload(),
                seal: preview.seal,
            });
            setResult(data);
            setPreview(undefined);
            void loadOptions();
        } catch (code) {
            setError(
                code === 409
                    ? t('redmine.import.errors.applyStale')
                    : code === 403
                      ? t('redmine.import.errors.applyForbidden')
                      : t('redmine.import.errors.applyFailed'),
            );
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
                    <div className="space-y-3 rounded-lg border border-[var(--status-done-fg)]/25 bg-[var(--status-done-bg)] p-4 text-[var(--status-done-fg)]">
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
                            <h4 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('redmine.import.stepTargetProject')}
                            </h4>

                            <div className="space-y-2.5">
                                {options.source.projects.map((src) => (
                                    <div
                                        key={src.id}
                                        className="grid items-center gap-2 sm:grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)]"
                                    >
                                        <div className="truncate rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 font-medium text-[var(--text-primary)]">
                                            {src.name}{' '}
                                            <span className="font-mono text-[var(--text-muted)]">#{src.id}</span>
                                        </div>
                                        <ArrowRight className="hidden size-4 text-[var(--text-muted)] sm:block" />
                                        <Select
                                            value={projectMap[String(src.id)] ?? ''}
                                            onValueChange={(val) => {
                                                setProjectMap((prev) => ({ ...prev, [String(src.id)]: val }));
                                                setPreview(undefined);
                                            }}
                                        >
                                            <SelectTrigger
                                                className="w-full"
                                                data-testid={`redmine-map-proj-${src.id}`}
                                            >
                                                <SelectValue
                                                    placeholder={t('redmine.import.selectProjectPlaceholder')}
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
                                    </div>
                                ))}
                            </div>

                            <details className="group rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)]">
                                <summary className="flex cursor-pointer list-none items-center justify-between gap-2 px-3 py-2 text-xs font-medium text-[var(--text-primary)] select-none hover:bg-[var(--bg-hover)]/50">
                                    <span className="flex items-center gap-1.5">
                                        <FolderPlus className="size-3.5 text-[var(--accent-fg)]" />
                                        <span>{t('redmine.import.createProjectToggle')}</span>
                                    </span>
                                    <ChevronDown className="size-3.5 text-[var(--text-muted)] transition-transform group-open:rotate-180" />
                                </summary>
                                <div className="flex flex-wrap items-center gap-2 border-t border-[var(--border-subtle)] p-3">
                                    <Input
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
                                        disabled={creatingProject || newKey.trim().length < 2 || !newName.trim()}
                                        onClick={() => void handleCreateProject()}
                                    >
                                        {creatingProject
                                            ? t('redmine.import.creating')
                                            : t('redmine.import.createAndSelect')}
                                    </Button>
                                </div>
                            </details>
                        </div>

                        {/* Step 2: Field mappings (Many-to-1 allowed) */}
                        <div className="grid gap-4 lg:grid-cols-3">
                            {/* Trackers */}
                            <div className="space-y-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                                <h4 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    {t('redmine.import.stepTrackers')}
                                </h4>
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
                                                <SelectTrigger className="h-8 w-full text-xs">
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
                                <details className="group rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)]">
                                    <summary className="flex cursor-pointer list-none items-center justify-between gap-1.5 px-2.5 py-1.5 text-[11px] font-medium text-[var(--text-primary)] select-none hover:bg-[var(--bg-hover)]/50">
                                        <span className="flex items-center gap-1">
                                            <Plus className="size-3 text-[var(--accent-fg)]" />
                                            <span>{t('redmine.import.newIssueTypeToggle')}</span>
                                        </span>
                                        <ChevronDown className="size-3 text-[var(--text-muted)] transition-transform group-open:rotate-180" />
                                    </summary>
                                    <div className="flex items-center gap-1.5 border-t border-[var(--border-subtle)] p-2">
                                        <Input
                                            className="h-7 flex-1 text-xs"
                                            placeholder={t('redmine.import.newIssueTypePlaceholder')}
                                            value={newIssueTypeName}
                                            maxLength={60}
                                            onChange={(e) => setNewIssueTypeName(e.target.value)}
                                        />
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            className="h-7 px-2 text-xs"
                                            disabled={creatingIssueType || !newIssueTypeName.trim()}
                                            onClick={() => void handleCreateIssueType()}
                                        >
                                            {creatingIssueType && quickCreatingTrackerId === null ? (
                                                <Loader2 className="size-3 animate-spin" />
                                            ) : (
                                                t('redmine.import.createButton')
                                            )}
                                        </Button>
                                    </div>
                                </details>
                            </div>

                            {/* Statuses */}
                            <div className="space-y-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                                <h4 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    {t('redmine.import.stepStatuses')}
                                </h4>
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
                                                <SelectTrigger className="h-8 w-full text-xs">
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
                                <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)]">
                                    <button
                                        type="button"
                                        onClick={() => {
                                            setShowNewStatus((open) => {
                                                if (open) setPendingStatusSourceId(null);
                                                return !open;
                                            });
                                        }}
                                        className="flex w-full items-center justify-between gap-1.5 px-2.5 py-1.5 text-[11px] font-medium text-[var(--text-primary)] select-none hover:bg-[var(--bg-hover)]/50"
                                    >
                                        <span className="flex items-center gap-1">
                                            <Plus className="size-3 text-[var(--accent-fg)]" />
                                            <span>{t('redmine.import.newStatusToggle')}</span>
                                        </span>
                                        <ChevronDown
                                            className={`size-3 text-[var(--text-muted)] transition-transform ${showNewStatus ? 'rotate-180' : ''}`}
                                        />
                                    </button>
                                    {showNewStatus && (
                                        <div className="space-y-2 border-t border-[var(--border-subtle)] p-2.5">
                                            <Input
                                                className="h-7 w-full text-xs"
                                                placeholder={t('redmine.import.newStatusPlaceholder')}
                                                value={newStatusName}
                                                maxLength={80}
                                                onChange={(e) => setNewStatusName(e.target.value)}
                                            />
                                            <div className="flex items-center gap-1.5">
                                                <Select
                                                    value={newStatusCategory}
                                                    onValueChange={(v) => setNewStatusCategory(v as StatusCategory)}
                                                >
                                                    <SelectTrigger className="h-7 flex-1 text-xs">
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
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
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className="h-7 shrink-0 px-2 text-xs"
                                                    disabled={creatingStatus || !newStatusName.trim()}
                                                    onClick={() => void handleCreateStatus()}
                                                >
                                                    {creatingStatus ? (
                                                        <Loader2 className="size-3 animate-spin" />
                                                    ) : pendingStatusSourceId !== null ? (
                                                        t('redmine.import.createAndSelect')
                                                    ) : (
                                                        t('redmine.import.createButton')
                                                    )}
                                                </Button>
                                            </div>
                                            <p className="text-[11px] leading-snug text-[var(--text-muted)]">
                                                {t('redmine.import.newStatusHint')}
                                            </p>
                                        </div>
                                    )}
                                </div>
                            </div>

                            {/* Priorities */}
                            <div className="space-y-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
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
                                            <SelectTrigger className="h-8 w-full text-xs">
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

                        {/* Step 3: Preview & Apply */}
                        <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
                            <p className="text-[var(--text-muted)]">{t('redmine.import.manyToOneHint')}</p>
                            <Button
                                type="button"
                                size="sm"
                                variant={preview ? 'outline' : 'default'}
                                disabled={!isMappingComplete || submitting}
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
                                <div className="flex justify-end">
                                    <Button
                                        type="button"
                                        size="sm"
                                        disabled={submitting}
                                        data-testid="redmine-import-apply"
                                        onClick={() => void handleApply()}
                                    >
                                        {submitting && <Loader2 className="size-3.5 animate-spin" />}
                                        {t('redmine.import.confirmApplyButton', { count: preview.to_create })}
                                    </Button>
                                </div>
                            </div>
                        )}
                    </>
                )}
            </div>
        </section>
    );
}
