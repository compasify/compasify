import { AlertTriangle, ArrowDownToLine, ArrowUpFromLine, Check, Copy, RefreshCw, Trash2 } from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';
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
import {
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Skeleton } from '@/components/ui/skeleton';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';

export type GitSyncProviderType = 'github' | 'gitlab';

export interface GitSyncWarningDto {
    code: string;
    path?: string | null;
    message: string;
}

export interface SpaceGitSyncConfigDto {
    id: number;
    organization_id: number;
    space_id: number;
    provider: GitSyncProviderType;
    repo_url: string;
    branch: string;
    docs_root: string;
    is_enabled: boolean;
    auto_push: boolean;
    auto_pull: boolean;
    has_access_token: boolean;
    has_webhook_secret: boolean;
    ssrf_allowlist: string[];
    webhook_url?: string;
    last_synced_commit_sha: string | null;
    last_sync_status: 'idle' | 'success' | 'partial' | 'failed' | null;
    last_sync_error: string | null;
    last_synced_at: string | null;
    updated_at: string;
}

export interface SpaceGitSyncRunDto {
    id: number;
    config_id: number;
    space_id: number;
    direction: 'inbound' | 'outbound';
    status: 'success' | 'partial' | 'failed' | 'skipped';
    commit_sha: string | null;
    pages_created: number;
    pages_updated: number;
    assets_imported: number;
    warnings: GitSyncWarningDto[];
    error_message: string | null;
    triggered_by_id: number | null;
    created_at: string;
}

export interface GitSyncSpaceContext {
    id: number;
    key: string;
    name: string;
    archived_at?: string | null;
}

export interface GitSyncSettingsTabProps {
    space: GitSyncSpaceContext;
    canManage?: boolean;
}

function runStatusBadgeVariant(
    status: 'idle' | 'success' | 'partial' | 'failed' | 'skipped' | null | undefined,
): 'default' | 'success' | 'warning' | 'danger' | 'outline' {
    switch (status) {
        case 'success':
            return 'success';
        case 'partial':
            return 'warning';
        case 'failed':
            return 'danger';
        case 'skipped':
            return 'outline';
        default:
            return 'default';
    }
}

function formatRunTimestamp(iso: string | null | undefined, locale: string): string {
    if (!iso) return '';
    try {
        return new Date(iso).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US', {
            month: 'short',
            day: 'numeric',
            hour: '2-digit',
            minute: '2-digit',
        });
    } catch {
        return iso;
    }
}

export function GitSyncSettingsTab({ space, canManage = true }: GitSyncSettingsTabProps) {
    const { t, locale } = useTranslation();

    const spaceIdent = useMemo(() => encodeURIComponent(space.key), [space.key]);

    const [loading, setLoading] = useState(true);
    const [config, setConfig] = useState<SpaceGitSyncConfigDto | null>(null);
    const [runs, setRuns] = useState<SpaceGitSyncRunDto[]>([]);

    const [provider, setProvider] = useState<GitSyncProviderType>('github');
    const [repoUrl, setRepoUrl] = useState('');
    const [branch, setBranch] = useState('main');
    const [docsRoot, setDocsRoot] = useState('docs');
    const [isEnabled, setIsEnabled] = useState(false);
    const [autoPush, setAutoPush] = useState(false);
    const [autoPull, setAutoPull] = useState(false);
    const [accessToken, setAccessToken] = useState('');
    const [clearAccessToken, setClearAccessToken] = useState(false);
    const [webhookSecret, setWebhookSecret] = useState('');
    const [clearWebhookSecret, setClearWebhookSecret] = useState(false);
    const [allowlistText, setAllowlistText] = useState('');

    const [saving, setSaving] = useState(false);
    const [syncing, setSyncing] = useState<'pull' | 'push' | null>(null);
    const [deleting, setDeleting] = useState(false);
    const [confirmDeleteOpen, setConfirmDeleteOpen] = useState(false);
    const [copiedWebhook, setCopiedWebhook] = useState(false);

    const hydrateForm = useCallback((cfg: SpaceGitSyncConfigDto | null) => {
        if (!cfg) {
            setProvider('github');
            setRepoUrl('');
            setBranch('main');
            setDocsRoot('docs');
            setIsEnabled(false);
            setAutoPush(false);
            setAutoPull(false);
            setAccessToken('');
            setClearAccessToken(false);
            setWebhookSecret('');
            setClearWebhookSecret(false);
            setAllowlistText('');
            return;
        }
        setProvider(cfg.provider);
        setRepoUrl(cfg.repo_url);
        setBranch(cfg.branch);
        setDocsRoot(cfg.docs_root);
        setIsEnabled(cfg.is_enabled);
        setAutoPush(cfg.auto_push);
        setAutoPull(cfg.auto_pull);
        setAccessToken('');
        setClearAccessToken(false);
        setWebhookSecret('');
        setClearWebhookSecret(false);
        setAllowlistText((cfg.ssrf_allowlist ?? []).join('\n'));
    }, []);

    const loadSettings = useCallback(async () => {
        setLoading(true);
        const res = await docsRequest<{
            config: SpaceGitSyncConfigDto | null;
            runs: SpaceGitSyncRunDto[];
        }>('GET', `/docs/projects/${spaceIdent}/git-sync`);
        setLoading(false);

        if (res.ok && res.data) {
            setConfig(res.data.config);
            setRuns(res.data.runs ?? []);
            hydrateForm(res.data.config);
        } else if (!res.ok) {
            toast.error(res.message || t('docs.gitSync.loadError'));
        }
    }, [spaceIdent, hydrateForm, t]);

    useEffect(() => {
        void loadSettings();
    }, [loadSettings]);

    const webhookUrl = useMemo(() => {
        if (!config?.id || typeof window === 'undefined') return '';
        return config.webhook_url || `${window.location.origin}/webhooks/docs-git/${config.id}`;
    }, [config?.id, config?.webhook_url]);

    const handleCopyWebhookUrl = async () => {
        if (!webhookUrl || typeof navigator === 'undefined' || !navigator.clipboard) return;
        try {
            await navigator.clipboard.writeText(webhookUrl);
            setCopiedWebhook(true);
            toast.success(t('docs.gitSync.webhookCopied'));
            setTimeout(() => setCopiedWebhook(false), 2000);
        } catch {
            toast.error(t('docs.gitSync.copyError'));
        }
    };

    const handleSave = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!repoUrl.trim()) {
            toast.error(t('docs.gitSync.repoRequired'));
            return;
        }

        const allowlist = allowlistText
            .split(/[\n,]/)
            .map((line) => line.trim())
            .filter(Boolean);

        setSaving(true);
        const res = await docsRequest<{ config: SpaceGitSyncConfigDto }>(
            'PUT',
            `/docs/projects/${spaceIdent}/git-sync`,
            {
                provider,
                repo_url: repoUrl.trim(),
                branch: branch.trim() || 'main',
                docs_root: docsRoot.trim() || 'docs',
                is_enabled: isEnabled,
                auto_push: autoPush,
                auto_pull: autoPull,
                access_token: accessToken.trim() || undefined,
                clear_access_token: clearAccessToken || undefined,
                webhook_secret: webhookSecret.trim() || undefined,
                clear_webhook_secret: clearWebhookSecret || undefined,
                ssrf_allowlist: allowlist,
            },
        );
        setSaving(false);

        if (res.ok && res.data?.config) {
            setConfig(res.data.config);
            hydrateForm(res.data.config);
            toast.success(t('docs.gitSync.savedSuccess'));
        } else {
            toast.error(res.message || t('docs.gitSync.saveError'));
        }
    };

    const handleSync = async (direction: 'pull' | 'push') => {
        if (!config) return;
        setSyncing(direction);
        const res = await docsRequest<{ config: SpaceGitSyncConfigDto; run: SpaceGitSyncRunDto }>(
            'POST',
            `/docs/projects/${spaceIdent}/git-sync/${direction}`,
        );
        setSyncing(null);

        if (res.ok && res.data) {
            setConfig(res.data.config);
            setRuns((prev) => [res.data!.run, ...prev.filter((r) => r.id !== res.data!.run.id)].slice(0, 25));
            if (res.data.run.status === 'failed') {
                toast.error(res.data.run.error_message || t('docs.gitSync.syncFailed'));
            } else if (res.data.run.status === 'partial') {
                toast.warning(t('docs.gitSync.syncPartial'));
            } else if (res.data.run.status === 'skipped') {
                toast.info(t('docs.gitSync.syncSkipped'));
            } else {
                toast.success(direction === 'pull' ? t('docs.gitSync.pullSuccess') : t('docs.gitSync.pushSuccess'));
            }
        } else {
            toast.error(res.message || t('docs.gitSync.syncFailed'));
        }
    };

    const handleDelete = async () => {
        setDeleting(true);
        const res = await docsRequest<{ deleted: boolean }>('DELETE', `/docs/projects/${spaceIdent}/git-sync`);
        setDeleting(false);
        setConfirmDeleteOpen(false);
        if (res.ok) {
            setConfig(null);
            hydrateForm(null);
            toast.success(t('docs.gitSync.deletedSuccess'));
        } else {
            toast.error(res.message || t('docs.gitSync.deleteError'));
        }
    };

    const isArchived = Boolean(space.archived_at);
    const readOnly = !canManage || isArchived;

    if (loading) {
        return (
            <div className="space-y-4 py-2">
                <Skeleton className="h-10 w-full" />
                <Skeleton className="h-10 w-full" />
                <Skeleton className="h-28 w-full" />
            </div>
        );
    }

    return (
        <>
            <div className="space-y-6">
                <form onSubmit={handleSave} className="space-y-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div className="min-w-0 flex-1 basis-60 space-y-1.5">
                            <p className="text-xs text-[var(--text-muted)]">{t('docs.gitSync.subheading')}</p>
                            {config?.last_sync_status && (
                                <div className="flex flex-wrap items-center gap-2">
                                    <Badge variant={runStatusBadgeVariant(config.last_sync_status)}>
                                        {t(`docs.gitSync.status.${config.last_sync_status}`)}
                                    </Badge>
                                    {config.last_synced_commit_sha && (
                                        <span className="font-mono text-xs text-[var(--text-secondary)]">
                                            {config.last_synced_commit_sha.slice(0, 7)}
                                        </span>
                                    )}
                                </div>
                            )}
                        </div>
                        {config && !readOnly && (
                            <div className="flex flex-wrap items-center gap-2">
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    onClick={() => void handleSync('pull')}
                                    disabled={syncing !== null || saving}
                                >
                                    {syncing === 'pull' ? (
                                        <RefreshCw className="size-3.5 animate-spin" />
                                    ) : (
                                        <ArrowDownToLine className="size-3.5" />
                                    )}
                                    {t('docs.gitSync.pullNow')}
                                </Button>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    onClick={() => void handleSync('push')}
                                    disabled={syncing !== null || saving}
                                >
                                    {syncing === 'push' ? (
                                        <RefreshCw className="size-3.5 animate-spin" />
                                    ) : (
                                        <ArrowUpFromLine className="size-3.5" />
                                    )}
                                    {t('docs.gitSync.pushNow')}
                                </Button>
                            </div>
                        )}
                    </div>

                    {config?.last_sync_error && (
                        <SettingsNote icon={AlertTriangle} tone="danger" className="wrap-anywhere">
                            {config.last_sync_error}
                        </SettingsNote>
                    )}

                    <div className="grid gap-4 border-t border-[var(--border-subtle)] pt-4 sm:grid-cols-2">
                        <SettingsField id="git-sync-provider" label={t('docs.gitSync.providerLabel')}>
                            <Select
                                value={provider}
                                onValueChange={(v) => setProvider(v as GitSyncProviderType)}
                                disabled={readOnly}
                            >
                                <SelectTrigger id="git-sync-provider">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="github">GitHub</SelectItem>
                                    <SelectItem value="gitlab">GitLab</SelectItem>
                                </SelectContent>
                            </Select>
                        </SettingsField>
                        <SettingsField id="git-sync-repo" label={t('docs.gitSync.repoUrlLabel')}>
                            <Input
                                id="git-sync-repo"
                                value={repoUrl}
                                onChange={(e) => setRepoUrl(e.target.value)}
                                placeholder={
                                    provider === 'github'
                                        ? 'https://github.com/org/docs-repo'
                                        : 'https://gitlab.com/org/docs-repo'
                                }
                                disabled={readOnly}
                                required
                            />
                        </SettingsField>
                        <SettingsField id="git-sync-branch" label={t('docs.gitSync.branchLabel')}>
                            <Input
                                id="git-sync-branch"
                                value={branch}
                                onChange={(e) => setBranch(e.target.value)}
                                placeholder="main"
                                disabled={readOnly}
                            />
                        </SettingsField>
                        <SettingsField id="git-sync-root" label={t('docs.gitSync.docsRootLabel')}>
                            <Input
                                id="git-sync-root"
                                value={docsRoot}
                                onChange={(e) => setDocsRoot(e.target.value)}
                                placeholder="docs"
                                disabled={readOnly}
                            />
                        </SettingsField>
                        <SettingsField
                            id="git-sync-token"
                            label={t('docs.gitSync.accessTokenLabel')}
                            hint={
                                <>
                                    {config?.has_access_token && !clearAccessToken
                                        ? t('docs.gitSync.secretConfigured')
                                        : t('docs.gitSync.secretUnset')}
                                    {config?.has_access_token && !readOnly && (
                                        <button
                                            type="button"
                                            onClick={() => {
                                                setClearAccessToken((prev) => !prev);
                                                setAccessToken('');
                                            }}
                                            className="ml-2 cursor-pointer underline hover:text-[var(--text-primary)] max-sm:py-2"
                                        >
                                            {clearAccessToken
                                                ? t('docs.gitSync.undoClearSecret')
                                                : t('docs.gitSync.clearAccessToken')}
                                        </button>
                                    )}
                                </>
                            }
                        >
                            <Input
                                id="git-sync-token"
                                type="password"
                                autoComplete="new-password"
                                value={accessToken}
                                onChange={(e) => {
                                    setAccessToken(e.target.value);
                                    if (e.target.value) setClearAccessToken(false);
                                }}
                                placeholder={
                                    config?.has_access_token
                                        ? t('docs.gitSync.secretKeepPlaceholder')
                                        : t('docs.gitSync.accessTokenPlaceholder')
                                }
                                disabled={readOnly}
                            />
                        </SettingsField>
                        <SettingsField
                            id="git-sync-webhook-secret"
                            label={t('docs.gitSync.webhookSecretLabel')}
                            hint={
                                <>
                                    {config?.has_webhook_secret && !clearWebhookSecret
                                        ? t('docs.gitSync.secretConfigured')
                                        : t('docs.gitSync.secretUnset')}
                                    {config?.has_webhook_secret && !readOnly && (
                                        <button
                                            type="button"
                                            onClick={() => {
                                                setClearWebhookSecret((prev) => !prev);
                                                setWebhookSecret('');
                                            }}
                                            className="ml-2 cursor-pointer underline hover:text-[var(--text-primary)] max-sm:py-2"
                                        >
                                            {clearWebhookSecret
                                                ? t('docs.gitSync.undoClearSecret')
                                                : t('docs.gitSync.clearWebhookSecret')}
                                        </button>
                                    )}
                                </>
                            }
                        >
                            <Input
                                id="git-sync-webhook-secret"
                                type="password"
                                autoComplete="new-password"
                                value={webhookSecret}
                                onChange={(e) => {
                                    setWebhookSecret(e.target.value);
                                    if (e.target.value) setClearWebhookSecret(false);
                                }}
                                placeholder={
                                    config?.has_webhook_secret
                                        ? t('docs.gitSync.secretKeepPlaceholder')
                                        : t('docs.gitSync.webhookSecretPlaceholder')
                                }
                                disabled={readOnly}
                            />
                        </SettingsField>
                    </div>

                    {config?.id && (
                        <SettingsField
                            id="git-sync-webhook-url"
                            label={t('docs.gitSync.webhookUrlLabel')}
                            hint={
                                provider === 'github'
                                    ? t('docs.gitSync.githubWebhookHint')
                                    : t('docs.gitSync.gitlabWebhookHint')
                            }
                        >
                            <div className="flex items-center gap-2">
                                <Input
                                    id="git-sync-webhook-url"
                                    value={webhookUrl}
                                    readOnly
                                    className="font-mono text-xs"
                                />
                                <Button type="button" variant="outline" onClick={() => void handleCopyWebhookUrl()}>
                                    {copiedWebhook ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
                                    {t('common.copy')}
                                </Button>
                            </div>
                        </SettingsField>
                    )}

                    <SettingsField id="git-sync-allowlist" label={t('docs.gitSync.ssrfAllowlistLabel')}>
                        <Textarea
                            id="git-sync-allowlist"
                            value={allowlistText}
                            onChange={(e) => setAllowlistText(e.target.value)}
                            placeholder={t('docs.gitSync.ssrfAllowlistPlaceholder')}
                            rows={2}
                            disabled={readOnly}
                            className="font-mono text-xs"
                        />
                    </SettingsField>

                    <div>
                        <SettingsToggle
                            id="git-sync-enabled"
                            label={t('docs.gitSync.enableLabel')}
                            description={t('docs.gitSync.enableHint')}
                            checked={isEnabled}
                            onCheckedChange={setIsEnabled}
                            disabled={readOnly}
                            className="px-0"
                        />
                        <SettingsToggle
                            id="git-sync-auto-push"
                            label={t('docs.gitSync.autoPushLabel')}
                            description={t('docs.gitSync.autoPushHint')}
                            checked={autoPush}
                            onCheckedChange={setAutoPush}
                            disabled={readOnly}
                            className="px-0"
                        />
                        <SettingsToggle
                            id="git-sync-auto-pull"
                            label={t('docs.gitSync.autoPullLabel')}
                            description={t('docs.gitSync.autoPullHint')}
                            checked={autoPull}
                            onCheckedChange={setAutoPull}
                            disabled={readOnly}
                            className="px-0"
                        />
                    </div>

                    {!readOnly && (
                        <div className="flex flex-col-reverse gap-2 border-t border-[var(--border-subtle)] pt-4 sm:flex-row sm:items-center sm:justify-end">
                            {config && (
                                <Button
                                    type="button"
                                    variant="ghost"
                                    onClick={() => setConfirmDeleteOpen(true)}
                                    disabled={syncing !== null || saving || deleting}
                                    className="text-[var(--danger-fg)] hover:bg-[var(--danger-bg)] sm:mr-auto"
                                >
                                    <Trash2 className="size-4" />
                                    {t('docs.gitSync.removeConfig')}
                                </Button>
                            )}
                            <Button type="submit" disabled={saving || syncing !== null}>
                                {saving ? t('common.saving') : t('docs.gitSync.saveConfig')}
                            </Button>
                        </div>
                    )}
                </form>

                <section className="border-t border-[var(--border-subtle)] pt-4">
                    <div className="mb-3 flex items-center justify-between gap-2">
                        <h3 className="text-xs font-semibold text-[var(--text-primary)]">
                            {t('docs.gitSync.runsHeading')}
                        </h3>
                        <Button type="button" variant="ghost" size="sm" onClick={() => void loadSettings()}>
                            <RefreshCw className="size-3.5" />
                            {t('docs.gitSync.refreshRuns')}
                        </Button>
                    </div>
                    {runs.length === 0 ? (
                        <p className="text-sm text-[var(--text-muted)]">{t('docs.gitSync.noRuns')}</p>
                    ) : (
                        <SettingsRows>
                            {runs.map((run) => (
                                <SettingsRow
                                    key={run.id}
                                    className="px-0 hover:bg-transparent"
                                    title={
                                        run.direction === 'inbound'
                                            ? t('docs.gitSync.directionInbound')
                                            : t('docs.gitSync.directionOutbound')
                                    }
                                    meta={
                                        <>
                                            <Badge variant={runStatusBadgeVariant(run.status)}>
                                                {t(`docs.gitSync.status.${run.status}`)}
                                            </Badge>
                                            {run.commit_sha && (
                                                <span className="font-mono text-xs font-normal text-[var(--text-secondary)]">
                                                    {run.commit_sha.slice(0, 7)}
                                                </span>
                                            )}
                                        </>
                                    }
                                    description={`+${run.pages_created} ${t('docs.gitSync.pagesCreated')} · ~${run.pages_updated} ${t('docs.gitSync.pagesUpdated')} · ${run.assets_imported} ${t('docs.gitSync.assetsImported')}`}
                                    actions={
                                        <span className="text-xs text-[var(--text-muted)]">
                                            {formatRunTimestamp(run.created_at, locale)}
                                        </span>
                                    }
                                >
                                    {run.error_message && (
                                        <SettingsNote tone="danger" className="mt-2 wrap-anywhere">
                                            {run.error_message}
                                        </SettingsNote>
                                    )}
                                    {Array.isArray(run.warnings) && run.warnings.length > 0 && (
                                        <SettingsNote icon={AlertTriangle} tone="warning" className="mt-2">
                                            <ul className="space-y-1 wrap-anywhere">
                                                {run.warnings.map((w, idx) => (
                                                    <li key={idx}>
                                                        {w.path ? `[${w.path}] ` : ''}
                                                        {w.message}
                                                    </li>
                                                ))}
                                            </ul>
                                        </SettingsNote>
                                    )}
                                </SettingsRow>
                            ))}
                        </SettingsRows>
                    )}
                </section>
            </div>

            <AlertDialog open={confirmDeleteOpen} onOpenChange={setConfirmDeleteOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.gitSync.deleteConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('docs.gitSync.deleteConfirmDescription')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={deleting}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void handleDelete()} disabled={deleting}>
                            {deleting ? t('docs.gitSync.deleting') : t('docs.gitSync.deleteConfirmAction')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}
