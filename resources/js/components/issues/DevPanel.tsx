import { Link, router } from '@inertiajs/react';
import {
    Activity,
    AlertTriangle,
    CheckCircle2,
    ChevronDown,
    ChevronRight,
    Copy,
    ExternalLink,
    GitBranch,
    GitCommit,
    GitPullRequest,
    Link2,
    MoreHorizontal,
    Rocket,
    X,
} from 'lucide-react';
import { type ReactNode, useRef, useState } from 'react';
import { toast } from 'sonner';
import {
    commitMessage,
    developmentUrl,
    externalDevelopmentUrl,
    issueUrl,
    suggestedBranchName,
} from '@/components/issues/development-links';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { serverMessage } from '@/i18n/server-messages';
import type { IssueDevLinkDto } from '@/types/automation';
import type { DevDeploymentDto, DevPipelineDto, GitLabRepoMappingDto } from '@/types/enterprise-integrations';

function statusBadgeVariant(status: string): 'success' | 'danger' | 'warning' | 'default' | 'outline' {
    const s = status.toLowerCase();
    if (s === 'merged' || s === 'success' || s === 'passed' || s === 'active') return 'success';
    if (s === 'failure' || s === 'failed' || s === 'error' || s === 'closed' || s === 'deleted') return 'danger';
    if (s === 'running' || s === 'pending' || s === 'opened') return 'warning';
    return 'default';
}

export function DevPanel({
    links,
    compact = false,
    canEdit = false,
    defaultExpanded = true,
    dragHandle,
    issueId,
    issueKey,
    issueSummary = '',
    isBug = false,
    projectId,
    gitlabMappings = [],
    pipelines = [],
    deployments = [],
    onUpdated,
}: {
    links: IssueDevLinkDto[];
    compact?: boolean;
    canEdit?: boolean;
    defaultExpanded?: boolean;
    dragHandle?: ReactNode;
    issueId?: number;
    issueKey?: string;
    issueSummary?: string;
    isBug?: boolean;
    projectId?: number;
    gitlabMappings?: GitLabRepoMappingDto[];
    pipelines?: DevPipelineDto[];
    deployments?: DevDeploymentDto[];
    onUpdated?: () => void;
}) {
    const { t, locale } = useTranslation();

    const branches = links.filter((l) => l.kind === 'branch');
    const commits = links.filter((l) => l.kind === 'commit');
    const prs = links.filter((l) => l.kind === 'pull_request');
    const ciRuns = links.filter((l) => l.kind === 'ci_run');

    const [expanded, setExpanded] = useState(defaultExpanded);
    const [branchModalOpen, setBranchModalOpen] = useState(false);
    const [mrModalOpen, setMrModalOpen] = useState(false);
    const [selectedMappingId, setSelectedMappingId] = useState(
        gitlabMappings[0]?.id ? String(gitlabMappings[0].id) : '',
    );
    const [branchName, setBranchName] = useState('');
    const [sourceBranch, setSourceBranch] = useState(gitlabMappings[0]?.default_branch ?? 'main');
    const [targetBranch, setTargetBranch] = useState(gitlabMappings[0]?.default_branch ?? 'main');
    const [mrTitle, setMrTitle] = useState('');
    const [mrDescription, setMrDescription] = useState('');
    const [mrDraft, setMrDraft] = useState(false);
    const [submitting, setSubmitting] = useState(false);
    const [branchError, setBranchError] = useState<string | null>(null);
    const [mrError, setMrError] = useState<string | null>(null);

    const [linkAddress, setLinkAddress] = useState('');
    const [linkError, setLinkError] = useState<string | null>(null);
    const [linking, setLinking] = useState(false);
    const [linkFormOpen, setLinkFormOpen] = useState(false);
    const linkInputRef = useRef<HTMLInputElement>(null);

    const suggestedBranch = issueKey ? suggestedBranchName(issueKey, issueSummary, isBug) : '';
    const suggestedCommit = issueKey ? commitMessage(issueKey, issueSummary) : '';
    const activeMappingId = selectedMappingId || (gitlabMappings[0]?.id ? String(gitlabMappings[0].id) : '');
    const showGitLabActions = !compact && canEdit && Boolean(issueId) && gitlabMappings.length > 0;
    const canCopy = Boolean(issueKey) && gitlabMappings.length > 0;
    const totalCount = links.length + pipelines.length + deployments.length;

    const submitCreateBranch = (e: React.FormEvent) => {
        e.preventDefault();
        if (!issueId || !activeMappingId || !branchName.trim()) return;
        setSubmitting(true);
        setBranchError(null);
        router.post(
            `/issues/${issueId}/gitlab/branches`,
            {
                mapping_id: Number(activeMappingId),
                branch_name: branchName.trim(),
                source_ref: sourceBranch.trim() || 'main',
            },
            {
                preserveState: true,
                preserveScroll: true,
                onFinish: () => setSubmitting(false),
                onSuccess: () => {
                    setBranchModalOpen(false);
                    onUpdated?.();
                },
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
                    setBranchError(msg);
                    toast.error(msg);
                },
            },
        );
    };

    const submitLink = (e: React.FormEvent) => {
        e.preventDefault();
        if (!issueId || !linkAddress.trim()) return;
        setLinkError(null);
        router.post(
            `/issues/${issueId}/dev-links`,
            { url: linkAddress.trim() },
            {
                preserveState: true,
                preserveScroll: true,
                onStart: () => setLinking(true),
                onFinish: () => setLinking(false),
                onSuccess: () => {
                    setLinkAddress('');
                    setLinkFormOpen(false);
                    onUpdated?.();
                },
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    setLinkError(
                        typeof first === 'string' ? serverMessage(first, locale) : t('errors.serverErrorTitle'),
                    );
                },
            },
        );
    };

    const copy = async (text: string) => {
        try {
            await navigator.clipboard.writeText(text);
            toast.success(t('common.copied'));
        } catch {
            toast.error(t('common.copyFailed'));
        }
    };

    const openBranchModal = () => {
        const mapping = gitlabMappings.find((m) => String(m.id) === activeMappingId);
        setSourceBranch(mapping?.default_branch ?? 'main');
        setBranchName(suggestedBranch);
        setBranchError(null);
        setBranchModalOpen(true);
    };

    const openMrModal = () => {
        const mapping = gitlabMappings.find((m) => String(m.id) === activeMappingId);
        setTargetBranch(mapping?.default_branch ?? 'main');
        setBranchName(branches[0]?.branch_name ?? branches[0]?.title ?? suggestedBranch);
        setMrTitle(suggestedCommit);
        setMrDescription(issueKey ? issueUrl(issueKey) : '');
        setMrError(null);
        setMrModalOpen(true);
    };

    const removeLink = (link: IssueDevLinkDto) => {
        router.delete(`/issues/${issueId}/dev-links/${link.id}`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: () => {
                toast.success(t('platform.devPanel.linkRemoved'));
                onUpdated?.();
            },
            onError: () => {
                toast.error(t('errors.serverErrorTitle'));
            },
        });
    };

    const withRemove = (link: IssueDevLinkDto, row: ReactNode) => (
        <div key={link.id} className="group/link relative pointer-coarse:[&>a]:pr-10">
            {row}
            {!compact && canEdit && issueId && (
                <Button
                    type="button"
                    size="icon"
                    variant="ghost"
                    className="absolute top-1/2 right-1 size-6 -translate-y-1/2 bg-[var(--bg-hover)] text-[var(--text-muted)] opacity-0 hover:text-[var(--danger-fg)] focus-visible:opacity-100 group-hover/link:opacity-100 pointer-coarse:size-8 pointer-coarse:opacity-100 print:hidden"
                    title={t('platform.devPanel.removeLink')}
                    aria-label={`${t('platform.devPanel.removeLink')}: ${link.title}`}
                    onClick={() => removeLink(link)}
                >
                    <X className="h-3.5 w-3.5" />
                </Button>
            )}
        </div>
    );

    const submitCreateMr = (e: React.FormEvent) => {
        e.preventDefault();
        if (!issueId || !activeMappingId || !branchName.trim() || !mrTitle.trim()) return;
        setSubmitting(true);
        setMrError(null);
        router.post(
            `/issues/${issueId}/gitlab/merge-requests`,
            {
                mapping_id: Number(activeMappingId),
                source_branch: branchName.trim(),
                target_branch: targetBranch.trim() || 'main',
                title: mrDraft && !mrTitle.trim().startsWith('Draft:') ? `Draft: ${mrTitle.trim()}` : mrTitle.trim(),
                description: mrDescription.trim() || null,
            },
            {
                preserveState: true,
                preserveScroll: true,
                onFinish: () => setSubmitting(false),
                onSuccess: () => {
                    setMrModalOpen(false);
                    onUpdated?.();
                },
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
                    setMrError(msg);
                    toast.error(msg);
                },
            },
        );
    };

    return (
        <div className="space-y-3" data-testid="dev-panel">
            <div className="flex flex-wrap items-center justify-between gap-2">
                <button
                    type="button"
                    data-testid="dev-panel-toggle-btn"
                    aria-expanded={expanded}
                    onClick={() => setExpanded((prev) => !prev)}
                    className="inline-flex cursor-pointer items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)] transition-colors hover:text-[var(--accent-fg)]"
                >
                    <GitBranch className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                    <span>{t('platform.devPanel.title')}</span>
                    {expanded ? (
                        <ChevronDown className="size-3.5 text-[var(--text-muted)] print:hidden" />
                    ) : (
                        <ChevronRight className="size-3.5 text-[var(--text-muted)] print:hidden" />
                    )}
                </button>
                <div className="flex items-center gap-1">
                    {totalCount > 0 && (
                        <Badge variant="outline" className="text-[10px]">
                            {totalCount}
                        </Badge>
                    )}
                    {!compact && issueKey && (canCopy || projectId) && (
                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="ghost"
                                    className="size-6 text-[var(--text-muted)] pointer-coarse:size-8 print:hidden"
                                    title={t('platform.devPanel.actions')}
                                    aria-label={t('platform.devPanel.actions')}
                                    data-testid="dev-panel-actions-btn"
                                >
                                    <MoreHorizontal className="size-4" />
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent
                                align="end"
                                onCloseAutoFocus={(event) => {
                                    if (!linkInputRef.current) return;
                                    event.preventDefault();
                                    linkInputRef.current.focus();
                                }}
                            >
                                {canCopy && (
                                    <>
                                        <DropdownMenuItem onSelect={() => void copy(suggestedBranch)}>
                                            <Copy className="size-3.5" />
                                            {t('platform.devPanel.copyBranch')}
                                        </DropdownMenuItem>
                                        <DropdownMenuItem onSelect={() => void copy(suggestedCommit)}>
                                            <Copy className="size-3.5" />
                                            {t('platform.devPanel.copyCommit')}
                                        </DropdownMenuItem>
                                        <DropdownMenuSeparator />
                                    </>
                                )}
                                {showGitLabActions && (
                                    <>
                                        <DropdownMenuItem
                                            onSelect={() => {
                                                setExpanded(true);
                                                setLinkFormOpen(true);
                                            }}
                                            data-testid="dev-panel-paste-link-btn"
                                        >
                                            <Link2 className="size-3.5" />
                                            {t('platform.devPanel.pasteAddress')}
                                        </DropdownMenuItem>
                                        <DropdownMenuItem
                                            onSelect={openBranchModal}
                                            data-testid="dev-panel-create-branch-btn"
                                        >
                                            <GitBranch className="size-3.5" />
                                            {t('enterpriseIntegrations.gitlab.createBranch')}
                                        </DropdownMenuItem>
                                        <DropdownMenuItem onSelect={openMrModal} data-testid="dev-panel-create-mr-btn">
                                            <GitPullRequest className="size-3.5" />
                                            {t('enterpriseIntegrations.gitlab.createMr')}
                                        </DropdownMenuItem>
                                        {projectId && <DropdownMenuSeparator />}
                                    </>
                                )}
                                {projectId && (
                                    <>
                                        <DropdownMenuItem asChild>
                                            <Link href={developmentUrl(projectId, 'development', issueKey)}>
                                                <Activity className="size-3.5" />
                                                {t('platform.devPanel.openDevelopment')}
                                            </Link>
                                        </DropdownMenuItem>
                                        <DropdownMenuItem asChild>
                                            <Link href={developmentUrl(projectId, 'deployments', issueKey)}>
                                                <Rocket className="size-3.5" />
                                                {t('platform.devPanel.openDeployments')}
                                            </Link>
                                        </DropdownMenuItem>
                                    </>
                                )}
                            </DropdownMenuContent>
                        </DropdownMenu>
                    )}
                    {dragHandle}
                </div>
            </div>
            {expanded && (
                <>
                    {totalCount === 0 ? (
                        <p className="text-xs text-[var(--text-muted)]">
                            {canCopy && issueKey
                                ? t('platform.devPanel.emptyHint', { key: issueKey })
                                : t('platform.devPanel.empty')}
                        </p>
                    ) : (
                        <div className="space-y-3 text-xs">
                            {prs.length > 0 && (
                                <div className="space-y-1">
                                    <span className="mb-1.5 block text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('platform.devPanel.pullRequests')} ({prs.length})
                                    </span>
                                    {prs.slice(0, compact ? 2 : 8).map((pr) => {
                                        const meta = pr.metadata ?? {};
                                        const isDraft = Boolean(meta.draft);
                                        const hasConflicts = Boolean(meta.has_conflicts);
                                        const approvalsCount =
                                            typeof meta.approvals_count === 'number' ? meta.approvals_count : null;
                                        const approvalsReq =
                                            typeof meta.approvals_required === 'number'
                                                ? meta.approvals_required
                                                : null;
                                        return withRemove(
                                            pr,
                                            <a
                                                href={externalDevelopmentUrl(pr.url)}
                                                target="_blank"
                                                rel="noreferrer"
                                                className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]"
                                            >
                                                <span className="flex min-w-0 items-center gap-1.5">
                                                    <GitPullRequest className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                                    <span className="truncate font-medium text-[var(--text-primary)]">
                                                        {pr.title}
                                                    </span>
                                                </span>
                                                <span className="flex shrink-0 items-center gap-1">
                                                    {isDraft && (
                                                        <Badge variant="outline" className="text-[9px]">
                                                            {t('enterpriseIntegrations.gitlab.mrDraftBadge')}
                                                        </Badge>
                                                    )}
                                                    {hasConflicts && (
                                                        <Badge variant="danger" className="text-[9px]">
                                                            <AlertTriangle className="mr-0.5 h-2.5 w-2.5" />
                                                            {t('enterpriseIntegrations.gitlab.mrConflictsBadge')}
                                                        </Badge>
                                                    )}
                                                    {approvalsCount !== null &&
                                                        approvalsReq !== null &&
                                                        approvalsReq > 0 && (
                                                            <Badge variant="outline" className="text-[9px]">
                                                                <CheckCircle2 className="mr-0.5 h-2.5 w-2.5" />
                                                                {t('enterpriseIntegrations.gitlab.mrApprovals', {
                                                                    count: approvalsCount,
                                                                    required: approvalsReq,
                                                                })}
                                                            </Badge>
                                                        )}
                                                    <Badge
                                                        variant={statusBadgeVariant(pr.status)}
                                                        className="text-[10px]"
                                                    >
                                                        {pr.status}
                                                    </Badge>
                                                    <ExternalLink className="h-3 w-3 text-[var(--text-muted)]" />
                                                </span>
                                            </a>,
                                        );
                                    })}
                                </div>
                            )}

                            {branches.length > 0 && (
                                <div className="space-y-1">
                                    <span className="mb-1.5 block text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('platform.devPanel.branches')} ({branches.length})
                                    </span>
                                    {branches.slice(0, compact ? 2 : 6).map((b) =>
                                        withRemove(
                                            b,
                                            <a
                                                href={externalDevelopmentUrl(b.url)}
                                                target="_blank"
                                                rel="noreferrer"
                                                className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]"
                                            >
                                                <span className="flex min-w-0 items-center gap-1.5">
                                                    <GitBranch className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                                    <span className="truncate font-mono text-[11px]">{b.title}</span>
                                                </span>
                                                <Badge variant="outline" className="text-[10px]">
                                                    {b.status}
                                                </Badge>
                                            </a>,
                                        ),
                                    )}
                                </div>
                            )}

                            {commits.length > 0 && !compact && (
                                <div className="space-y-1">
                                    <span className="mb-1.5 block text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('platform.devPanel.commits')} ({commits.length})
                                    </span>
                                    {commits.slice(0, 6).map((c) =>
                                        withRemove(
                                            c,
                                            <a
                                                href={externalDevelopmentUrl(c.url)}
                                                target="_blank"
                                                rel="noreferrer"
                                                className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]"
                                            >
                                                <span className="flex min-w-0 items-center gap-1.5">
                                                    <GitCommit className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                                    <span className="truncate">{c.title}</span>
                                                </span>
                                                <span className="shrink-0 font-mono text-[10px] text-[var(--text-muted)]">
                                                    {c.external_id.slice(0, 7)}
                                                </span>
                                            </a>,
                                        ),
                                    )}
                                </div>
                            )}

                            {(ciRuns.length > 0 || pipelines.length > 0) && (
                                <div className="space-y-1">
                                    <span className="mb-1.5 block text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('platform.devPanel.ciStatus')} ({ciRuns.length + pipelines.length})
                                    </span>
                                    {pipelines.slice(0, compact ? 2 : 5).map((pl) => (
                                        <a
                                            key={`pl-${pl.id}`}
                                            href={externalDevelopmentUrl(pl.web_url)}
                                            target="_blank"
                                            rel="noreferrer"
                                            className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]"
                                        >
                                            <span className="flex min-w-0 items-center gap-1.5">
                                                <Activity className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                                <span className="truncate font-mono text-[11px]">
                                                    #{pl.external_id} · {pl.git_ref}
                                                </span>
                                            </span>
                                            <Badge variant={statusBadgeVariant(pl.status)} className="text-[10px]">
                                                {pl.status}
                                            </Badge>
                                        </a>
                                    ))}
                                    {ciRuns.slice(0, compact ? 2 : 5).map((ci) => (
                                        <a
                                            key={ci.id}
                                            href={externalDevelopmentUrl(ci.url)}
                                            target="_blank"
                                            rel="noreferrer"
                                            className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]"
                                        >
                                            <span className="flex min-w-0 items-center gap-1.5">
                                                <Activity className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                                <span className="truncate">{ci.title}</span>
                                            </span>
                                            <Badge variant={statusBadgeVariant(ci.status)} className="text-[10px]">
                                                {ci.status}
                                            </Badge>
                                        </a>
                                    ))}
                                </div>
                            )}

                            {deployments.length > 0 && !compact && (
                                <div className="space-y-1">
                                    <span className="mb-1.5 block text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('enterpriseIntegrations.gitlab.deploymentsTitle')} ({deployments.length})
                                    </span>
                                    {deployments.slice(0, 5).map((dep) => (
                                        <a
                                            key={`dep-${dep.id}`}
                                            href={externalDevelopmentUrl(dep.web_url)}
                                            target="_blank"
                                            rel="noreferrer"
                                            className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]"
                                        >
                                            <span className="flex min-w-0 items-center gap-1.5">
                                                <Rocket className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                                <span className="truncate font-medium">{dep.environment_name}</span>
                                                <span className="truncate font-mono text-[10px] text-[var(--text-muted)]">
                                                    {dep.git_ref}
                                                </span>
                                            </span>
                                            <Badge variant={statusBadgeVariant(dep.status)} className="text-[10px]">
                                                {dep.status}
                                            </Badge>
                                        </a>
                                    ))}
                                </div>
                            )}
                        </div>
                    )}

                    {showGitLabActions && linkFormOpen && (
                        <form onSubmit={submitLink} className="space-y-1 print:hidden">
                            <div className="flex items-center gap-1.5">
                                <Input
                                    ref={linkInputRef}
                                    type="url"
                                    onKeyDown={(e) => {
                                        if (e.key !== 'Escape') return;
                                        e.stopPropagation();
                                        setLinkFormOpen(false);
                                    }}
                                    value={linkAddress}
                                    onChange={(e) => {
                                        setLinkAddress(e.target.value);
                                        setLinkError(null);
                                    }}
                                    placeholder={t('platform.devPanel.pasteAddress')}
                                    aria-label={t('platform.devPanel.pasteAddress')}
                                    aria-invalid={linkError !== null}
                                    data-testid="dev-panel-link-input"
                                    className="h-8 min-w-0 flex-1 text-xs"
                                />
                                <Button
                                    type="submit"
                                    size="sm"
                                    variant="outline"
                                    disabled={linking || !linkAddress.trim()}
                                    data-testid="dev-panel-link-btn"
                                    className="h-8 shrink-0 text-xs"
                                >
                                    {t('platform.devPanel.link')}
                                </Button>
                            </div>
                            {linkError && (
                                <p role="alert" className="text-[11px] text-[var(--danger-fg)]">
                                    {linkError}
                                </p>
                            )}
                        </form>
                    )}
                </>
            )}

            {/* Create Branch Modal */}
            <Dialog open={branchModalOpen} onOpenChange={setBranchModalOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('enterpriseIntegrations.gitlab.createBranchTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitCreateBranch} className="space-y-3">
                        {branchError && (
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {branchError}
                            </div>
                        )}
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.gitlab.repoLabel')}</Label>
                            <Select value={activeMappingId} onValueChange={setSelectedMappingId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {gitlabMappings.map((m) => (
                                        <SelectItem key={m.id} value={String(m.id)}>
                                            {m.path_with_namespace}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.gitlab.branchName')}</Label>
                            <Input value={branchName} onChange={(e) => setBranchName(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.gitlab.sourceBranch')}</Label>
                            <Input value={sourceBranch} onChange={(e) => setSourceBranch(e.target.value)} required />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setBranchModalOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={submitting} data-testid="submit-create-branch-btn">
                                {submitting ? t('common.creating') : t('enterpriseIntegrations.gitlab.createBranch')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Create MR Modal */}
            <Dialog open={mrModalOpen} onOpenChange={setMrModalOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('enterpriseIntegrations.gitlab.createMrTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitCreateMr} className="space-y-3">
                        {mrError && (
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {mrError}
                            </div>
                        )}
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.gitlab.repoLabel')}</Label>
                            <Select value={activeMappingId} onValueChange={setSelectedMappingId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {gitlabMappings.map((m) => (
                                        <SelectItem key={m.id} value={String(m.id)}>
                                            {m.path_with_namespace}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="grid gap-2 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.gitlab.sourceBranch')}</Label>
                                <Input value={branchName} onChange={(e) => setBranchName(e.target.value)} required />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.gitlab.targetBranch')}</Label>
                                <Input
                                    value={targetBranch}
                                    onChange={(e) => setTargetBranch(e.target.value)}
                                    required
                                />
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.gitlab.mrTitle')}</Label>
                            <Input value={mrTitle} onChange={(e) => setMrTitle(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.gitlab.mrDescription')}</Label>
                            <Textarea
                                rows={3}
                                value={mrDescription}
                                onChange={(e) => setMrDescription(e.target.value)}
                            />
                        </div>
                        <label className="flex items-center gap-2 text-xs">
                            <Switch checked={mrDraft} onCheckedChange={setMrDraft} />
                            <span>{t('enterpriseIntegrations.gitlab.mrDraft')}</span>
                        </label>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setMrModalOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={submitting} data-testid="submit-create-mr-btn">
                                {submitting ? t('common.creating') : t('enterpriseIntegrations.gitlab.createMr')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );
}
