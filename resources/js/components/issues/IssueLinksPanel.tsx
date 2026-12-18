import { Link, router } from '@inertiajs/react';
import {
    Check,
    ChevronDown,
    ChevronRight,
    CornerDownLeft,
    ExternalLink,
    Globe,
    HelpCircle,
    Link2,
    Loader2,
    Pencil,
    Plus,
    Search,
    SlidersHorizontal,
    Trash2,
    X,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';
import { type TranslationKey, useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import { formatDependencyLabel } from '@/lib/views/scheduling';
import type {
    DependencyKind,
    IssueLinkDto,
    IssueLinkType,
    IssueTypeDto,
    IssueWebLinkDto,
    LagUnit,
    TimeBasis,
} from '@/types/issue';

type LinkDirection = 'outward' | 'inward';

interface RelationshipOption {
    value: string;
    linkType: IssueLinkType;
    direction: LinkDirection;
    labelKey: TranslationKey;
}

const RELATIONSHIP_OPTIONS: RelationshipOption[] = [
    { value: 'blocks:inward', linkType: 'blocks', direction: 'inward', labelKey: 'issues.linkTypes.is_blocked_by' },
    { value: 'blocks:outward', linkType: 'blocks', direction: 'outward', labelKey: 'issues.linkTypes.blocks' },
    { value: 'precedes:outward', linkType: 'precedes', direction: 'outward', labelKey: 'issues.linkTypes.precedes' },
    { value: 'precedes:inward', linkType: 'precedes', direction: 'inward', labelKey: 'issues.linkTypes.follows' },
    { value: 'clones:inward', linkType: 'clones', direction: 'inward', labelKey: 'issues.linkTypes.is_cloned_by' },
    { value: 'clones:outward', linkType: 'clones', direction: 'outward', labelKey: 'issues.linkTypes.clones' },
    {
        value: 'connects_to:inward',
        linkType: 'connects_to',
        direction: 'inward',
        labelKey: 'issues.linkTypes.is_connected_to',
    },
    {
        value: 'connects_to:outward',
        linkType: 'connects_to',
        direction: 'outward',
        labelKey: 'issues.linkTypes.connects_to',
    },
    {
        value: 'duplicates:inward',
        linkType: 'duplicates',
        direction: 'inward',
        labelKey: 'issues.linkTypes.is_duplicated_by',
    },
    {
        value: 'duplicates:outward',
        linkType: 'duplicates',
        direction: 'outward',
        labelKey: 'issues.linkTypes.duplicates',
    },
    {
        value: 'merged_into:outward',
        linkType: 'merged_into',
        direction: 'outward',
        labelKey: 'issues.linkTypes.merged_into',
    },
    {
        value: 'merged_into:inward',
        linkType: 'merged_into',
        direction: 'inward',
        labelKey: 'issues.linkTypes.merged_from',
    },
    {
        value: 'implements:inward',
        linkType: 'implements',
        direction: 'inward',
        labelKey: 'issues.linkTypes.is_implemented_by',
    },
    {
        value: 'implements:outward',
        linkType: 'implements',
        direction: 'outward',
        labelKey: 'issues.linkTypes.implements',
    },
    { value: 'reviews:inward', linkType: 'reviews', direction: 'inward', labelKey: 'issues.linkTypes.is_reviewed_by' },
    { value: 'reviews:outward', linkType: 'reviews', direction: 'outward', labelKey: 'issues.linkTypes.reviews' },
    { value: 'causes:inward', linkType: 'causes', direction: 'inward', labelKey: 'issues.linkTypes.is_caused_by' },
    { value: 'causes:outward', linkType: 'causes', direction: 'outward', labelKey: 'issues.linkTypes.causes' },
    { value: 'copied_to:outward', linkType: 'copied_to', direction: 'outward', labelKey: 'issues.linkTypes.copied_to' },
    { value: 'copied_to:inward', linkType: 'copied_to', direction: 'inward', labelKey: 'issues.linkTypes.copied_from' },
    {
        value: 'relates_to:outward',
        linkType: 'relates_to',
        direction: 'outward',
        labelKey: 'issues.linkTypes.relates_to',
    },
];

const RELATIONSHIP_LABEL_KEY_MAP: Record<string, TranslationKey> = Object.fromEntries(
    RELATIONSHIP_OPTIONS.map((opt) => [opt.value, opt.labelKey]),
);

const isScheduleLinkType = (t: IssueLinkType) => t === 'blocks' || t === 'precedes';

interface SearchIssueResult {
    id: number;
    key: string;
    summary: string;
    status?: { name: string };
    issue_type?: { slug: string; icon: string; color: string; name: string };
}

function isHttpUrl(raw: string): boolean {
    const trimmed = raw.trim();
    if (!trimmed) return false;
    try {
        const parsed = new URL(trimmed);
        return (parsed.protocol === 'http:' || parsed.protocol === 'https:') && Boolean(parsed.hostname);
    } catch {
        return false;
    }
}

function hostnameOf(raw: string): string {
    try {
        return new URL(raw).hostname;
    } catch {
        return raw;
    }
}

function extractIssueKey(raw: string): string {
    const trimmed = raw.trim();
    if (!trimmed) return '';
    const browseMatch = trimmed.match(/\/browse\/([A-Za-z][A-Za-z0-9_]*-\d+)/i);
    if (browseMatch?.[1]) {
        return browseMatch[1].toUpperCase();
    }
    const queryMatch = trimmed.match(/[?&]selectedIssue=([A-Za-z][A-Za-z0-9_]*-\d+)/i);
    if (queryMatch?.[1]) {
        return queryMatch[1].toUpperCase();
    }
    return trimmed.toUpperCase();
}

function FieldHelpTooltip({ text }: { text: string }) {
    return (
        <Tooltip>
            <TooltipTrigger asChild>
                <button
                    type="button"
                    aria-label={text}
                    className="inline-flex cursor-help items-center text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                >
                    <HelpCircle className="h-3 w-3" />
                </button>
            </TooltipTrigger>
            <TooltipContent className="max-w-xs leading-snug">{text}</TooltipContent>
        </Tooltip>
    );
}

export function IssueLinksPanel({
    issueId,
    projectId,
    issueTypes = [],
    canCreateIssue = false,
    links,
    webLinks = [],
    canLink,
    defaultAdding = null,
    defaultAddingNonce = 0,
    onUpdated,
    onSelectIssue,
}: {
    issueId: number;
    projectId?: number;
    issueTypes?: IssueTypeDto[];
    canCreateIssue?: boolean;
    links: IssueLinkDto[];
    webLinks?: IssueWebLinkDto[];
    canLink: boolean;
    defaultAdding?: 'issue' | 'web' | null;
    defaultAddingNonce?: number;
    onUpdated?: () => void;
    onSelectIssue?: (target: { id: number; fullUrl: string }) => void;
}) {
    const { t } = useTranslation();
    const [expanded, setExpanded] = useState(true);
    const [addingMode, setAddingMode] = useState<'issue' | 'web' | null>(defaultAdding);
    const [issueTab, setIssueTab] = useState<'existing' | 'create'>('existing');
    const [relationshipValue, setRelationshipValue] = useState<string>('blocks:outward');
    const [targetQuery, setTargetQuery] = useState('');
    const [searchResults, setSearchResults] = useState<SearchIssueResult[]>([]);
    const [searching, setSearching] = useState(false);
    const [linkError, setLinkError] = useState('');
    const [submittingLink, setSubmittingLink] = useState(false);

    const creatableTypes = useMemo(() => issueTypes.filter((it) => !it.is_subtask), [issueTypes]);
    const canCreateNew = Boolean(canCreateIssue && projectId && creatableTypes.length > 0);
    const defaultCreateTypeId = useMemo(() => {
        const task = creatableTypes.find((it) => it.slug === 'task');
        return String(task?.id ?? creatableTypes[0]?.id ?? '');
    }, [creatableTypes]);
    const [createTypeId, setCreateTypeId] = useState(defaultCreateTypeId);
    const [createSummary, setCreateSummary] = useState('');

    const [schedulingOpen, setSchedulingOpen] = useState(false);
    const [depType, setDepType] = useState<DependencyKind>('fs');
    const [lagValue, setLagValue] = useState('0');
    const [lagUnit, setLagUnit] = useState<LagUnit>('day');
    const [lagBasis, setLagBasis] = useState<TimeBasis>('working');

    const [editingId, setEditingId] = useState<number | null>(null);
    const [editDepType, setEditDepType] = useState<DependencyKind>('fs');
    const [editLagValue, setEditLagValue] = useState('0');
    const [editLagUnit, setEditLagUnit] = useState<LagUnit>('day');
    const [editLagBasis, setEditLagBasis] = useState<TimeBasis>('working');

    const [webUrl, setWebUrl] = useState('');
    const [webTitle, setWebTitle] = useState('');
    const [webError, setWebError] = useState('');

    const selectedRel = useMemo(
        () => RELATIONSHIP_OPTIONS.find((opt) => opt.value === relationshipValue) ?? RELATIONSHIP_OPTIONS[1],
        [relationshipValue],
    );

    useEffect(() => {
        if (defaultCreateTypeId && !creatableTypes.some((it) => String(it.id) === createTypeId)) {
            setCreateTypeId(defaultCreateTypeId);
        }
    }, [defaultCreateTypeId, creatableTypes, createTypeId]);

    useEffect(() => {
        setExpanded(true);
        setAddingMode(null);
    }, [issueId]);

    useEffect(() => {
        if (defaultAdding) {
            setWebError('');
            setLinkError('');
            setExpanded(true);
            setAddingMode(defaultAdding);
            if (defaultAdding === 'issue') {
                setIssueTab('existing');
            }
        }
    }, [defaultAdding, defaultAddingNonce, issueId]);

    useEffect(() => {
        if (addingMode !== 'issue' || issueTab !== 'existing') return;
        let cancelled = false;
        const trimmed = targetQuery.trim();
        const searchTerm =
            trimmed.includes('/browse/') || trimmed.includes('selectedIssue=') ? extractIssueKey(trimmed) : trimmed;

        const timer = setTimeout(
            () => {
                setSearching(true);
                const params = new URLSearchParams();
                if (searchTerm) params.set('q', searchTerm);
                void fetch(`/docs/issue-search?${params.toString()}`, {
                    headers: { Accept: 'application/json' },
                })
                    .then((res) => (res.ok ? res.json() : null))
                    .then((data) => {
                        if (cancelled) return;
                        const items: SearchIssueResult[] = Array.isArray(data?.issues) ? data.issues : [];
                        setSearchResults(items.filter((item) => item.id !== issueId));
                    })
                    .catch(() => {
                        if (!cancelled) setSearchResults([]);
                    })
                    .finally(() => {
                        if (!cancelled) setSearching(false);
                    });
            },
            trimmed ? 180 : 0,
        );

        return () => {
            cancelled = true;
            clearTimeout(timer);
        };
    }, [addingMode, issueTab, targetQuery, issueId]);

    const buildLinkPayload = (target: { target_issue_id?: number; target_key?: string }) => {
        const payload: Record<string, string | number> = {
            link_type: selectedRel.linkType,
            direction: selectedRel.direction,
        };
        if (target.target_issue_id !== undefined) {
            payload.target_issue_id = target.target_issue_id;
        } else if (target.target_key) {
            payload.target_key = target.target_key;
        }
        if (isScheduleLinkType(selectedRel.linkType)) {
            payload.dependency_type = depType;
            payload.lag_value = Number(lagValue) || 0;
            payload.lag_unit = lagUnit;
            payload.lag_basis = lagBasis;
        }
        return payload;
    };

    const resetLinkForm = () => {
        setTargetQuery('');
        setCreateSummary('');
        setLinkError('');
        setDepType('fs');
        setLagValue('0');
        setLagUnit('day');
        setLagBasis('working');
        setSchedulingOpen(false);
        setAddingMode(null);
    };

    const submitExistingTarget = (target: { target_issue_id?: number; target_key?: string }) => {
        setLinkError('');
        setSubmittingLink(true);
        router.post(`/issues/${issueId}/links`, buildLinkPayload(target), {
            preserveScroll: true,
            onSuccess: () => {
                resetLinkForm();
                onUpdated?.();
            },
            onError: (errors) => {
                setLinkError(Object.values(errors).join(' ') || t('issues.linkFailed'));
            },
            onFinish: () => setSubmittingLink(false),
        });
    };

    const submitLink = (e: React.FormEvent) => {
        e.preventDefault();
        const key = extractIssueKey(targetQuery);
        if (!key) return;
        submitExistingTarget({ target_key: key });
    };

    const submitCreateAndLink = async (e: React.FormEvent) => {
        e.preventDefault();
        const summary = createSummary.trim();
        if (!summary || !projectId) return;
        setLinkError('');
        setSubmittingLink(true);
        try {
            const createRes = await fetch(`/projects/${projectId}/issues`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    summary,
                    issue_type_id: createTypeId ? Number(createTypeId) : undefined,
                }),
            });
            if (!createRes.ok) {
                const err = await createRes.json().catch(() => null);
                setLinkError(err?.message || t('issues.createAndLinkFailed'));
                setSubmittingLink(false);
                return;
            }
            const created = (await createRes.json()) as { id?: number; key?: string };
            if (!created?.id && !created?.key) {
                setLinkError(t('issues.createAndLinkFailed'));
                setSubmittingLink(false);
                return;
            }
            submitExistingTarget(created.id ? { target_issue_id: created.id } : { target_key: created.key });
        } catch {
            setLinkError(t('issues.createAndLinkFailed'));
            setSubmittingLink(false);
        }
    };

    const startEdit = (link: IssueLinkDto) => {
        setEditingId(link.id);
        setEditDepType(link.dependency_type ?? 'fs');
        setEditLagValue(String(link.lag_value ?? link.delay_days ?? 0));
        setEditLagUnit(link.lag_unit ?? 'day');
        setEditLagBasis(link.lag_basis ?? 'working');
    };

    const saveEdit = (linkId: number) => {
        router.patch(
            `/issues/${issueId}/links/${linkId}`,
            {
                dependency_type: editDepType,
                lag_value: Number(editLagValue) || 0,
                lag_unit: editLagUnit,
                lag_basis: editLagBasis,
            },
            {
                preserveState: true,
                preserveScroll: true,
                onSuccess: () => {
                    setEditingId(null);
                    onUpdated?.();
                },
            },
        );
    };

    const deleteLink = (linkId: number) => {
        router.delete(`/issues/${issueId}/links/${linkId}`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: onUpdated,
        });
    };

    const submitWebLink = (e: React.FormEvent) => {
        e.preventDefault();
        const trimmedUrl = webUrl.trim();
        if (!isHttpUrl(trimmedUrl)) {
            setWebError(t('issues.webLinkInvalidUrl'));
            return;
        }
        setWebError('');
        router.post(
            `/issues/${issueId}/web-links`,
            { url: trimmedUrl, title: webTitle.trim() || undefined },
            {
                preserveState: true,
                preserveScroll: true,
                onSuccess: () => {
                    setWebUrl('');
                    setWebTitle('');
                    setWebError('');
                    setAddingMode(null);
                    onUpdated?.();
                },
                onError: (errors) => {
                    setWebError(Object.values(errors).join(' ') || t('issues.webLinkFailed'));
                },
            },
        );
    };

    const deleteWebLink = (webLinkId: number) => {
        router.delete(`/issues/${issueId}/web-links/${webLinkId}`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: onUpdated,
        });
    };

    const localizedLinkLabel = (link: IssueLinkDto) => {
        const key = `${link.link_type}:${link.link_type === 'relates_to' ? 'outward' : link.direction}`;
        const labelKey = RELATIONSHIP_LABEL_KEY_MAP[key];
        return labelKey ? t(labelKey) : link.label;
    };

    const safeWebLinks = webLinks.filter((wl) => isHttpUrl(wl.url));
    const totalCount = links.length + safeWebLinks.length;
    const activeCreateType = creatableTypes.find((it) => String(it.id) === createTypeId) ?? creatableTypes[0];

    return (
        <TooltipProvider>
            <div className="space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-1.5">
                    <button
                        type="button"
                        data-testid="links-toggle-btn"
                        aria-expanded={expanded}
                        onClick={() => setExpanded((prev) => !prev)}
                        className="inline-flex cursor-pointer items-center gap-1.5 rounded py-0.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)]"
                    >
                        <Link2 className="h-3.5 w-3.5" />
                        <span>
                            {t('issues.linkedIssues')} ({totalCount})
                        </span>
                        {expanded ? (
                            <ChevronDown className="size-3.5 print:hidden" />
                        ) : (
                            <ChevronRight className="size-3.5 print:hidden" />
                        )}
                    </button>
                    {canLink && (
                        <div className="flex items-center gap-0.5 print:hidden">
                            <Popover
                                open={addingMode === 'issue'}
                                onOpenChange={(open) => {
                                    setLinkError('');
                                    if (open) setExpanded(true);
                                    setAddingMode(open ? 'issue' : null);
                                }}
                            >
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <PopoverTrigger asChild>
                                            <Button
                                                type="button"
                                                variant={addingMode === 'issue' ? 'secondary' : 'ghost'}
                                                size="icon"
                                                data-testid="add-link-toggle"
                                                aria-label={t('issues.addLink')}
                                                aria-expanded={addingMode === 'issue'}
                                                className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                            >
                                                {addingMode === 'issue' ? (
                                                    <X className="h-3.5 w-3.5" />
                                                ) : (
                                                    <Plus className="h-3.5 w-3.5" />
                                                )}
                                            </Button>
                                        </PopoverTrigger>
                                    </TooltipTrigger>
                                    <TooltipContent>{t('issues.addLink')}</TooltipContent>
                                </Tooltip>

                                <PopoverContent
                                    align="end"
                                    sideOffset={6}
                                    data-testid="link-issue-panel"
                                    className="w-[400px] max-w-[calc(100vw-2rem)] space-y-3 p-3"
                                >
                                    {canCreateNew && (
                                        <div
                                            role="tablist"
                                            className="grid grid-cols-2 rounded-md bg-[var(--bg-subtle)] p-0.5 text-xs"
                                        >
                                            <button
                                                type="button"
                                                role="tab"
                                                aria-selected={issueTab === 'create'}
                                                data-testid="link-tab-create-new"
                                                onClick={() => {
                                                    setLinkError('');
                                                    setIssueTab('create');
                                                }}
                                                className={`cursor-pointer rounded px-2.5 py-1.5 font-medium transition-colors ${
                                                    issueTab === 'create'
                                                        ? 'bg-[var(--bg-canvas)] text-[var(--text-primary)] shadow-xs'
                                                        : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                                                }`}
                                            >
                                                {t('issues.linkTabs.createNew')}
                                            </button>
                                            <button
                                                type="button"
                                                role="tab"
                                                aria-selected={issueTab === 'existing'}
                                                data-testid="link-tab-add-existing"
                                                onClick={() => {
                                                    setLinkError('');
                                                    setIssueTab('existing');
                                                }}
                                                className={`cursor-pointer rounded px-2.5 py-1.5 font-medium transition-colors ${
                                                    issueTab === 'existing'
                                                        ? 'bg-[var(--bg-canvas)] text-[var(--text-primary)] shadow-xs'
                                                        : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                                                }`}
                                            >
                                                {t('issues.linkTabs.addExisting')}
                                            </button>
                                        </div>
                                    )}

                                    <Select value={relationshipValue} onValueChange={setRelationshipValue}>
                                        <SelectTrigger
                                            className="h-9 w-full bg-[var(--bg-canvas)] text-xs"
                                            aria-label={t('issues.defineRelationship')}
                                            data-testid="link-relationship-select"
                                        >
                                            <SelectValue placeholder={t('issues.defineRelationship')} />
                                        </SelectTrigger>
                                        <SelectContent className="z-[60] max-h-72">
                                            {RELATIONSHIP_OPTIONS.map((opt) => (
                                                <SelectItem key={opt.value} value={opt.value}>
                                                    {t(opt.labelKey)}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>

                                    {issueTab === 'existing' ? (
                                        <div className="space-y-2">
                                            <form onSubmit={submitLink} className="relative flex items-center">
                                                <Search className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                <Input
                                                    value={targetQuery}
                                                    onChange={(e) => {
                                                        setTargetQuery(e.target.value);
                                                        if (linkError) setLinkError('');
                                                    }}
                                                    placeholder={t('issues.searchWorkItemsPlaceholder')}
                                                    className="h-9 bg-[var(--bg-canvas)] pr-9 pl-8 text-xs"
                                                    data-testid="link-target-key-input"
                                                    autoFocus
                                                />
                                                <button
                                                    type="submit"
                                                    disabled={!targetQuery.trim() || submittingLink}
                                                    aria-label={t('common.add')}
                                                    data-testid="link-submit-btn"
                                                    className="absolute right-1.5 inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded bg-[var(--bg-subtle)] text-[var(--text-secondary)] transition-colors hover:bg-[var(--accent-subtle)] hover:text-[var(--accent-fg)] disabled:cursor-not-allowed disabled:opacity-40"
                                                >
                                                    <CornerDownLeft className="h-3.5 w-3.5" />
                                                </button>
                                            </form>

                                            <div className="space-y-1">
                                                <div className="flex items-center justify-between px-1">
                                                    <span className="text-[11px] font-semibold text-[var(--text-muted)]">
                                                        {targetQuery.trim()
                                                            ? t('issues.searchResults')
                                                            : t('issues.recentIssues')}
                                                    </span>
                                                    {searching && (
                                                        <Loader2 className="h-3 w-3 animate-spin text-[var(--text-muted)]" />
                                                    )}
                                                </div>
                                                {searchResults.length > 0 ? (
                                                    <div
                                                        role="listbox"
                                                        data-testid="link-search-results"
                                                        className="max-h-56 divide-y divide-[var(--border-subtle)] overflow-y-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)]"
                                                    >
                                                        {searchResults.map((item) => (
                                                            <button
                                                                key={item.id}
                                                                type="button"
                                                                role="option"
                                                                disabled={submittingLink}
                                                                data-testid={`link-search-option-${item.key}`}
                                                                onClick={() =>
                                                                    submitExistingTarget({ target_issue_id: item.id })
                                                                }
                                                                className="flex w-full cursor-pointer items-center gap-2 px-2.5 py-2 text-left text-xs transition-colors hover:bg-[var(--bg-hover)] disabled:opacity-50"
                                                            >
                                                                {item.issue_type && (
                                                                    <IssueTypeIcon
                                                                        slug={item.issue_type.slug}
                                                                        icon={item.issue_type.icon}
                                                                        color={item.issue_type.color}
                                                                        size={14}
                                                                        className="shrink-0"
                                                                    />
                                                                )}
                                                                <span className="shrink-0 font-mono font-semibold text-[var(--text-secondary)]">
                                                                    {item.key}
                                                                </span>
                                                                <span className="min-w-0 flex-1 truncate text-[var(--text-primary)]">
                                                                    {item.summary}
                                                                </span>
                                                                {item.status?.name && (
                                                                    <Badge
                                                                        variant="outline"
                                                                        className="shrink-0 text-[10px]"
                                                                    >
                                                                        {item.status.name}
                                                                    </Badge>
                                                                )}
                                                            </button>
                                                        ))}
                                                    </div>
                                                ) : (
                                                    !searching && (
                                                        <p className="px-1 py-2 text-xs text-[var(--text-muted)]">
                                                            {t('issues.noMatchingIssues')}
                                                        </p>
                                                    )
                                                )}
                                            </div>
                                        </div>
                                    ) : (
                                        <form
                                            onSubmit={(e) => void submitCreateAndLink(e)}
                                            className="flex items-center gap-2"
                                            data-testid="link-create-new-form"
                                        >
                                            <Select value={createTypeId} onValueChange={setCreateTypeId}>
                                                <SelectTrigger
                                                    className="h-9 w-auto min-w-[64px] shrink-0 bg-[var(--bg-canvas)] px-2 text-xs"
                                                    aria-label={t('globalCreate.issueTypeLabel')}
                                                    data-testid="link-create-type-select"
                                                >
                                                    {activeCreateType ? (
                                                        <span className="inline-flex items-center gap-1.5">
                                                            <IssueTypeIcon
                                                                slug={activeCreateType.slug}
                                                                icon={activeCreateType.icon}
                                                                color={activeCreateType.color}
                                                                size={14}
                                                            />
                                                        </span>
                                                    ) : (
                                                        <SelectValue />
                                                    )}
                                                </SelectTrigger>
                                                <SelectContent className="z-[60]">
                                                    {creatableTypes.map((it) => (
                                                        <SelectItem key={it.id} value={String(it.id)}>
                                                            <span className="inline-flex items-center gap-1.5">
                                                                <IssueTypeIcon
                                                                    slug={it.slug}
                                                                    icon={it.icon}
                                                                    color={it.color}
                                                                    size={13}
                                                                />
                                                                <span>{it.name}</span>
                                                            </span>
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                            <div className="relative flex min-w-0 flex-1 items-center">
                                                <Input
                                                    value={createSummary}
                                                    onChange={(e) => {
                                                        setCreateSummary(e.target.value);
                                                        if (linkError) setLinkError('');
                                                    }}
                                                    placeholder={t('issues.createLinkedSummaryPlaceholder')}
                                                    className="h-9 bg-[var(--bg-canvas)] pr-9 text-xs"
                                                    data-testid="link-create-summary-input"
                                                    maxLength={255}
                                                    autoFocus
                                                    required
                                                />
                                                <button
                                                    type="submit"
                                                    disabled={!createSummary.trim() || submittingLink}
                                                    aria-label={t('common.create')}
                                                    data-testid="link-create-submit-btn"
                                                    className="absolute right-1.5 inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded bg-[var(--bg-subtle)] text-[var(--text-secondary)] transition-colors hover:bg-[var(--accent-subtle)] hover:text-[var(--accent-fg)] disabled:cursor-not-allowed disabled:opacity-40"
                                                >
                                                    {submittingLink ? (
                                                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                                                    ) : (
                                                        <CornerDownLeft className="h-3.5 w-3.5" />
                                                    )}
                                                </button>
                                            </div>
                                        </form>
                                    )}

                                    {isScheduleLinkType(selectedRel.linkType) && (
                                        <div className="border-t border-[var(--border-subtle)] pt-2">
                                            <div className="flex items-center gap-1.5">
                                                <button
                                                    type="button"
                                                    onClick={() => setSchedulingOpen((open) => !open)}
                                                    aria-expanded={schedulingOpen}
                                                    data-testid="link-scheduling-toggle"
                                                    className="inline-flex cursor-pointer items-center gap-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                                                >
                                                    {schedulingOpen ? (
                                                        <ChevronDown className="h-3 w-3" />
                                                    ) : (
                                                        <ChevronRight className="h-3 w-3" />
                                                    )}
                                                    <SlidersHorizontal className="h-3 w-3" />
                                                    <span>{t('issues.linkSchedulingToggle')}</span>
                                                </button>
                                                <FieldHelpTooltip text={t('issues.linkSchedulingHint')} />
                                            </div>

                                            {schedulingOpen && (
                                                <div
                                                    data-testid="link-scheduling-fields"
                                                    className="mt-2 grid gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 sm:grid-cols-2"
                                                >
                                                    <div className="space-y-1">
                                                        <div className="flex items-center gap-1 text-[11px] text-[var(--text-muted)]">
                                                            <span>{t('planning.dependencyType')}</span>
                                                            <FieldHelpTooltip
                                                                text={t('planning.dependencyTypeTooltip')}
                                                            />
                                                        </div>
                                                        <Select
                                                            value={depType}
                                                            onValueChange={(v) => setDepType(v as DependencyKind)}
                                                        >
                                                            <SelectTrigger
                                                                className="h-8 text-xs"
                                                                aria-label={t('planning.dependencyType')}
                                                            >
                                                                <SelectValue />
                                                            </SelectTrigger>
                                                            <SelectContent className="z-[60]">
                                                                <SelectItem value="fs">
                                                                    {t('planning.depFs')}
                                                                </SelectItem>
                                                                <SelectItem value="ss">
                                                                    {t('planning.depSs')}
                                                                </SelectItem>
                                                                <SelectItem value="ff">
                                                                    {t('planning.depFf')}
                                                                </SelectItem>
                                                                <SelectItem value="sf">
                                                                    {t('planning.depSf')}
                                                                </SelectItem>
                                                            </SelectContent>
                                                        </Select>
                                                    </div>

                                                    <div className="space-y-1">
                                                        <div className="flex items-center gap-1 text-[11px] text-[var(--text-muted)]">
                                                            <span>{t('planning.lagValue')}</span>
                                                            <FieldHelpTooltip text={t('planning.lagValueTooltip')} />
                                                        </div>
                                                        <div className="flex items-center gap-1.5">
                                                            <Input
                                                                type="number"
                                                                step="any"
                                                                value={lagValue}
                                                                onChange={(e) => setLagValue(e.target.value)}
                                                                className="h-8 flex-1 font-mono text-xs"
                                                                aria-label={t('planning.lagValue')}
                                                                placeholder="0"
                                                            />
                                                            <Select
                                                                value={lagUnit}
                                                                onValueChange={(v) => setLagUnit(v as LagUnit)}
                                                            >
                                                                <SelectTrigger
                                                                    className="h-8 w-20 text-xs"
                                                                    aria-label={t('planning.lagUnit')}
                                                                >
                                                                    <SelectValue />
                                                                </SelectTrigger>
                                                                <SelectContent className="z-[60]">
                                                                    <SelectItem value="day">d</SelectItem>
                                                                    <SelectItem value="hour">h</SelectItem>
                                                                    <SelectItem value="minute">m</SelectItem>
                                                                    <SelectItem value="week">w</SelectItem>
                                                                    <SelectItem value="percent">%</SelectItem>
                                                                </SelectContent>
                                                            </Select>
                                                        </div>
                                                    </div>

                                                    <div className="space-y-1 sm:col-span-2">
                                                        <div className="flex items-center gap-1 text-[11px] text-[var(--text-muted)]">
                                                            <span>{t('planning.lagBasis')}</span>
                                                            <FieldHelpTooltip text={t('planning.lagBasisTooltip')} />
                                                        </div>
                                                        <Select
                                                            value={lagBasis}
                                                            onValueChange={(v) => setLagBasis(v as TimeBasis)}
                                                        >
                                                            <SelectTrigger
                                                                className="h-8 text-xs"
                                                                aria-label={t('planning.lagBasis')}
                                                            >
                                                                <SelectValue />
                                                            </SelectTrigger>
                                                            <SelectContent className="z-[60]">
                                                                <SelectItem value="working">
                                                                    {t('planning.basisWorking')}
                                                                </SelectItem>
                                                                <SelectItem value="elapsed">
                                                                    {t('planning.basisElapsed')}
                                                                </SelectItem>
                                                            </SelectContent>
                                                        </Select>
                                                    </div>
                                                </div>
                                            )}
                                        </div>
                                    )}

                                    {linkError && (
                                        <p role="alert" className="text-[11px] text-[var(--danger-fg)]">
                                            {linkError}
                                        </p>
                                    )}
                                </PopoverContent>
                            </Popover>

                            <Popover
                                open={addingMode === 'web'}
                                onOpenChange={(open) => {
                                    setWebError('');
                                    if (open) setExpanded(true);
                                    setAddingMode(open ? 'web' : null);
                                }}
                            >
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <PopoverTrigger asChild>
                                            <Button
                                                type="button"
                                                variant={addingMode === 'web' ? 'secondary' : 'ghost'}
                                                size="icon"
                                                data-testid="add-web-link-toggle"
                                                aria-label={t('issues.addWebLink')}
                                                aria-expanded={addingMode === 'web'}
                                                className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                            >
                                                {addingMode === 'web' ? (
                                                    <X className="h-3.5 w-3.5" />
                                                ) : (
                                                    <Globe className="h-3.5 w-3.5" />
                                                )}
                                            </Button>
                                        </PopoverTrigger>
                                    </TooltipTrigger>
                                    <TooltipContent>{t('issues.addWebLink')}</TooltipContent>
                                </Tooltip>

                                <PopoverContent
                                    align="end"
                                    sideOffset={6}
                                    data-testid="web-link-popover"
                                    className="w-[380px] max-w-[calc(100vw-2rem)] p-3"
                                >
                                    <form onSubmit={submitWebLink} className="space-y-2.5">
                                        <div className="relative flex items-center">
                                            <Globe className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
                                            <Input
                                                type="url"
                                                value={webUrl}
                                                onChange={(e) => {
                                                    setWebUrl(e.target.value);
                                                    if (webError) setWebError('');
                                                }}
                                                placeholder="https://example.com/spec"
                                                aria-label={t('issues.webLinkUrlLabel')}
                                                className="h-9 pr-9 pl-8 text-xs"
                                                data-testid="web-link-url-input"
                                                autoFocus
                                                required
                                            />
                                            <button
                                                type="submit"
                                                disabled={!webUrl.trim()}
                                                aria-label={t('common.add')}
                                                data-testid="web-link-submit-btn"
                                                className="absolute right-1.5 inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded bg-[var(--bg-subtle)] text-[var(--text-secondary)] transition-colors hover:bg-[var(--accent-subtle)] hover:text-[var(--accent-fg)] disabled:cursor-not-allowed disabled:opacity-40"
                                            >
                                                <CornerDownLeft className="h-3.5 w-3.5" />
                                            </button>
                                        </div>
                                        <div className="space-y-1">
                                            <Label
                                                htmlFor={`web-link-title-${issueId}`}
                                                className="text-[11px] font-medium text-[var(--text-muted)]"
                                            >
                                                {t('issues.attachmentDisplayNameLabel')}
                                            </Label>
                                            <Input
                                                id={`web-link-title-${issueId}`}
                                                value={webTitle}
                                                onChange={(e) => setWebTitle(e.target.value)}
                                                placeholder={t('issues.webLinkTitlePlaceholder')}
                                                aria-label={t('issues.webLinkTitleLabel')}
                                                className="h-8 text-xs"
                                                data-testid="web-link-title-input"
                                                maxLength={255}
                                            />
                                        </div>
                                        {webError && (
                                            <p role="alert" className="text-[11px] text-[var(--danger-fg)]">
                                                {webError}
                                            </p>
                                        )}
                                    </form>
                                </PopoverContent>
                            </Popover>
                        </div>
                    )}
                </div>

                {expanded && safeWebLinks.length > 0 && (
                    <div
                        className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)]"
                        data-testid="issue-web-links-list"
                    >
                        {safeWebLinks.map((wl) => (
                            <div key={wl.id} className="flex items-center justify-between gap-2 px-3 py-2 text-xs">
                                <a
                                    href={wl.url}
                                    target="_blank"
                                    rel="noopener noreferrer"
                                    className="flex min-w-0 items-center gap-2 text-[var(--accent-fg)] hover:underline"
                                >
                                    <Globe className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                    <span className="truncate font-medium">{wl.title}</span>
                                    <span className="hidden shrink-0 text-[11px] text-[var(--text-muted)] sm:inline">
                                        {hostnameOf(wl.url)}
                                    </span>
                                    <ExternalLink className="h-3 w-3 shrink-0" />
                                </a>
                                {canLink && (
                                    <button
                                        type="button"
                                        aria-label={t('common.delete')}
                                        data-testid={`delete-web-link-${wl.id}`}
                                        onClick={() => deleteWebLink(wl.id)}
                                        className="shrink-0 cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                    >
                                        <Trash2 className="h-3.5 w-3.5" />
                                    </button>
                                )}
                            </div>
                        ))}
                    </div>
                )}

                {expanded && links.length > 0 && (
                    <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)]">
                        {links.map((link) => {
                            const depBadge = isScheduleLinkType(link.link_type) ? formatDependencyLabel(link) : '';
                            const isEditing = editingId === link.id;
                            return (
                                <div key={link.id} className="space-y-2 px-3 py-2 text-xs">
                                    <div className="flex items-center justify-between gap-2">
                                        <div className="flex min-w-0 items-center gap-2">
                                            <span className="shrink-0 text-[var(--text-muted)]">
                                                {localizedLinkLabel(link)}
                                            </span>
                                            {depBadge && (
                                                <Tooltip>
                                                    <TooltipTrigger asChild>
                                                        <Badge
                                                            variant="outline"
                                                            className="shrink-0 cursor-help font-mono text-[10px]"
                                                        >
                                                            {depBadge}
                                                        </Badge>
                                                    </TooltipTrigger>
                                                    <TooltipContent className="max-w-xs leading-snug">
                                                        {t('issues.linkSchedulingHint')}
                                                    </TooltipContent>
                                                </Tooltip>
                                            )}
                                            <Link
                                                href={`/browse/${link.related_issue.key}`}
                                                onClick={(event) => {
                                                    if (
                                                        !onSelectIssue ||
                                                        event.button !== 0 ||
                                                        event.metaKey ||
                                                        event.ctrlKey ||
                                                        event.shiftKey ||
                                                        event.altKey
                                                    ) {
                                                        return;
                                                    }
                                                    event.preventDefault();
                                                    onSelectIssue({
                                                        id: link.related_issue.id,
                                                        fullUrl: `/browse/${link.related_issue.key}`,
                                                    });
                                                }}
                                                className="shrink-0 font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                                            >
                                                {link.related_issue.key}
                                            </Link>
                                            <span className="truncate text-[var(--text-primary)]">
                                                {link.related_issue.summary}
                                            </span>
                                        </div>
                                        <div className="flex shrink-0 items-center gap-2">
                                            <Badge variant="outline" className="text-[10px]">
                                                {link.related_issue.status.name}
                                            </Badge>
                                            {canLink && isScheduleLinkType(link.link_type) && !isEditing && (
                                                <button
                                                    type="button"
                                                    onClick={() => startEdit(link)}
                                                    className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--accent-fg)]"
                                                    aria-label={t('common.edit')}
                                                >
                                                    <Pencil className="h-3.5 w-3.5" />
                                                </button>
                                            )}
                                            {canLink && (
                                                <button
                                                    type="button"
                                                    onClick={() => deleteLink(link.id)}
                                                    className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                    aria-label={t('common.delete')}
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </button>
                                            )}
                                        </div>
                                    </div>
                                    {isEditing && (
                                        <div className="flex flex-wrap items-center gap-1.5 rounded bg-[var(--bg-surface)] p-2">
                                            <Select
                                                value={editDepType}
                                                onValueChange={(v) => setEditDepType(v as DependencyKind)}
                                            >
                                                <SelectTrigger className="h-7 w-40 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="fs">{t('planning.depFs')}</SelectItem>
                                                    <SelectItem value="ss">{t('planning.depSs')}</SelectItem>
                                                    <SelectItem value="ff">{t('planning.depFf')}</SelectItem>
                                                    <SelectItem value="sf">{t('planning.depSf')}</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Input
                                                type="number"
                                                step="any"
                                                value={editLagValue}
                                                onChange={(e) => setEditLagValue(e.target.value)}
                                                className="h-7 w-20 font-mono text-xs"
                                            />
                                            <Select
                                                value={editLagUnit}
                                                onValueChange={(v) => setEditLagUnit(v as LagUnit)}
                                            >
                                                <SelectTrigger className="h-7 w-20 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="day">d</SelectItem>
                                                    <SelectItem value="hour">h</SelectItem>
                                                    <SelectItem value="minute">m</SelectItem>
                                                    <SelectItem value="week">w</SelectItem>
                                                    <SelectItem value="percent">%</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Select
                                                value={editLagBasis}
                                                onValueChange={(v) => setEditLagBasis(v as TimeBasis)}
                                            >
                                                <SelectTrigger className="h-7 w-32 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="working">
                                                        {t('planning.basisWorking')}
                                                    </SelectItem>
                                                    <SelectItem value="elapsed">
                                                        {t('planning.basisElapsed')}
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Button
                                                type="button"
                                                size="sm"
                                                className="h-7 px-2 text-xs"
                                                onClick={() => saveEdit(link.id)}
                                            >
                                                <Check className="h-3.5 w-3.5" />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="h-7 px-2 text-xs"
                                                onClick={() => setEditingId(null)}
                                            >
                                                <X className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    )}
                                </div>
                            );
                        })}
                    </div>
                )}
            </div>
        </TooltipProvider>
    );
}
