import { ArrowRight, Globe, Loader2, Lock, Pencil, RefreshCw, Search, ShieldAlert, Trash2, X } from 'lucide-react';
import { type FormEvent, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation, type TranslationKey } from '@/i18n';
import { addProjectTree, redmineProtocol, type RedmineProject } from '@/lib/redmine';
import { request } from '@/lib/sync';
import type { SourceGrant } from '@/lib/syncApps';
import RedmineConflicts from './RedmineConflicts';
import RedmineImportPanel from './RedmineImportPanel';
import { RedmineAccessHelp } from './RedmineImportRun';

type Resource =
    | 'projects'
    | 'current_user'
    | 'trackers'
    | 'issue_statuses'
    | 'issues'
    | 'issue_details'
    | 'attachments'
    | 'time_entries';
type Discovery = {
    connection_id: number;
    base_url?: string | null;
    auth_type?: 'api_key' | 'basic' | null;
    username?: string | null;
    has_custom_ca?: boolean;
    acknowledge_http?: boolean;
    version: string | null;
    capabilities: Partial<Record<Resource, 'read' | 'unknown' | 'denied'>>;
    projects: RedmineProject[];
    plaintext: boolean;
};
type Scan = {
    connection_id: number;
    project_ids: number[];
    disabled_project_ids?: number[];
    imported_by_project?: Record<string, number>;
    scheduled: boolean;
    schedule_seal?: string | null;
    state: 'ready' | 'queued' | 'running' | 'paused' | 'denied' | 'failed' | 'complete';
    error: string | null;
    streams: { project_id: number; resource: Resource; entities: number; watermark: string | null }[];
};
type RemoveProjectTarget = {
    projectId: number;
    name: string;
    issues: number;
    details: number;
    imported: number;
};
type Saved = {
    id: number;
    base_url?: string | null;
    auth_type?: 'api_key' | 'basic' | null;
    username?: string | null;
    has_custom_ca?: boolean;
    acknowledge_http?: boolean;
    state: Scan['state'];
    scheduled?: boolean;
    approved_projects?: number;
    staged_issues?: number;
    last_full_at?: string | null;
    created_at?: string | null;
};
type EditTarget = {
    id: number;
    base_url?: string | null;
    auth_type?: 'api_key' | 'basic' | null;
    username?: string | null;
    has_custom_ca?: boolean;
    acknowledge_http?: boolean;
};
type Perform = (work: () => Promise<void>) => Promise<void>;

function connectionStateVariant(state: Scan['state']): 'success' | 'primary' | 'warning' | 'danger' | 'default' {
    if (state === 'complete') return 'success';
    if (state === 'ready' || state === 'queued' || state === 'running') return 'primary';
    if (state === 'paused') return 'warning';
    if (state === 'denied' || state === 'failed') return 'danger';
    return 'default';
}

const control =
    'block w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-3 py-2 text-sm';
const panel = 'space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4';
const muted = 'text-sm text-[var(--text-muted)]';

function ConnectionForm({
    scopes,
    perform,
    connected,
    reauthenticateId,
    initialUrl,
    refreshKey = 0,
    onEdit,
    onDelete,
}: {
    scopes: SourceGrant[];
    reauthenticateId?: number;
    initialUrl?: string;
    refreshKey?: number;
    perform: Perform;
    connected: (source: Discovery, scan?: Scan) => void;
    onEdit?: (target: EditTarget) => void;
    onDelete?: (target: { id: number; base_url?: string | null }) => void;
}) {
    const { t } = useTranslation();
    const [url, setUrl] = useState(initialUrl ?? '');
    const [installationId, setInstallationId] = useState(() =>
        scopes.length === 1 ? String(scopes[0].installation) : '',
    );
    const [basic, setBasic] = useState(false);
    const [acknowledged, setAcknowledged] = useState(false);
    const [saved, setSaved] = useState<Saved[] | null>();
    const [listVersion, setListVersion] = useState(0);
    const password = useRef<HTMLInputElement>(null);
    const protocol = redmineProtocol(url);
    const http = protocol === 'http:';

    useEffect(() => {
        if (reauthenticateId) return;
        let active = true;
        void request<{ connections: Saved[] }>('redmine').then(
            (data) => {
                if (active) setSaved(data.connections);
            },
            () => {
                if (active) setSaved(null);
            },
        );
        return () => {
            active = false;
        };
    }, [reauthenticateId, listVersion, refreshKey]);

    function reloadSaved() {
        setSaved(undefined);
        setListVersion((v) => v + 1);
    }

    function open(id: number) {
        if (!Number.isSafeInteger(id) || id <= 0) return;
        if (password.current) password.current.value = '';
        void perform(async () => {
            const [source, scan] = await Promise.all([
                request<Discovery>(`redmine/${id}/discovery`),
                request<Scan>(`redmine/${id}/status`),
            ]);
            connected(source, scan);
        });
    }

    function connect(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!password.current || !protocol || (http && !acknowledged)) return;
        const form = new FormData(event.currentTarget);
        const installation = Number(form.get('installation'));
        if (!scopes.some((x) => x.installation === installation)) return;
        const relink = form.get('relink');
        const existing = typeof relink === 'string' ? relink.trim() : '';
        const renew = reauthenticateId ?? (existing ? Number(existing) : undefined);
        if (renew !== undefined && (!Number.isSafeInteger(renew) || renew <= 0)) return;
        // Never put credentials in React state, Inertia props or storage.
        const secret = password.current.value;
        password.current.value = '';
        if (!secret) return;
        void perform(async () => {
            const source = await request<Discovery>('redmine/connections', {
                installation,
                reauthenticate_id: renew,
                base_url: url.trim(),
                auth_type: basic ? 'basic' : 'api_key',
                username: basic ? form.get('username') : undefined,
                password: secret,
                acknowledge_http: http && acknowledged,
                custom_ca_pem: http ? undefined : form.get('ca') || undefined,
            });
            if (renew && source.connection_id !== renew) throw new Error('Unexpected connection');
            const status = renew ? await request<Scan>(`redmine/${renew}/status`) : undefined;
            connected(source, status);
        });
    }

    return (
        <>
            {!reauthenticateId && (
                <div className={panel}>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-2">
                            <h3 className="font-medium text-[var(--text-primary)]">{t('redmine.connections.title')}</h3>
                            {Array.isArray(saved) && <Badge variant="default">{saved.length}</Badge>}
                        </div>
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={reloadSaved}
                            disabled={saved === undefined}
                        >
                            <RefreshCw className={`mr-1.5 size-3.5 ${saved === undefined ? 'animate-spin' : ''}`} />
                            {t('syncWizard.refresh')}
                        </Button>
                    </div>
                    {saved === undefined && (
                        <p role="status" className={muted}>
                            {t('redmine.connections.loading')}
                        </p>
                    )}
                    {saved === null && (
                        <div
                            role="alert"
                            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                        >
                            <span>{t('redmine.listFailed')}</span>
                            <Button type="button" size="sm" variant="outline" onClick={reloadSaved}>
                                {t('redmine.connections.retry')}
                            </Button>
                        </div>
                    )}
                    {Array.isArray(saved) && saved.length === 0 && (
                        <p className="rounded-md border border-dashed border-[var(--border-default)] bg-[var(--bg-elevated)] px-4 py-6 text-center text-xs text-[var(--text-muted)]">
                            {t('redmine.connections.empty')}
                        </p>
                    )}
                    {Array.isArray(saved) && saved.length > 0 && (
                        <div className="overflow-x-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)]">
                            <table className="w-full text-left text-sm" data-testid="redmine-connections-table">
                                <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-3 py-2 font-medium">{t('redmine.connections.columns.id')}</th>
                                        <th className="px-3 py-2 font-medium">
                                            {t('redmine.connections.columns.host')}
                                        </th>
                                        <th className="px-3 py-2 font-medium">
                                            {t('redmine.connections.columns.status')}
                                        </th>
                                        <th className="px-3 py-2 font-medium">
                                            {t('redmine.connections.columns.scope')}
                                        </th>
                                        <th className="px-3 py-2 text-right font-medium">
                                            {t('redmine.connections.columns.action')}
                                        </th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {saved.map((conn) => {
                                        const isHttp = conn.base_url?.startsWith('http://') ?? false;
                                        const approvedProjects = conn.approved_projects ?? 0;
                                        const stagedIssues = conn.staged_issues ?? 0;
                                        return (
                                            <tr
                                                key={conn.id}
                                                onClick={() => open(conn.id)}
                                                className="cursor-pointer transition-colors hover:bg-[var(--bg-hover)]/50"
                                            >
                                                <td className="whitespace-nowrap px-3 py-2.5 font-mono text-xs font-medium text-[var(--text-muted)]">
                                                    #{conn.id}
                                                </td>
                                                <td className="px-3 py-2.5">
                                                    <div className="flex flex-wrap items-center gap-1.5">
                                                        <Globe className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                                                        <span className="font-mono text-xs break-all text-[var(--text-primary)]">
                                                            {conn.base_url || '—'}
                                                        </span>
                                                        {isHttp && (
                                                            <Badge
                                                                variant="warning"
                                                                className="px-1.5 py-0 text-[10px]"
                                                            >
                                                                HTTP
                                                            </Badge>
                                                        )}
                                                    </div>
                                                </td>
                                                <td className="whitespace-nowrap px-3 py-2.5">
                                                    <div className="flex flex-wrap items-center gap-1.5">
                                                        <Badge variant={connectionStateVariant(conn.state)}>
                                                            {t(`redmine.state.${conn.state}`)}
                                                        </Badge>
                                                        <span className="text-xs text-[var(--text-muted)]">
                                                            {conn.scheduled
                                                                ? t('redmine.connections.modeAuto')
                                                                : t('redmine.connections.modeManual')}
                                                        </span>
                                                    </div>
                                                </td>
                                                <td className="whitespace-nowrap px-3 py-2.5 text-xs text-[var(--text-secondary)]">
                                                    {approvedProjects > 0 ? (
                                                        t('redmine.connections.scopeSummary', {
                                                            projects: approvedProjects,
                                                            issues: stagedIssues,
                                                        })
                                                    ) : (
                                                        <span className="text-[var(--text-muted)]">
                                                            {t('redmine.connections.unapproved')}
                                                        </span>
                                                    )}
                                                </td>
                                                <td className="whitespace-nowrap px-3 py-2.5 text-right">
                                                    <div className="inline-flex items-center justify-end gap-1">
                                                        {onEdit && (
                                                            <Button
                                                                type="button"
                                                                size="sm"
                                                                variant="ghost"
                                                                data-testid={`redmine-edit-${conn.id}`}
                                                                onClick={(event) => {
                                                                    event.stopPropagation();
                                                                    onEdit(conn);
                                                                }}
                                                            >
                                                                <Pencil className="size-3.5" />
                                                                <span>{t('redmine.connections.editAction')}</span>
                                                            </Button>
                                                        )}
                                                        {onDelete && (
                                                            <Button
                                                                type="button"
                                                                size="sm"
                                                                variant="ghost"
                                                                className="text-[var(--danger-fg)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger-fg)]"
                                                                aria-label={t('redmine.connections.deleteAction')}
                                                                title={t('redmine.connections.deleteAction')}
                                                                data-testid={`redmine-delete-${conn.id}`}
                                                                onClick={(event) => {
                                                                    event.stopPropagation();
                                                                    onDelete({ id: conn.id, base_url: conn.base_url });
                                                                }}
                                                            >
                                                                <Trash2 className="size-3.5" />
                                                            </Button>
                                                        )}
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            data-testid={`redmine-open-${conn.id}`}
                                                            onClick={(event) => {
                                                                event.stopPropagation();
                                                                open(conn.id);
                                                            }}
                                                        >
                                                            {t('redmine.connections.openAction')}
                                                            <ArrowRight className="ml-1 size-3.5" />
                                                        </Button>
                                                    </div>
                                                </td>
                                            </tr>
                                        );
                                    })}
                                </tbody>
                            </table>
                        </div>
                    )}
                </div>
            )}
            <form className={panel} method="post" autoComplete="off" onSubmit={connect}>
                {reauthenticateId ? (
                    <p className="text-sm">{t('redmine.renewHint')}</p>
                ) : (
                    <h3 className="font-medium">{t('redmine.new')}</h3>
                )}
                <div className="grid gap-3 text-sm sm:grid-cols-2">
                    <div className="space-y-1.5">
                        <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                            {t('redmine.installation')}
                        </span>
                        <Select
                            name="installation"
                            required
                            value={installationId}
                            onValueChange={(val) => {
                                setInstallationId(val);
                                if (password.current) password.current.value = '';
                            }}
                        >
                            <SelectTrigger className="w-full">
                                <SelectValue placeholder={t('redmine.selectScope')} />
                            </SelectTrigger>
                            <SelectContent>
                                {scopes.map((scope) => (
                                    <SelectItem key={scope.installation} value={String(scope.installation)}>
                                        #{scope.installation} ·{' '}
                                        {scope.project_id
                                            ? t('redmine.scopeProject', { id: scope.project_id })
                                            : t('redmine.scopeOrganization')}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                    <label className="space-y-1.5">
                        <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                            {t('redmine.url')}
                        </span>
                        <Input
                            data-testid="redmine-url"
                            required
                            type="url"
                            maxLength={2048}
                            placeholder="https://redmine.example.org"
                            autoComplete="off"
                            value={url}
                            onChange={(event) => {
                                if (password.current) password.current.value = '';
                                setUrl(event.target.value);
                                setAcknowledged(false);
                            }}
                        />
                    </label>
                    <div className="space-y-1.5">
                        <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                            {t('redmine.auth')}
                        </span>
                        <Select
                            value={basic ? 'basic' : 'api_key'}
                            onValueChange={(val) => {
                                setBasic(val === 'basic');
                                setAcknowledged(false);
                            }}
                        >
                            <SelectTrigger className="w-full" data-testid="redmine-auth">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="api_key">{t('redmine.apiKey')}</SelectItem>
                                <SelectItem value="basic">{t('redmine.basic')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </div>
                    {basic && (
                        <label className="space-y-1.5">
                            <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                {t('redmine.username')}
                            </span>
                            <Input
                                key={url}
                                name="username"
                                data-testid="redmine-username"
                                required
                                maxLength={256}
                                autoComplete="off"
                            />
                        </label>
                    )}
                    <label className="space-y-1.5">
                        <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                            {basic ? t('redmine.password') : t('redmine.apiKey')}
                        </span>
                        <Input
                            key={url + String(basic)}
                            ref={password}
                            data-testid="redmine-password"
                            type="password"
                            maxLength={1024}
                            required
                            autoComplete="off"
                        />
                    </label>
                </div>
                {url && !protocol && (
                    <p role="alert" className="text-sm text-red-600">
                        {t('redmine.badUrl')}
                    </p>
                )}
                {http ? (
                    <div className="space-y-2 rounded-md bg-amber-500/10 p-3 text-sm">
                        <p role="alert">{t('redmine.plaintext')}</p>
                        <label className="flex items-start gap-2">
                            <input
                                type="checkbox"
                                className="mt-1"
                                required
                                data-testid="redmine-http"
                                checked={acknowledged}
                                onChange={(event) => setAcknowledged(event.target.checked)}
                            />
                            {t('redmine.ack')}
                        </label>
                    </div>
                ) : (
                    <details>
                        <summary className="cursor-pointer text-sm">{t('redmine.ca')}</summary>
                        <textarea
                            key={url}
                            className={control + ' mt-2 font-mono'}
                            data-testid="redmine-ca"
                            rows={4}
                            maxLength={65536}
                            name="ca"
                            autoComplete="off"
                            aria-label={t('redmine.ca')}
                            spellCheck={false}
                        />
                    </details>
                )}
                {!reauthenticateId && (
                    <details>
                        <summary className="cursor-pointer text-sm">{t('redmine.relinkTitle')}</summary>
                        <label className="mt-2 block max-w-md space-y-1.5">
                            <span className="block text-xs text-[var(--text-muted)]">{t('redmine.relink')}</span>
                            <Input name="relink" inputMode="numeric" pattern="[1-9][0-9]*" />
                        </label>
                    </details>
                )}
                <p className={muted}>{t('redmine.disclose')}</p>
                <Button type="submit" data-testid="redmine-connect" disabled={!protocol || (http && !acknowledged)}>
                    {reauthenticateId ? t('redmine.renew') : t('redmine.connect')}
                </Button>
            </form>
        </>
    );
}

function ProjectScope({
    projects,
    approve,
    initialIds = [],
    initialScheduled = false,
    editing = false,
    onCancel,
    onReloadProjects,
    reloadingProjects = false,
}: {
    projects: RedmineProject[];
    approve: (ids: number[], scheduled: boolean) => void;
    initialIds?: number[];
    initialScheduled?: boolean;
    editing?: boolean;
    onCancel?: () => void;
    onReloadProjects?: () => void;
    reloadingProjects?: boolean;
}) {
    const { t } = useTranslation();
    const [ids, setSelection] = useState<number[]>(initialIds);
    const [scheduled, setScheduled] = useState(initialScheduled);
    const [query, setQuery] = useState('');
    const parents = new Set(projects.map((project) => project.parent_id));
    const selectedIds = new Set(ids);

    const filtered = useMemo(() => {
        const q = query.trim().toLowerCase();
        if (!q) return projects;
        return projects.filter((p) => p.name.toLowerCase().includes(q) || String(p.id).includes(q.replace(/^#/, '')));
    }, [projects, query]);

    function setIds(next: number[]) {
        setSelection(next);
        if (!editing || next.length === 0) setScheduled(false);
    }

    if (!projects.length) return <p role="status">{t('redmine.noProjects')}</p>;
    return (
        <div className={panel}>
            <div className="flex flex-wrap items-start justify-between gap-2">
                <div className="min-w-0">
                    <h3 className="font-medium text-[var(--text-primary)]">
                        {editing ? t('redmine.connections.editProjectsTitle') : t('redmine.scope')}
                    </h3>
                    <p className={muted}>
                        {editing ? t('redmine.connections.editProjectsHint') : t('redmine.scopeHint')}
                    </p>
                </div>
                <div className="flex shrink-0 items-center gap-2">
                    <span className="text-xs text-[var(--text-muted)]">
                        {query.trim()
                            ? `${filtered.length} / ${projects.length}`
                            : t('redmine.projectCount', { count: projects.length })}
                    </span>
                    {onReloadProjects && (
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={reloadingProjects}
                            onClick={onReloadProjects}
                            data-testid="redmine-reload-projects"
                        >
                            <RefreshCw className={`size-3.5 ${reloadingProjects ? 'animate-spin' : ''}`} />
                            <span>{t('redmine.connections.refreshRedmineProjects')}</span>
                        </Button>
                    )}
                </div>
            </div>
            <div className="relative">
                <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                <Input
                    value={query}
                    onChange={(event) => setQuery(event.target.value)}
                    placeholder={t('redmine.searchProjectsPlaceholder')}
                    className="pr-9 pl-9 text-sm"
                    data-testid="redmine-project-search"
                />
                {query && (
                    <button
                        type="button"
                        onClick={() => setQuery('')}
                        aria-label={t('redmine.clearSearch')}
                        className="absolute top-1/2 right-2.5 -translate-y-1/2 rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    >
                        <X className="size-3.5" />
                    </button>
                )}
            </div>
            <div className="max-h-72 divide-y divide-[var(--border-default)] overflow-y-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3">
                {filtered.length === 0 ? (
                    <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                        {t('redmine.noMatchingProjects')}
                    </p>
                ) : (
                    filtered.map(({ id, name, parent_id }) => (
                        <div key={id} className="flex flex-wrap items-center justify-between gap-2 py-2">
                            <label className="flex min-w-0 items-start gap-2 text-sm">
                                <input
                                    data-testid={'redmine-project-' + id}
                                    type="checkbox"
                                    className="mt-1"
                                    checked={selectedIds.has(id)}
                                    onChange={(event) =>
                                        setIds(
                                            event.target.checked
                                                ? [...ids, id]
                                                : ids.filter((selected) => selected !== id),
                                        )
                                    }
                                />
                                <span className="min-w-0 break-words">
                                    <bdi>{name}</bdi> · #{id}
                                    {parent_id !== null && (
                                        <span className={muted}>
                                            {' '}
                                            · {t('redmine.parent')} #{parent_id}
                                        </span>
                                    )}
                                </span>
                            </label>
                            {parents.has(id) && (
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    data-testid={'redmine-tree-' + id}
                                    onClick={() => setIds(addProjectTree(projects, ids, id))}
                                >
                                    {t('redmine.tree')} #{id}
                                </Button>
                            )}
                        </div>
                    ))
                )}
            </div>
            <p data-testid="redmine-preview" className="text-sm" aria-live="polite">
                <strong>
                    {t('redmine.selected')} ({ids.length}/100):{' '}
                </strong>
                {ids.map((id) => '#' + id).join(', ') || '—'}
            </p>
            {ids.length > 100 && (
                <p className="text-sm text-red-600" role="alert">
                    {t('redmine.limit')}
                </p>
            )}
            <label className="flex items-start gap-2 text-sm">
                <input
                    type="checkbox"
                    className="mt-1"
                    data-testid="redmine-scheduled"
                    disabled={!ids.length || ids.length > 100}
                    checked={scheduled}
                    onChange={(event) => setScheduled(event.target.checked)}
                />
                {t('redmine.scheduled')}
            </label>
            <div className="flex flex-wrap gap-2">
                <Button
                    type="button"
                    data-testid="redmine-approve"
                    disabled={!ids.length || ids.length > 100}
                    onClick={() => approve(ids, scheduled)}
                >
                    {editing ? t('redmine.connections.saveProjects') : t('redmine.approve')}
                </Button>
                {editing && onCancel && (
                    <Button type="button" variant="outline" onClick={onCancel}>
                        {t('redmine.cancel')}
                    </Button>
                )}
                <Button type="button" variant="outline" disabled={!ids.length} onClick={() => setIds([])}>
                    {t('redmine.clear')}
                </Button>
            </div>
        </div>
    );
}

function formatScanTimestamp(iso: string | null): string {
    if (!iso) return '—';
    const parsed = Date.parse(iso);
    if (Number.isNaN(parsed)) return iso;
    return new Date(parsed).toLocaleString();
}

function ScanStatus({
    scan,
    projects,
    command,
    schedule,
    onEditProjects,
    togglingProjectId,
    onToggleProject,
    onRequestRemoveProject,
}: {
    scan: Scan;
    projects: RedmineProject[];
    command: (action: 'scan' | 'pause') => void;
    schedule: () => void;
    onEditProjects?: () => void;
    togglingProjectId?: number | null;
    onToggleProject?: (projectId: number, enabled: boolean, label: string) => void;
    onRequestRemoveProject?: (target: RemoveProjectTarget) => void;
}) {
    const { t } = useTranslation();
    const [filterQuery, setFilterQuery] = useState('');
    const active = scan.state === 'running' || scan.state === 'queued';
    const resume = scan.state === 'paused' || scan.state === 'failed';
    const projectNameById = useMemo(() => new Map(projects.map((p) => [p.id, p.name])), [projects]);
    const disabledSet = useMemo(() => new Set(scan.disabled_project_ids ?? []), [scan.disabled_project_ids]);

    const rows = useMemo(() => {
        const orderedIds: number[] = [];
        const seen = new Set<number>();
        for (const id of scan.project_ids) {
            if (!seen.has(id)) {
                seen.add(id);
                orderedIds.push(id);
            }
        }
        for (const stream of scan.streams) {
            if (!seen.has(stream.project_id)) {
                seen.add(stream.project_id);
                orderedIds.push(stream.project_id);
            }
        }

        const statsByProject = new Map<number, { issues: number; details: number; watermark: string | null }>();
        for (const stream of scan.streams) {
            const entry = statsByProject.get(stream.project_id) ?? {
                issues: 0,
                details: 0,
                watermark: null,
            };
            if (stream.resource === 'issues') {
                entry.issues = stream.entities;
            } else if (stream.resource === 'issue_details') {
                entry.details = stream.entities;
            }
            if (stream.watermark && (!entry.watermark || stream.watermark > entry.watermark)) {
                entry.watermark = stream.watermark;
            }
            statsByProject.set(stream.project_id, entry);
        }

        return orderedIds.map((projectId) => {
            const stats = statsByProject.get(projectId);
            const issues = stats?.issues ?? 0;
            const details = stats?.details ?? 0;
            const watermark = stats?.watermark ?? null;
            const wasScanned = watermark !== null;
            const enabled = !disabledSet.has(projectId);
            const imported = scan.imported_by_project?.[String(projectId)] ?? 0;

            let statusKey: TranslationKey;
            let badgeVariant: 'success' | 'primary' | 'warning' | 'default';
            if (!enabled) {
                statusKey = 'redmine.scanTable.rowStatus.locked';
                badgeVariant = 'default';
            } else if (issues > 0 && details >= issues) {
                statusKey = 'redmine.scanTable.rowStatus.complete';
                badgeVariant = 'success';
            } else if (issues > 0 && details < issues) {
                statusKey = active ? 'redmine.scanTable.rowStatus.scanning' : 'redmine.scanTable.rowStatus.partial';
                badgeVariant = active ? 'primary' : 'warning';
            } else if (wasScanned) {
                statusKey = 'redmine.scanTable.rowStatus.empty';
                badgeVariant = 'default';
            } else if (active) {
                statusKey = 'redmine.scanTable.rowStatus.scanning';
                badgeVariant = 'primary';
            } else {
                statusKey = 'redmine.scanTable.rowStatus.pending';
                badgeVariant = 'default';
            }

            return {
                projectId,
                name: projectNameById.get(projectId) ?? null,
                enabled,
                imported,
                issues,
                details,
                wasScanned,
                watermark,
                percent: issues > 0 ? Math.min(100, Math.round((details / issues) * 100)) : 0,
                statusKey,
                badgeVariant,
            };
        });
    }, [scan.project_ids, scan.streams, scan.imported_by_project, disabledSet, active, projectNameById]);

    const normalizedFilter = filterQuery.trim().toLowerCase();
    const filteredRows = useMemo(() => {
        if (!normalizedFilter) return rows;
        const needle = normalizedFilter.startsWith('#') ? normalizedFilter.slice(1) : normalizedFilter;
        return rows.filter(
            (row) =>
                String(row.projectId).includes(needle) ||
                (row.name !== null && row.name.toLowerCase().includes(normalizedFilter)),
        );
    }, [rows, normalizedFilter]);

    const activeRows = rows.filter((row) => row.enabled);
    const activeCount = activeRows.length;
    const summaryRows = activeCount > 0 ? activeRows : rows;
    const totalIssues = summaryRows.reduce((sum, row) => sum + row.issues, 0);
    const totalDetails = summaryRows.reduce((sum, row) => sum + row.details, 0);
    const detailPercent = totalIssues > 0 ? Math.min(100, Math.round((totalDetails / totalIssues) * 100)) : 0;

    const footerIssues = filteredRows.reduce((sum, row) => sum + row.issues, 0);
    const footerDetails = filteredRows.reduce((sum, row) => sum + row.details, 0);
    const footerPercent = footerIssues > 0 ? Math.min(100, Math.round((footerDetails / footerIssues) * 100)) : 0;
    const controlsLocked = active || scan.state === 'denied';

    return (
        <div className={panel}>
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                    <h3 className="font-medium text-[var(--text-primary)]">{t('redmine.frozen')}</h3>
                    {activeCount < rows.length ? (
                        <Badge variant={activeCount > 0 ? 'primary' : 'default'}>
                            {t('redmine.scanTable.activeCountBadge', { active: activeCount, total: rows.length })}
                        </Badge>
                    ) : (
                        <Badge variant="default">{rows.length}</Badge>
                    )}
                    <span
                        role="status"
                        data-testid="redmine-status"
                        className="inline-flex flex-wrap items-center gap-1.5"
                    >
                        <Badge variant={connectionStateVariant(scan.state)} className="gap-1">
                            {active && <Loader2 className="size-3 animate-spin" />}
                            <span>{t(`redmine.state.${scan.state}`)}</span>
                        </Badge>
                        <span className="text-xs text-[var(--text-muted)]">
                            {scan.scheduled ? t('redmine.automatic') : t('redmine.manual')}
                        </span>
                    </span>
                    {(totalIssues > 0 || totalDetails > 0) && (
                        <span className="text-xs text-[var(--text-muted)]">
                            ·{' '}
                            {t('redmine.scanTable.totalsSummary', {
                                issues: totalIssues.toLocaleString(),
                                details: totalDetails.toLocaleString(),
                            })}
                        </span>
                    )}
                </div>
                <div className="flex flex-wrap items-center gap-2">
                    {!active && scan.state !== 'denied' && (
                        <Button
                            type="button"
                            size="sm"
                            disabled={activeCount === 0}
                            data-testid="redmine-scan"
                            onClick={() => command('scan')}
                        >
                            {resume ? t('syncWizard.resume') : t('redmine.scan')}
                        </Button>
                    )}
                    {!scan.scheduled && scan.state === 'complete' && scan.schedule_seal && activeCount > 0 && (
                        <Button
                            type="button"
                            size="sm"
                            data-testid="redmine-reschedule"
                            variant="outline"
                            onClick={schedule}
                        >
                            {t('redmine.approveScheduledScans')}
                        </Button>
                    )}
                    {scan.state !== 'denied' && (active || scan.scheduled) && (
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            data-testid="redmine-pause"
                            onClick={() => command('pause')}
                        >
                            {scan.scheduled ? t('redmine.pauseSchedule') : t('syncWizard.pause')}
                        </Button>
                    )}
                    {onEditProjects && (
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={controlsLocked}
                            data-testid="redmine-edit-projects"
                            onClick={onEditProjects}
                        >
                            <Pencil className="size-3.5" />
                            <span>{t('redmine.connections.editProjectsAction')}</span>
                        </Button>
                    )}
                </div>
            </div>
            {rows.length > 0 && activeCount === 0 && (
                <p className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-xs text-[var(--text-muted)]">
                    {t('redmine.scanTable.allLockedHint')}
                </p>
            )}
            {active && totalIssues > 0 && (
                <div className="space-y-1.5">
                    <div className="flex items-center justify-between text-xs text-[var(--text-muted)]">
                        <span>
                            {t('redmine.scanProgress', {
                                detailed: totalDetails,
                                total: totalIssues,
                                percent: detailPercent,
                            })}
                        </span>
                    </div>
                    <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                        <div
                            className="h-full rounded-full bg-[var(--accent-primary)] transition-all duration-300"
                            style={{ width: `${detailPercent}%` }}
                        />
                    </div>
                </div>
            )}
            {(scan.error || scan.state === 'denied' || scan.state === 'failed') &&
                (() => {
                    const knownScanErrors: Record<string, TranslationKey> = {
                        permission: 'redmine.permission',
                        unverified_ids: 'redmine.unverified',
                        retry_later: 'redmine.retry',
                        lease_expired: 'redmine.scanErrors.lease_expired',
                        transport: 'redmine.scanErrors.transport',
                        timeout: 'redmine.scanErrors.timeout',
                        unstable_inventory: 'redmine.scanErrors.unstable_inventory',
                        missing: 'redmine.scanErrors.missing',
                        redirect: 'redmine.scanErrors.redirect',
                        invalid_response: 'redmine.scanErrors.invalid_response',
                        source_limit: 'redmine.scanErrors.source_limit',
                        configuration: 'redmine.scanErrors.configuration',
                        destination: 'redmine.scanErrors.destination',
                    };
                    const messageKey: TranslationKey =
                        scan.state === 'denied'
                            ? 'redmine.permission'
                            : (scan.error && knownScanErrors[scan.error]) || 'redmine.interrupted';
                    return (
                        <div
                            role="alert"
                            className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                        >
                            <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                            <div className="min-w-0 space-y-0.5">
                                <p>{t(messageKey)}</p>
                                {scan.error && <p className="font-mono text-[11px] opacity-80">code: {scan.error}</p>}
                            </div>
                        </div>
                    );
                })()}
            {rows.length > 5 && (
                <div className="relative max-w-sm">
                    <Search className="pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                    <Input
                        value={filterQuery}
                        onChange={(event) => setFilterQuery(event.target.value)}
                        placeholder={t('redmine.scanTable.filterPlaceholder')}
                        className="h-8 pr-8 pl-8 text-xs"
                        data-testid="redmine-scan-filter"
                    />
                    {filterQuery && (
                        <button
                            type="button"
                            onClick={() => setFilterQuery('')}
                            aria-label={t('redmine.clearSearch')}
                            className="absolute top-1/2 right-2 -translate-y-1/2 rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                        >
                            <X className="size-3.5" />
                        </button>
                    )}
                </div>
            )}
            <div
                className="max-h-80 overflow-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)]"
                data-testid="redmine-preview"
            >
                <table className="w-full text-left text-sm" data-testid="redmine-streams">
                    <thead className="sticky top-0 z-10 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs uppercase text-[var(--text-muted)]">
                        <tr>
                            <th className="w-16 px-3 py-2 text-center font-medium">
                                {t('redmine.scanTable.columns.sync')}
                            </th>
                            <th className="px-3 py-2 font-medium">{t('redmine.scanTable.columns.project')}</th>
                            <th className="px-3 py-2 text-right font-medium">
                                {t('redmine.scanTable.columns.issues')}
                            </th>
                            <th className="px-3 py-2 font-medium">{t('redmine.scanTable.columns.details')}</th>
                            <th className="px-3 py-2 font-medium">{t('redmine.scanTable.columns.status')}</th>
                            <th className="px-3 py-2 text-right font-medium">
                                {t('redmine.scanTable.columns.lastSynced')}
                            </th>
                            <th className="w-12 px-2 py-2 text-right font-medium">
                                {t('redmine.scanTable.columns.actions')}
                            </th>
                        </tr>
                    </thead>
                    <tbody className="divide-y divide-[var(--border-subtle)]">
                        {filteredRows.map((row) => {
                            const displayName = row.name ?? `#${row.projectId}`;
                            const toggleLabel = row.enabled
                                ? t('redmine.scanTable.toggleDisableLabel', { name: displayName })
                                : t('redmine.scanTable.toggleEnableLabel', { name: displayName });
                            const showCounts = row.issues > 0 || row.wasScanned;
                            return (
                                <tr
                                    key={row.projectId}
                                    className={`transition-colors ${
                                        row.enabled
                                            ? 'hover:bg-[var(--bg-hover)]/40'
                                            : 'bg-[var(--bg-surface)]/45 opacity-65'
                                    }`}
                                >
                                    <td className="px-3 py-2.5 text-center align-middle">
                                        {onToggleProject && (
                                            <div
                                                className="inline-flex items-center justify-center"
                                                title={toggleLabel}
                                            >
                                                <Switch
                                                    checked={row.enabled}
                                                    disabled={controlsLocked || togglingProjectId === row.projectId}
                                                    aria-label={toggleLabel}
                                                    className="disabled:cursor-not-allowed disabled:opacity-50"
                                                    data-testid={`redmine-toggle-proj-${row.projectId}`}
                                                    onCheckedChange={(checked) =>
                                                        onToggleProject(row.projectId, checked, displayName)
                                                    }
                                                />
                                            </div>
                                        )}
                                    </td>
                                    <td className="px-3 py-2.5 align-middle text-xs">
                                        <div>
                                            <span className="font-medium text-[var(--text-primary)]">
                                                <bdi>{displayName}</bdi>
                                            </span>
                                            {row.name && (
                                                <span className="ml-1.5 font-mono text-[var(--text-muted)]">
                                                    #{row.projectId}
                                                </span>
                                            )}
                                        </div>
                                        {row.imported > 0 && (
                                            <p className="text-[11px] tabular-nums text-[var(--text-muted)]">
                                                {t('redmine.scanTable.importedNote', {
                                                    count: row.imported.toLocaleString(),
                                                })}
                                            </p>
                                        )}
                                    </td>
                                    <td className="whitespace-nowrap px-3 py-2.5 text-right align-middle text-xs tabular-nums text-[var(--text-primary)]">
                                        {showCounts ? (
                                            row.issues.toLocaleString()
                                        ) : (
                                            <span className="text-[var(--text-muted)]">—</span>
                                        )}
                                    </td>
                                    <td className="whitespace-nowrap px-3 py-2.5 align-middle text-xs">
                                        {row.issues > 0 ? (
                                            <div className="flex items-center gap-2">
                                                <div className="h-1.5 w-20 overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                                    <div
                                                        className={`h-full rounded-full transition-all duration-300 ${
                                                            row.details >= row.issues
                                                                ? 'bg-[var(--status-done-fg)]'
                                                                : 'bg-[var(--accent-primary)]'
                                                        }`}
                                                        style={{ width: `${row.percent}%` }}
                                                    />
                                                </div>
                                                <span className="tabular-nums text-[var(--text-secondary)]">
                                                    {row.details.toLocaleString()} / {row.issues.toLocaleString()}
                                                </span>
                                            </div>
                                        ) : (
                                            <span className="tabular-nums text-[var(--text-muted)]">
                                                {row.wasScanned ? row.details.toLocaleString() : '—'}
                                            </span>
                                        )}
                                    </td>
                                    <td className="whitespace-nowrap px-3 py-2.5 align-middle">
                                        <Badge variant={row.badgeVariant} className="gap-1">
                                            {!row.enabled && <Lock className="size-3" />}
                                            <span>{t(row.statusKey)}</span>
                                        </Badge>
                                    </td>
                                    <td
                                        className="whitespace-nowrap px-3 py-2.5 text-right align-middle text-xs tabular-nums text-[var(--text-muted)]"
                                        title={row.watermark ?? undefined}
                                    >
                                        {formatScanTimestamp(row.watermark)}
                                    </td>
                                    <td className="whitespace-nowrap px-2 py-2.5 text-right align-middle">
                                        {onRequestRemoveProject && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                disabled={controlsLocked || togglingProjectId === row.projectId}
                                                className="h-7 px-1.5 text-[var(--text-muted)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger-fg)]"
                                                title={t('redmine.scanTable.removeAction', { name: displayName })}
                                                aria-label={t('redmine.scanTable.removeAction', { name: displayName })}
                                                data-testid={`redmine-remove-proj-${row.projectId}`}
                                                onClick={() =>
                                                    onRequestRemoveProject({
                                                        projectId: row.projectId,
                                                        name: displayName,
                                                        issues: row.issues,
                                                        details: row.details,
                                                        imported: row.imported,
                                                    })
                                                }
                                            >
                                                <Trash2 className="size-3.5" />
                                            </Button>
                                        )}
                                    </td>
                                </tr>
                            );
                        })}
                        {rows.length === 0 && (
                            <tr>
                                <td className="px-3 py-6 text-center text-xs text-[var(--text-muted)]" colSpan={7}>
                                    {t('redmine.noCheckpoints')}
                                </td>
                            </tr>
                        )}
                        {rows.length > 0 && filteredRows.length === 0 && (
                            <tr>
                                <td className="px-3 py-6 text-center text-xs text-[var(--text-muted)]" colSpan={7}>
                                    {t('redmine.noMatchingProjects')}
                                </td>
                            </tr>
                        )}
                    </tbody>
                    {filteredRows.length > 1 && (
                        <tfoot className="sticky bottom-0 border-t border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs font-medium text-[var(--text-primary)]">
                            <tr>
                                <td className="px-3 py-2" />
                                <td className="px-3 py-2">
                                    {t('redmine.scanTable.totalRow', { count: filteredRows.length })}
                                </td>
                                <td className="whitespace-nowrap px-3 py-2 text-right tabular-nums">
                                    {footerIssues.toLocaleString()}
                                </td>
                                <td className="whitespace-nowrap px-3 py-2">
                                    {footerIssues > 0 ? (
                                        <div className="flex items-center gap-2">
                                            <div className="h-1.5 w-20 overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                                <div
                                                    className={`h-full rounded-full ${
                                                        footerDetails >= footerIssues
                                                            ? 'bg-[var(--status-done-fg)]'
                                                            : 'bg-[var(--accent-primary)]'
                                                    }`}
                                                    style={{ width: `${footerPercent}%` }}
                                                />
                                            </div>
                                            <span className="tabular-nums text-[var(--text-secondary)]">
                                                {footerDetails.toLocaleString()} / {footerIssues.toLocaleString()}
                                            </span>
                                        </div>
                                    ) : (
                                        <span className="text-[var(--text-muted)]">—</span>
                                    )}
                                </td>
                                <td className="px-3 py-2" colSpan={3} />
                            </tr>
                        </tfoot>
                    )}
                </table>
            </div>
        </div>
    );
}

function EditConnectionDialog({
    target,
    onClose,
    onSaved,
}: {
    target: EditTarget | null;
    onClose: () => void;
    onSaved: (discovery: Discovery) => void;
}) {
    const { t } = useTranslation();
    const initialAuth = target?.auth_type ?? 'api_key';
    const [authType, setAuthType] = useState<'api_key' | 'basic'>(initialAuth);
    const [username, setUsername] = useState(target?.username ?? '');
    const [acknowledgeHttp, setAcknowledgeHttp] = useState(target?.acknowledge_http ?? false);
    const [clearCustomCa, setClearCustomCa] = useState(false);
    const [saving, setSaving] = useState(false);
    const [dialogError, setDialogError] = useState('');
    const passwordRef = useRef<HTMLInputElement>(null);
    const caRef = useRef<HTMLTextAreaElement>(null);

    useEffect(() => {
        if (!target) return;
        setAuthType(target.auth_type ?? 'api_key');
        setUsername(target.username ?? '');
        setAcknowledgeHttp(target.acknowledge_http ?? false);
        setClearCustomCa(false);
        setDialogError('');
        if (passwordRef.current) passwordRef.current.value = '';
        if (caRef.current) caRef.current.value = '';
    }, [target]);

    const isHttp = target?.base_url?.startsWith('http://') ?? false;
    const authChanged = target ? authType !== (target.auth_type ?? 'api_key') : false;

    async function handleSubmit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!target || saving) return;
        if (isHttp && !acknowledgeHttp) return;
        const secret = passwordRef.current?.value ?? '';
        if (passwordRef.current) passwordRef.current.value = '';
        if (authChanged && !secret) {
            setDialogError(t('redmine.connections.newSecretRequiredPlaceholder'));
            return;
        }
        const customCa = isHttp || clearCustomCa ? undefined : caRef.current?.value.trim() || undefined;
        setSaving(true);
        setDialogError('');
        try {
            const updated = await request<Discovery>(
                `redmine/${target.id}`,
                {
                    auth_type: authType,
                    username: authType === 'basic' ? username.trim() : undefined,
                    password: secret || undefined,
                    custom_ca_pem: customCa,
                    clear_custom_ca: clearCustomCa,
                    acknowledge_http: isHttp ? acknowledgeHttp : false,
                },
                'PATCH',
            );
            onSaved(updated);
            onClose();
        } catch (code) {
            const messages: Record<number, string> = {
                401: t('redmine.forbidden'),
                403: t('redmine.forbidden'),
                404: t('redmine.forbidden'),
                409: t('redmine.stale'),
                422: t('redmine.invalid'),
                502: t('redmine.unreachable'),
                503: t('redmine.unavailable'),
            };
            setDialogError((typeof code === 'number' && messages[code]) || t('redmine.failure'));
        } finally {
            setSaving(false);
        }
    }

    return (
        <Dialog
            open={target !== null}
            onOpenChange={(open) => {
                if (!open && !saving) {
                    if (passwordRef.current) passwordRef.current.value = '';
                    onClose();
                }
            }}
        >
            <DialogContent className="max-w-lg" data-testid="redmine-edit-dialog">
                <DialogHeader>
                    <DialogTitle>{t('redmine.connections.editTitle', { id: target?.id ?? '' })}</DialogTitle>
                    <DialogDescription>{t('redmine.connections.editDescription')}</DialogDescription>
                </DialogHeader>
                <form className="space-y-4" autoComplete="off" onSubmit={(e) => void handleSubmit(e)}>
                    {dialogError && (
                        <p
                            role="alert"
                            className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                        >
                            <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                            <span>{dialogError}</span>
                        </p>
                    )}
                    <div className="space-y-1.5">
                        <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                            {t('redmine.url')}
                        </span>
                        <Input
                            readOnly
                            value={target?.base_url ?? '—'}
                            className="bg-[var(--bg-subtle)] font-mono text-xs text-[var(--text-muted)]"
                        />
                        <p className="text-[11px] leading-snug text-[var(--text-muted)]">
                            {t('redmine.connections.urlLockedHint')}
                        </p>
                    </div>
                    <div className="grid gap-3 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                {t('redmine.auth')}
                            </span>
                            <Select
                                value={authType}
                                onValueChange={(val) => {
                                    setAuthType(val as 'api_key' | 'basic');
                                    setDialogError('');
                                }}
                            >
                                <SelectTrigger className="w-full" data-testid="redmine-edit-auth">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent className="z-[60]">
                                    <SelectItem value="api_key">{t('redmine.apiKey')}</SelectItem>
                                    <SelectItem value="basic">{t('redmine.basic')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        {authType === 'basic' && (
                            <label className="space-y-1.5">
                                <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    {t('redmine.username')}
                                </span>
                                <Input
                                    required
                                    maxLength={256}
                                    autoComplete="off"
                                    value={username}
                                    onChange={(e) => setUsername(e.target.value)}
                                />
                            </label>
                        )}
                    </div>
                    <label className="block space-y-1.5">
                        <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                            {authType === 'basic' ? t('redmine.password') : t('redmine.apiKey')}
                        </span>
                        <Input
                            ref={passwordRef}
                            data-testid="redmine-edit-password"
                            type="password"
                            maxLength={1024}
                            required={authChanged}
                            autoComplete="new-password"
                            placeholder={
                                authChanged
                                    ? t('redmine.connections.newSecretRequiredPlaceholder')
                                    : t('redmine.connections.keepSecretPlaceholder')
                            }
                        />
                    </label>
                    {isHttp ? (
                        <div className="space-y-2 rounded-md bg-amber-500/10 p-3 text-xs">
                            <p>{t('redmine.plaintext')}</p>
                            <label className="flex items-start gap-2">
                                <input
                                    type="checkbox"
                                    className="mt-0.5"
                                    required
                                    checked={acknowledgeHttp}
                                    onChange={(e) => setAcknowledgeHttp(e.target.checked)}
                                />
                                <span>{t('redmine.ack')}</span>
                            </label>
                        </div>
                    ) : (
                        <div className="space-y-2">
                            {target?.has_custom_ca && (
                                <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs">
                                    <Badge variant="outline">{t('redmine.connections.savedCaBadge')}</Badge>
                                    <label className="flex items-center gap-1.5 text-[var(--text-secondary)]">
                                        <input
                                            type="checkbox"
                                            checked={clearCustomCa}
                                            onChange={(e) => setClearCustomCa(e.target.checked)}
                                        />
                                        <span>{t('redmine.connections.clearCaLabel')}</span>
                                    </label>
                                </div>
                            )}
                            {!clearCustomCa && (
                                <details>
                                    <summary className="cursor-pointer text-xs text-[var(--text-secondary)]">
                                        {target?.has_custom_ca
                                            ? t('redmine.connections.replaceCaSummary')
                                            : t('redmine.ca')}
                                    </summary>
                                    <textarea
                                        ref={caRef}
                                        className={control + ' mt-2 font-mono text-xs'}
                                        rows={4}
                                        maxLength={65536}
                                        autoComplete="off"
                                        spellCheck={false}
                                    />
                                </details>
                            )}
                        </div>
                    )}
                    <div className="flex justify-end gap-2 pt-2">
                        <Button type="button" variant="outline" disabled={saving} onClick={onClose}>
                            {t('redmine.cancel')}
                        </Button>
                        <Button
                            type="submit"
                            data-testid="redmine-edit-submit"
                            disabled={saving || (isHttp && !acknowledgeHttp)}
                        >
                            {saving && <Loader2 className="mr-1.5 size-3.5 animate-spin" />}
                            {saving ? t('redmine.connections.savingChanges') : t('redmine.connections.saveChanges')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

function DeleteConnectionDialog({
    target,
    onClose,
    onDeleted,
}: {
    target: { id: number; base_url?: string | null } | null;
    onClose: () => void;
    onDeleted: (id: number) => void;
}) {
    const { t } = useTranslation();
    const [deleting, setDeleting] = useState(false);
    const [dialogError, setDialogError] = useState('');

    useEffect(() => {
        if (target) setDialogError('');
    }, [target]);

    async function handleDelete() {
        if (!target || deleting) return;
        setDeleting(true);
        setDialogError('');
        try {
            await request<{ deleted: boolean; id: number }>(`redmine/${target.id}`, undefined, 'DELETE');
            onDeleted(target.id);
            onClose();
        } catch (code) {
            setDialogError(
                code === 409
                    ? t('redmine.connections.deleteBusyError')
                    : code === 403 || code === 404
                      ? t('redmine.forbidden')
                      : t('redmine.failure'),
            );
        } finally {
            setDeleting(false);
        }
    }

    return (
        <Dialog
            open={target !== null}
            onOpenChange={(open) => {
                if (!open && !deleting) onClose();
            }}
        >
            <DialogContent className="max-w-md" data-testid="redmine-delete-dialog">
                <DialogHeader>
                    <DialogTitle>{t('redmine.connections.deleteTitle', { id: target?.id ?? '' })}</DialogTitle>
                    <DialogDescription>{t('redmine.connections.deleteDescription')}</DialogDescription>
                </DialogHeader>
                <div className="space-y-4">
                    {target?.base_url && (
                        <div className="flex items-center gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 font-mono text-xs break-all text-[var(--text-primary)]">
                            <Globe className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                            <span>{target.base_url}</span>
                        </div>
                    )}
                    {dialogError && (
                        <p
                            role="alert"
                            className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                        >
                            <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                            <span>{dialogError}</span>
                        </p>
                    )}
                    <div className="flex justify-end gap-2 pt-2">
                        <Button type="button" variant="outline" disabled={deleting} onClick={onClose}>
                            {t('redmine.cancel')}
                        </Button>
                        <Button
                            type="button"
                            variant="destructive"
                            data-testid="redmine-delete-confirm"
                            disabled={deleting}
                            onClick={() => void handleDelete()}
                        >
                            {deleting && <Loader2 className="mr-1.5 size-3.5 animate-spin" />}
                            {deleting ? t('redmine.connections.deleting') : t('redmine.connections.deleteConfirm')}
                        </Button>
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}

function RemoveProjectDialog({
    connectionId,
    target,
    onClose,
    onRemoved,
}: {
    connectionId: number | null;
    target: RemoveProjectTarget | null;
    onClose: () => void;
    onRemoved: (updated: Scan, name: string, purgedIssues: number) => void;
}) {
    const { t } = useTranslation();
    const [purgeImported, setPurgeImported] = useState(false);
    const [removing, setRemoving] = useState(false);
    const [dialogError, setDialogError] = useState('');

    useEffect(() => {
        if (target) {
            setPurgeImported(false);
            setDialogError('');
        }
    }, [target]);

    async function handleRemove() {
        if (!connectionId || !target || removing) return;
        setRemoving(true);
        setDialogError('');
        try {
            const query = purgeImported ? '?purge_imported=true' : '';
            const updated = await request<Scan & { purged_issues?: number }>(
                `redmine/${connectionId}/projects/${target.projectId}${query}`,
                undefined,
                'DELETE',
            );
            onRemoved(updated, target.name, updated.purged_issues ?? 0);
            onClose();
        } catch (code) {
            setDialogError(
                code === 409
                    ? t('redmine.connections.deleteBusyError')
                    : code === 403
                      ? t('redmine.scanTable.removeDialog.forbiddenError')
                      : t('redmine.failure'),
            );
        } finally {
            setRemoving(false);
        }
    }

    const displayName = target ? target.name : '';
    const importedCount = target?.imported ?? 0;

    return (
        <Dialog
            open={target !== null}
            onOpenChange={(open) => {
                if (!open && !removing) onClose();
            }}
        >
            <DialogContent className="max-w-md" data-testid="redmine-remove-project-dialog">
                <DialogHeader>
                    <DialogTitle>{t('redmine.scanTable.removeDialog.title', { name: displayName })}</DialogTitle>
                    <DialogDescription>
                        {t('redmine.scanTable.removeDialog.description', {
                            issues: (target?.issues ?? 0).toLocaleString(),
                            details: (target?.details ?? 0).toLocaleString(),
                        })}
                    </DialogDescription>
                </DialogHeader>
                <div className="space-y-3 text-xs">
                    {importedCount > 0 ? (
                        <>
                            <p className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-secondary)]">
                                {t('redmine.scanTable.removeDialog.keepImportedNote', {
                                    count: importedCount.toLocaleString(),
                                })}
                            </p>
                            <label className="flex cursor-pointer items-start gap-2.5 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)]/50 px-3 py-2.5 text-[var(--danger-fg)]">
                                <input
                                    type="checkbox"
                                    className="mt-0.5 size-3.5 shrink-0 accent-[var(--danger-fg)]"
                                    checked={purgeImported}
                                    disabled={removing}
                                    data-testid="redmine-remove-project-purge"
                                    onChange={(event) => setPurgeImported(event.target.checked)}
                                />
                                <span className="space-y-1">
                                    <span className="block font-medium">
                                        {t('redmine.scanTable.removeDialog.purgeCheckbox', {
                                            count: importedCount.toLocaleString(),
                                        })}
                                    </span>
                                    <span className="block text-[11px] opacity-90">
                                        {t('redmine.scanTable.removeDialog.purgeWarning')}
                                    </span>
                                </span>
                            </label>
                        </>
                    ) : (
                        <p className="text-[var(--text-muted)]">{t('redmine.scanTable.removeDialog.noImportedNote')}</p>
                    )}
                    {dialogError && (
                        <p
                            role="alert"
                            className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                        >
                            <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                            <span>{dialogError}</span>
                        </p>
                    )}
                    <div className="flex justify-end gap-2 pt-2">
                        <Button type="button" variant="outline" disabled={removing} onClick={onClose}>
                            {t('redmine.cancel')}
                        </Button>
                        <Button
                            type="button"
                            variant="destructive"
                            data-testid="redmine-remove-project-confirm"
                            disabled={removing}
                            onClick={() => void handleRemove()}
                        >
                            {removing && <Loader2 className="mr-1.5 size-3.5 animate-spin" />}
                            {removing
                                ? t('redmine.scanTable.removeDialog.removing')
                                : purgeImported
                                  ? t('redmine.scanTable.removeDialog.confirmPurge', {
                                        count: importedCount.toLocaleString(),
                                    })
                                  : t('redmine.scanTable.removeDialog.confirm')}
                        </Button>
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}

function withoutAccess(source: Discovery): Discovery {
    return { ...source, version: null, projects: [], capabilities: {} };
}

export default function RedmineSetup({
    busy,
    setBusy,
    scopes,
}: {
    busy: boolean;
    setBusy: (busy: boolean) => void;
    scopes: SourceGrant[];
}) {
    const { t } = useTranslation();
    const [source, setSource] = useState<Discovery>();
    const [renewing, setRenewing] = useState(false);
    const [scan, setScan] = useState<Scan>();
    const [error, setError] = useState('');
    const [editingProjects, setEditingProjects] = useState(false);
    const [reloadingProjects, setReloadingProjects] = useState(false);
    const [editingTarget, setEditingTarget] = useState<EditTarget | null>(null);
    const [deletingTarget, setDeletingTarget] = useState<{ id: number; base_url?: string | null } | null>(null);
    const [removingProject, setRemovingProject] = useState<RemoveProjectTarget | null>(null);
    const [togglingProjectId, setTogglingProjectId] = useState<number | null>(null);
    const [listRefreshKey, setListRefreshKey] = useState(0);
    const [pollTick, setPollTick] = useState(0);
    const path = `redmine/${source?.connection_id}/`;

    const perform: Perform = async (work) => {
        if (busy) return;
        setBusy(true);
        setError('');
        try {
            await work();
        } catch (code) {
            if (code === 401 || code === 403 || code === 404) {
                setSource(undefined);
                setRenewing(false);
                setScan(undefined);
                setError(t('redmine.forbidden'));
            } else {
                const messages: Record<number, string> = {
                    409: source ? t('redmine.stale') : t('redmine.existing'),
                    422: t('redmine.invalid'),
                    502: t('redmine.unreachable'),
                    503: t('redmine.unavailable'),
                };
                setError((typeof code === 'number' && messages[code]) || t('redmine.failure'));
            }
        } finally {
            setBusy(false);
        }
    };

    function updateStatus(action: 'scan' | 'pause' | 'approve' | 'status', body?: unknown) {
        void perform(async () => {
            const status = await request<Scan>(path + action, body);
            setScan(status);
            // Synchronous queues can return a terminal state directly from POST.
            // Remove old evidence before refreshing cached discovery: the second
            // request can fail, and a denied key must not still appear readable.
            if (status.state === 'denied' && source) setSource(withoutAccess(source));
            if (['complete', 'denied', 'failed'].includes(status.state)) {
                connected(await request<Discovery>(path + 'discovery'), status);
            }
        });
    }

    function refresh() {
        updateStatus('status');
    }

    useEffect(() => {
        if (!scan || !source || busy || error) return;
        const active = scan.state === 'queued' || scan.state === 'running';
        if (!active && !scan.scheduled) return;
        let cancelled = false;
        const connId = source.connection_id;
        const timer = window.setTimeout(
            () => {
                void (async () => {
                    try {
                        const status = await request<Scan>(`redmine/${connId}/status`);
                        if (cancelled) return;
                        setScan(status);
                        if (status.state === 'denied') setSource((prev) => (prev ? withoutAccess(prev) : prev));
                        if (['complete', 'denied', 'failed'].includes(status.state)) {
                            const discovery = await request<Discovery>(`redmine/${connId}/discovery`);
                            if (!cancelled) connected(discovery, status);
                        }
                    } catch {
                        if (!cancelled) setPollTick((n) => n + 1);
                    }
                })();
            },
            active ? 2500 : 30000,
        );
        return () => {
            cancelled = true;
            window.clearTimeout(timer);
        };
    }, [scan, source, busy, error, pollTick]);

    function saveEditedProjects(project_ids: number[], scheduled: boolean) {
        void perform(async () => {
            const status = await request<Scan>(path + 'projects', { project_ids, scheduled }, 'PATCH');
            setScan(status);
            setEditingProjects(false);
        });
    }

    async function toggleProject(projectId: number, enabled: boolean, label: string) {
        if (!source || togglingProjectId !== null || busy) return;
        setTogglingProjectId(projectId);
        setError('');
        try {
            const updated = await request<Scan>(
                `redmine/${source.connection_id}/projects/${projectId}`,
                { enabled },
                'PATCH',
            );
            setScan(updated);
            toast.success(
                enabled
                    ? t('redmine.scanTable.unlockedToast', { name: label })
                    : t('redmine.scanTable.lockedToast', { name: label }),
            );
        } catch (code) {
            const message =
                code === 409
                    ? t('redmine.stale')
                    : code === 401 || code === 403 || code === 404
                      ? t('redmine.forbidden')
                      : t('redmine.failure');
            setError(message);
            toast.error(message);
        } finally {
            setTogglingProjectId(null);
        }
    }

    async function reloadProjectsFromRedmine() {
        if (!source || reloadingProjects) return;
        setReloadingProjects(true);
        setError('');
        try {
            const updated = await request<Discovery>(
                `redmine/${source.connection_id}`,
                {
                    auth_type: source.auth_type ?? 'api_key',
                    username: source.auth_type === 'basic' ? (source.username ?? undefined) : undefined,
                    acknowledge_http: source.acknowledge_http ?? false,
                },
                'PATCH',
            );
            setSource(updated);
        } catch (code) {
            const messages: Record<number, string> = {
                403: t('redmine.forbidden'),
                409: t('redmine.stale'),
                502: t('redmine.unreachable'),
                503: t('redmine.unavailable'),
            };
            setError((typeof code === 'number' && messages[code]) || t('redmine.failure'));
        } finally {
            setReloadingProjects(false);
        }
    }

    function connected(discovery: Discovery, status?: Scan) {
        // Refuse rounded IDs rather than approving a different project by accident.
        if (
            !Number.isSafeInteger(discovery.connection_id) ||
            discovery.projects.some(
                ({ id, parent_id }) =>
                    !Number.isSafeInteger(id) || (parent_id !== null && !Number.isSafeInteger(parent_id)),
            )
        ) {
            throw new Error('Invalid Redmine IDs');
        }
        setRenewing(false);
        setEditingProjects(false);
        setSource(status?.state === 'denied' ? withoutAccess(discovery) : discovery);
        setScan(status);
    }

    function handleConnectionUpdated(updated: Discovery) {
        if (source?.connection_id === updated.connection_id) {
            void perform(async () => {
                const status = await request<Scan>(`redmine/${updated.connection_id}/status`);
                connected(updated, status);
            });
        } else {
            setListRefreshKey((k) => k + 1);
        }
    }

    function handleConnectionDeleted(deletedId: number) {
        if (source?.connection_id === deletedId) {
            setSource(undefined);
            setScan(undefined);
            setRenewing(false);
            setEditingProjects(false);
            setError('');
        }
        setListRefreshKey((k) => k + 1);
    }

    return (
        <>
            <fieldset className="min-w-0 space-y-4" disabled={busy} aria-busy={busy}>
                <p className={muted}>{t('redmine.note')}</p>
                {busy && (!source || renewing) && (
                    <p role="status" className={muted}>
                        {t('redmine.checking')}
                    </p>
                )}
                {error && (
                    <p className="text-sm text-red-600" role="alert">
                        {error}
                        {error === t('redmine.forbidden') && <RedmineAccessHelp />}
                    </p>
                )}
                {!source ? (
                    <ConnectionForm
                        scopes={scopes}
                        perform={perform}
                        connected={connected}
                        refreshKey={listRefreshKey}
                        onEdit={(target) => setEditingTarget(target)}
                        onDelete={(target) => setDeletingTarget(target)}
                    />
                ) : renewing ? (
                    <>
                        <h3 className="font-medium">
                            {t('redmine.renew')} #{source.connection_id}
                        </h3>
                        <p className="text-sm">
                            {t('redmine.frozen')}: {scan?.project_ids.map((id) => '#' + id).join(', ')}
                        </p>
                        <ConnectionForm
                            scopes={scopes}
                            perform={perform}
                            connected={connected}
                            reauthenticateId={source.connection_id}
                            initialUrl={source.base_url ?? undefined}
                        />
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => {
                                setRenewing(false);
                                setError('');
                            }}
                        >
                            {t('redmine.cancel')}
                        </Button>
                    </>
                ) : (
                    <>
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="min-w-0 space-y-0.5">
                                <h3 className="font-medium text-[var(--text-primary)]">
                                    {t('redmine.connection')} #{source.connection_id} · {t('redmine.version')}{' '}
                                    {source.version ?? t('redmine.unknown')}
                                </h3>
                                {source.base_url && (
                                    <p className="flex items-center gap-1.5 font-mono text-xs break-all text-[var(--text-muted)]">
                                        <Globe className="size-3.5 shrink-0" />
                                        <span>{source.base_url}</span>
                                    </p>
                                )}
                            </div>
                            <div className="flex flex-wrap gap-2">
                                <Button
                                    variant="outline"
                                    size="sm"
                                    type="button"
                                    data-testid="redmine-edit-current"
                                    onClick={() =>
                                        setEditingTarget({
                                            id: source.connection_id,
                                            base_url: source.base_url,
                                            auth_type: source.auth_type,
                                            username: source.username,
                                            has_custom_ca: source.has_custom_ca,
                                            acknowledge_http: source.acknowledge_http,
                                        })
                                    }
                                >
                                    <Pencil className="size-3.5" />
                                    <span>{t('redmine.connections.editAction')}</span>
                                </Button>
                                <Button
                                    variant="outline"
                                    size="sm"
                                    type="button"
                                    data-testid="redmine-refresh"
                                    onClick={refresh}
                                >
                                    {t('syncWizard.refresh')}
                                </Button>
                                <Button
                                    variant="outline"
                                    size="sm"
                                    type="button"
                                    className="text-[var(--danger-fg)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger-fg)]"
                                    data-testid="redmine-delete-current"
                                    onClick={() =>
                                        setDeletingTarget({ id: source.connection_id, base_url: source.base_url })
                                    }
                                >
                                    <Trash2 className="size-3.5" />
                                    <span>{t('redmine.connections.deleteAction')}</span>
                                </Button>
                                <Button
                                    variant="outline"
                                    size="sm"
                                    type="button"
                                    onClick={() => {
                                        setSource(undefined);
                                        setScan(undefined);
                                        setEditingProjects(false);
                                        setError('');
                                    }}
                                >
                                    {t('redmine.back')}
                                </Button>
                            </div>
                        </div>
                        {source.plaintext && (
                            <p role="alert" className="rounded-md bg-amber-500/10 p-3 text-sm">
                                {t('redmine.plaintext')}
                            </p>
                        )}
                        <dl className="grid gap-2 text-sm sm:grid-cols-2 lg:grid-cols-3">
                            {(Object.keys(source.capabilities) as Resource[]).map((key) => (
                                <div key={key} className="flex gap-2">
                                    <dt>{t(`redmine.resources.${key}`)}:</dt>
                                    <dd className="font-medium">
                                        {t(`redmine.${source.capabilities[key] ?? 'unknown'}`)}
                                    </dd>
                                </div>
                            ))}
                        </dl>
                        {scan?.state === 'denied' && (
                            <Button
                                type="button"
                                variant="outline"
                                data-testid="redmine-reauth"
                                onClick={() => setRenewing(true)}
                            >
                                {t('redmine.renew')}
                            </Button>
                        )}
                        {scan?.state !== 'denied' && (
                            <RedmineConflicts
                                key={`conflicts-${source.connection_id}`}
                                connectionId={source.connection_id}
                                perform={perform}
                            />
                        )}
                        {scan?.project_ids.length ? (
                            editingProjects ? (
                                <ProjectScope
                                    key={`edit-scope-${source.connection_id}-${scan.project_ids.join(',')}`}
                                    projects={source.projects}
                                    initialIds={scan.project_ids}
                                    initialScheduled={scan.scheduled}
                                    editing
                                    onCancel={() => setEditingProjects(false)}
                                    onReloadProjects={() => void reloadProjectsFromRedmine()}
                                    reloadingProjects={reloadingProjects}
                                    approve={saveEditedProjects}
                                />
                            ) : (
                                (() => {
                                    const disabledSet = new Set(scan.disabled_project_ids ?? []);
                                    const activeProjectIds = scan.project_ids.filter((pid) => !disabledSet.has(pid));
                                    const streamCounts: Record<string, { issues: number; details: number }> = {};
                                    let activeScannedTotal = 0;
                                    for (const stream of scan.streams) {
                                        const key = String(stream.project_id);
                                        const entry = (streamCounts[key] ??= { issues: 0, details: 0 });
                                        if (stream.resource === 'issues') entry.issues = stream.entities;
                                        if (stream.resource === 'issue_details') entry.details = stream.entities;
                                        if (!disabledSet.has(stream.project_id)) {
                                            activeScannedTotal += stream.entities;
                                        }
                                    }
                                    return (
                                        <>
                                            <ScanStatus
                                                scan={scan}
                                                projects={source.projects}
                                                onEditProjects={() => setEditingProjects(true)}
                                                togglingProjectId={togglingProjectId}
                                                onToggleProject={(projectId, enabled, label) =>
                                                    void toggleProject(projectId, enabled, label)
                                                }
                                                onRequestRemoveProject={(target) => setRemovingProject(target)}
                                                command={(action) => updateStatus(action, {})}
                                                schedule={() =>
                                                    updateStatus('approve', {
                                                        project_ids: scan.project_ids,
                                                        scheduled: true,
                                                        schedule_seal: scan.schedule_seal,
                                                    })
                                                }
                                            />
                                            <RedmineImportPanel
                                                key={`import-${source.connection_id}`}
                                                connectionId={source.connection_id}
                                                baseUrl={source.base_url}
                                                scannedTotal={activeScannedTotal}
                                                scopeKey={activeProjectIds.join(',')}
                                                streamCounts={streamCounts}
                                                onImported={() => {
                                                    const connId = source.connection_id;
                                                    void request<Scan>(`redmine/${connId}/status`)
                                                        .then((updated) => setScan(updated))
                                                        .catch(() => {});
                                                }}
                                            />
                                        </>
                                    );
                                })()
                            )
                        ) : (
                            <ProjectScope
                                key={`scope-${source.connection_id}`}
                                projects={source.projects}
                                onReloadProjects={() => void reloadProjectsFromRedmine()}
                                reloadingProjects={reloadingProjects}
                                approve={(project_ids, scheduled) =>
                                    updateStatus('approve', { project_ids, scheduled })
                                }
                            />
                        )}
                    </>
                )}
            </fieldset>

            <EditConnectionDialog
                target={editingTarget}
                onClose={() => setEditingTarget(null)}
                onSaved={handleConnectionUpdated}
            />
            <DeleteConnectionDialog
                target={deletingTarget}
                onClose={() => setDeletingTarget(null)}
                onDeleted={handleConnectionDeleted}
            />
            <RemoveProjectDialog
                connectionId={source?.connection_id ?? null}
                target={removingProject}
                onClose={() => setRemovingProject(null)}
                onRemoved={(updated, name, purgedIssues) => {
                    setScan(updated);
                    setListRefreshKey((k) => k + 1);
                    toast.success(
                        purgedIssues > 0
                            ? t('redmine.scanTable.removeDialog.removedPurgedToast', {
                                  name,
                                  count: purgedIssues.toLocaleString(),
                              })
                            : t('redmine.scanTable.removeDialog.removedToast', { name }),
                    );
                }}
            />
        </>
    );
}
