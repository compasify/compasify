import { Search, X } from 'lucide-react';
import { type FormEvent, useEffect, useMemo, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { addProjectTree, redmineProtocol, type RedmineProject } from '@/lib/redmine';
import { request } from '@/lib/sync';
import type { SourceGrant } from '@/lib/syncApps';
import RedmineConflicts from './RedmineConflicts';
import RedmineImportPanel from './RedmineImportPanel';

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
    version: string | null;
    capabilities: Partial<Record<Resource, 'read' | 'unknown' | 'denied'>>;
    projects: RedmineProject[];
    plaintext: boolean;
};
type Scan = {
    connection_id: number;
    project_ids: number[];
    scheduled: boolean;
    schedule_seal?: string | null;
    state: 'ready' | 'queued' | 'running' | 'paused' | 'denied' | 'failed' | 'complete';
    error: string | null;
    streams: { project_id: number; resource: Resource; entities: number; watermark: string | null }[];
};
type Saved = { id: number; state: Scan['state'] };
type Perform = (work: () => Promise<void>) => Promise<void>;

const control =
    'block w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-3 py-2 text-sm';
const panel = 'space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4';
const muted = 'text-sm text-[var(--text-muted)]';

function ConnectionForm({
    scopes,
    perform,
    connected,
    reauthenticateId,
}: {
    scopes: SourceGrant[];
    reauthenticateId?: number;
    perform: Perform;
    connected: (source: Discovery, scan?: Scan) => void;
}) {
    const { t, locale } = useTranslation();
    const [url, setUrl] = useState('');
    const [installationId, setInstallationId] = useState(() =>
        scopes.length === 1 ? String(scopes[0].installation) : '',
    );
    const [basic, setBasic] = useState(false);
    const [acknowledged, setAcknowledged] = useState(false);
    const [saved, setSaved] = useState<Saved[] | null>();
    const [lookup, setLookup] = useState('');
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
    }, [reauthenticateId]);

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
                <>
                    <div className="flex flex-wrap items-end gap-2">
                        <label className="space-y-1 text-sm">
                            {t('redmine.saved')}
                            <Input
                                data-testid="redmine-connection-id"
                                inputMode="numeric"
                                value={lookup}
                                onChange={(event) => setLookup(event.target.value)}
                            />
                        </label>
                        <Button
                            type="button"
                            variant="outline"
                            data-testid="redmine-open"
                            disabled={!/^[1-9]\d*$/.test(lookup) || !Number.isSafeInteger(Number(lookup))}
                            onClick={() => open(Number(lookup))}
                        >
                            {t('redmine.open')}
                        </Button>
                    </div>
                    {saved === null && (
                        <p role="alert" className={muted}>
                            {t('redmine.listFailed')}
                        </p>
                    )}
                    {!!saved?.length && (
                        <div className="flex max-h-32 flex-wrap gap-2 overflow-y-auto">
                            {saved.map(({ id, state }) => (
                                <Button key={id} variant="secondary" type="button" size="sm" onClick={() => open(id)}>
                                    #{id} · {t(`redmine.state.${state}`)}
                                </Button>
                            ))}
                        </div>
                    )}
                </>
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
                            {locale === 'vi' ? 'Bản cài tại Compasify' : 'Compasify installation'}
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
                                <SelectValue
                                    placeholder={
                                        locale === 'vi'
                                            ? 'Chọn phạm vi trước khi kết nối'
                                            : 'Select a scope before discovery'
                                    }
                                />
                            </SelectTrigger>
                            <SelectContent>
                                {scopes.map((scope) => (
                                    <SelectItem key={scope.installation} value={String(scope.installation)}>
                                        #{scope.installation} ·{' '}
                                        {scope.project_id
                                            ? (locale === 'vi' ? 'Dự án #' : 'Project #') + scope.project_id
                                            : locale === 'vi'
                                              ? 'Tổ chức'
                                              : 'Organization'}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                    {!reauthenticateId && (
                        <label className="space-y-1">
                            {locale === 'vi'
                                ? 'Liên kết lại sau khi bật hoặc cài lại: ID kết nối cũ (để trống nếu tạo mới)'
                                : 'Relink after enabling or reinstalling: existing connection ID (blank for new)'}
                            <Input name="relink" inputMode="numeric" pattern="[1-9][0-9]*" />
                        </label>
                    )}
                    <label className="space-y-1">
                        {t('redmine.url')}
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
                        <label className="space-y-1">
                            {t('redmine.username')}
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
                    <label className="space-y-1">
                        {basic ? t('redmine.password') : t('redmine.apiKey')}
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
}: {
    projects: RedmineProject[];
    approve: (ids: number[], scheduled: boolean) => void;
}) {
    const { t, locale } = useTranslation();
    const vi = locale === 'vi';
    const [ids, setSelection] = useState<number[]>([]);
    const [scheduled, setScheduled] = useState(false);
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
        setScheduled(false);
    }

    if (!projects.length) return <p role="status">{t('redmine.noProjects')}</p>;
    return (
        <div className={panel}>
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                    <h3 className="font-medium text-[var(--text-primary)]">{t('redmine.scope')}</h3>
                    <p className={muted}>{t('redmine.scopeHint')}</p>
                </div>
                <span className="text-xs text-[var(--text-muted)]">
                    {query.trim()
                        ? `${filtered.length} / ${projects.length}`
                        : `${projects.length} ${vi ? 'dự án' : 'projects'}`}
                </span>
            </div>
            <div className="relative">
                <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                <Input
                    value={query}
                    onChange={(event) => setQuery(event.target.value)}
                    placeholder={vi ? 'Tìm dự án theo tên hoặc ID…' : 'Search projects by name or ID…'}
                    className="pr-9 pl-9 text-sm"
                    data-testid="redmine-project-search"
                />
                {query && (
                    <button
                        type="button"
                        onClick={() => setQuery('')}
                        aria-label={vi ? 'Xóa tìm kiếm' : 'Clear search'}
                        className="absolute top-1/2 right-2.5 -translate-y-1/2 rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    >
                        <X className="size-3.5" />
                    </button>
                )}
            </div>
            <div className="max-h-72 divide-y divide-[var(--border-default)] overflow-y-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3">
                {filtered.length === 0 ? (
                    <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                        {vi ? 'Không tìm thấy dự án phù hợp.' : 'No matching projects found.'}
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
                    {t('redmine.approve')}
                </Button>
                <Button type="button" variant="outline" disabled={!ids.length} onClick={() => setIds([])}>
                    {t('redmine.clear')}
                </Button>
            </div>
        </div>
    );
}

function ScanStatus({
    scan,
    command,
    schedule,
}: {
    scan: Scan;
    command: (action: 'scan' | 'pause') => void;
    schedule: () => void;
}) {
    const { t, locale } = useTranslation();
    const active = scan.state === 'running' || scan.state === 'queued';
    const resume = scan.state === 'paused' || scan.state === 'failed';
    return (
        <div className={panel}>
            <h3 className="font-medium">{t('redmine.frozen')}</h3>
            <p className="text-sm" data-testid="redmine-preview">
                {scan.project_ids.map((id) => '#' + id).join(', ')}
            </p>
            <p role="status" data-testid="redmine-status">
                <strong>{t(`redmine.state.${scan.state}`)}</strong> ·{' '}
                {scan.scheduled ? t('redmine.automatic') : t('redmine.manual')}
            </p>
            {(scan.error || scan.state === 'denied' || scan.state === 'failed') && (
                <p className="text-sm text-red-600" role="alert">
                    {scan.state === 'denied'
                        ? t('redmine.permission')
                        : scan.error === 'unverified_ids'
                          ? t('redmine.unverified')
                          : scan.error === 'retry_later'
                            ? t('redmine.retry')
                            : t('redmine.interrupted')}
                </p>
            )}
            <div className="flex flex-wrap gap-2">
                {!active && scan.state !== 'denied' && (
                    <Button type="button" data-testid="redmine-scan" onClick={() => command('scan')}>
                        {resume ? t('syncWizard.resume') : t('redmine.scan')}
                    </Button>
                )}
                {!scan.scheduled && scan.state === 'complete' && scan.schedule_seal && (
                    <Button type="button" data-testid="redmine-reschedule" variant="outline" onClick={schedule}>
                        {locale === 'vi'
                            ? 'Duyệt lịch quét cho các dự án trên'
                            : 'Approve scheduled scans for the projects above'}
                    </Button>
                )}
                {scan.state !== 'denied' && (active || scan.scheduled) && (
                    <Button
                        type="button"
                        variant="outline"
                        data-testid="redmine-pause"
                        onClick={() => command('pause')}
                    >
                        {scan.scheduled ? t('redmine.pauseSchedule') : t('syncWizard.pause')}
                    </Button>
                )}
            </div>
            <div className="max-h-64 overflow-auto">
                <table className="w-full text-left text-sm" data-testid="redmine-streams">
                    <thead>
                        <tr>
                            <th>{t('redmine.project')}</th>
                            <th>{t('redmine.resource')}</th>
                            <th>{t('redmine.entities')}</th>
                            <th>{t('redmine.watermark')}</th>
                        </tr>
                    </thead>
                    <tbody>
                        {scan.streams.map(({ project_id, resource, entities, watermark }) => (
                            <tr key={project_id + ':' + resource} className="border-t border-[var(--border-default)]">
                                <td className="py-2">#{project_id}</td>
                                <td>{t(`redmine.resources.${resource}`)}</td>
                                <td>{entities}</td>
                                <td>{watermark ?? '—'}</td>
                            </tr>
                        ))}
                        {!scan.streams.length && (
                            <tr>
                                <td className={muted} colSpan={4}>
                                    {t('redmine.noCheckpoints')}
                                </td>
                            </tr>
                        )}
                    </tbody>
                </table>
            </div>
        </div>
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
        if (!scan || busy || error) return;
        const active = scan.state === 'queued' || scan.state === 'running';
        if (!active && !scan.scheduled) return;
        const timer = window.setTimeout(refresh, active ? 2500 : 30000);
        return () => window.clearTimeout(timer);
    }, [scan, busy, error]);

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
        setSource(status?.state === 'denied' ? withoutAccess(discovery) : discovery);
        setScan(status);
    }

    return (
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
                </p>
            )}
            {!source ? (
                <ConnectionForm scopes={scopes} perform={perform} connected={connected} />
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
                        <h3 className="font-medium">
                            {t('redmine.connection')} #{source.connection_id} · {t('redmine.version')}{' '}
                            {source.version ?? t('redmine.unknown')}
                        </h3>
                        <div className="flex gap-2">
                            <Button variant="outline" type="button" data-testid="redmine-refresh" onClick={refresh}>
                                {t('syncWizard.refresh')}
                            </Button>
                            <Button
                                variant="outline"
                                type="button"
                                onClick={() => {
                                    setSource(undefined);
                                    setScan(undefined);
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
                                <dd className="font-medium">{t(`redmine.${source.capabilities[key] ?? 'unknown'}`)}</dd>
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
                        <>
                            <ScanStatus
                                scan={scan}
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
                                scannedTotal={scan.streams.reduce((sum, s) => sum + s.entities, 0)}
                            />
                        </>
                    ) : (
                        <ProjectScope
                            key={`scope-${source.connection_id}`}
                            projects={source.projects}
                            approve={(project_ids, scheduled) => updateStatus('approve', { project_ids, scheduled })}
                        />
                    )}
                </>
            )}
        </fieldset>
    );
}
