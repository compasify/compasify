import {
    AlertTriangle,
    ArrowRight,
    CheckCircle2,
    ChevronDown,
    Download,
    ExternalLink,
    FolderPlus,
    Info,
    RefreshCw,
    ShieldAlert,
} from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { isProvider, providers } from '@/lib/collaborationSync';
import { request as send } from '@/lib/sync';
import { grantKey, loadGrants, selectedGrant, sourceLabel, type SourceGrant } from '@/lib/syncApps';
import CollaborationSetup from './CollaborationSetup';
import JiraSetup from './JiraSetup';
import RedmineSetup from './RedmineSetup';

type Choice = { id: number; name: string };
type Source = {
    connection_id: number;
    last_run_id: number | null;
    projects: Choice[];
    users: Choice[];
    roles: Choice[];
    statuses: Choice[];
    trackers: Choice[];
    priorities: Choice[];
    fields: Choice[];
};
type Mapping = {
    project_id: number;
    user_id: number;
    role_id: number;
    status_id: number;
    tracker_id: number;
    priority_id: number;
    custom_field_id: number;
};
type Item = { kind: string; source_id: string; decision: 'create' | 'unchanged' | 'error' | 'conflict' | 'update' };
type Preview = { revision_id: number; seal: string; items: Item[] };
type Run = {
    id: number;
    active_run_id: number;
    state: 'running' | 'paused' | 'completed' | 'expired' | 'blocked';
    project_id: number;
    total: number;
    processed: number;
    matched: number;
    reconciled: boolean;
    operations: Item[];
    by_type: Record<string, { source: number; matched: number; operations: number } & Record<Problem, string[]>>;
};
const problems = ['missing', 'extra', 'duplicate', 'different', 'unmapped', 'restricted', 'errors', 'pending'] as const;
type Problem = (typeof problems)[number];

function decisionVariant(decision: Item['decision']): 'success' | 'primary' | 'warning' | 'danger' | 'default' {
    if (decision === 'create') return 'success';
    if (decision === 'update') return 'primary';
    if (decision === 'conflict') return 'warning';
    if (decision === 'error') return 'danger';
    return 'default';
}

function runStateVariant(state: Run['state']): 'success' | 'primary' | 'warning' | 'danger' | 'default' {
    if (state === 'completed') return 'success';
    if (state === 'running') return 'primary';
    if (state === 'paused') return 'warning';
    if (state === 'blocked' || state === 'expired') return 'danger';
    return 'default';
}

export default function SyncWizard() {
    const { t, locale } = useTranslation();
    const vi = locale === 'vi';
    const [open, setOpen] = useState(true);
    const [choiceId, setProvider] = useState('sample');
    const [grants, setGrants] = useState<SourceGrant[]>([]);
    const [failed, setFailed] = useState(false);
    const [loaded, setLoaded] = useState(false);
    const provider = selectedGrant(grants, choiceId);
    const enabled = (id: string) => selectedGrant(grants, id) === id;
    const [source, setSource] = useState<Source>();
    const [mapping, setMapping] = useState<Mapping>();
    const [mode, setMode] = useState('mirror');
    const [preview, setPreview] = useState<Preview>();
    const [run, setRun] = useState<Run>();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const [projectName, setProjectName] = useState('');
    const [projectKey, setProjectKey] = useState('');
    const session = useRef(0);
    const clearDraft = useCallback(() => {
        session.current++;
        setBusy(false);
        setError('');
        setSource(undefined);
        setMapping(undefined);
        setRun(undefined);
        setPreview(undefined);
        setProjectName('');
        setProjectKey('');
        setMode('mirror');
    }, []);

    async function request<T>(path: string, body?: unknown): Promise<T> {
        const started = session.current;
        const result = await send<T>(path, body);
        // A response to the previous sample session cannot restart its timer.
        if (started !== session.current) throw new Error('Stale sync session');
        return result;
    }

    useEffect(() => {
        if (!open) return;
        let requestId = 0;
        function revoke() {
            requestId++;
            setProvider('sample');
            setGrants([]);
            setFailed(true);
            setLoaded(true);
            clearDraft();
        }
        async function refresh() {
            const id = ++requestId;
            try {
                const next = await loadGrants();
                if (id !== requestId) return;
                setLoaded(true);
                setFailed(false);
                setGrants(next);
                setProvider((selected) => {
                    if (selected === 'sample' && next.length > 0) {
                        return next[0].provider;
                    }
                    return selectedGrant(next, selected);
                });
            } catch {
                if (id === requestId) revoke();
            }
        }
        void refresh();
        window.addEventListener('sync:access-lost', revoke);
        window.addEventListener('focus', refresh);
        return () => {
            requestId++;
            window.removeEventListener('focus', refresh);
            window.removeEventListener('sync:access-lost', revoke);
        };
    }, [open, clearDraft]);
    async function perform(work: () => Promise<void>) {
        const started = session.current;
        setBusy(true);
        setError('');
        try {
            await work();
        } catch (status) {
            if (started !== session.current) return;
            if (status === 401 || status === 403 || status === 404) {
                window.dispatchEvent(new Event('sync:access-lost'));
                return;
            }
            setError(
                status === 409
                    ? t('syncWizard.stale')
                    : status === 422
                      ? t('syncWizard.invalid')
                      : t('syncWizard.failure'),
            );
        } finally {
            if (started === session.current) setBusy(false);
        }
    }

    async function connect() {
        const data = await request<Source>('connections', { provider: 'sample' });
        setSource(data);
        setMapping({
            project_id: data.projects[0]?.id ?? 0,
            user_id: 0,
            role_id: 0,
            custom_field_id: 0,
            status_id: data.statuses[0]?.id ?? 0,
            tracker_id: data.trackers[0]?.id ?? 0,
            priority_id: data.priorities[0]?.id ?? 0,
        });
        if (data.last_run_id) setRun(await request<Run>('runs/' + data.last_run_id + '/report'));
    }

    async function showPreview() {
        if (!mapping || !source) return;
        const revision = await request<{ revision_id: number }>('connections/' + source.connection_id + '/revisions', {
            mapping: {
                ...mapping,
                mode,
                user_id: mapping.user_id || null,
                role_id: mapping.role_id || null,
                custom_field_id: mapping.custom_field_id || null,
            },
        });
        setPreview(await request<Preview>('revisions/' + revision.revision_id + '/preview', {}));
    }

    useEffect(() => {
        if (!run || run.state !== 'running' || busy || error || !open || failed || !loaded) return;
        const started = session.current;
        const timer = window.setTimeout(() => {
            if (started !== session.current) return;
            void perform(async () =>
                setRun(
                    await request<Run>('runs/' + run.id + '/steps', {
                        active_run_id: run.active_run_id,
                        index: run.processed,
                    }),
                ),
            );
        }, 1500);
        return () => window.clearTimeout(timer);
    }, [run, busy, error, open, failed, loaded]);

    function choice(field: keyof Mapping, label: string, options: Choice[], test: string, none?: string) {
        if (!mapping) return null;
        return (
            <div className="space-y-1.5">
                <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                    {label}
                </span>
                <Select
                    value={String(mapping[field])}
                    disabled={busy}
                    onValueChange={(val) => {
                        setPreview(undefined);
                        setMapping({ ...mapping, [field]: Number(val) });
                    }}
                >
                    <SelectTrigger data-testid={'sync-' + test}>
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        {(none || !options.length) && (
                            <SelectItem value="0">{none ?? t('syncWizard.unavailable')}</SelectItem>
                        )}
                        {options.map((item) => (
                            <SelectItem key={item.id} value={String(item.id)}>
                                {item.name} · #{item.id}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
            </div>
        );
    }

    const runPercent = run && run.total > 0 ? Math.min(100, Math.round((run.processed / run.total) * 100)) : 0;

    return (
        <Card>
            <CardHeader>
                <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="space-y-1">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <RefreshCw className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('syncWizard.title')}</span>
                        </CardTitle>
                        <CardDescription>
                            {vi
                                ? 'Kết nối và đồng bộ dự án, issue từ hệ thống nguồn vào Compasify.'
                                : 'Connect and synchronize projects and issues from an external source into Compasify.'}
                        </CardDescription>
                    </div>
                    <Button
                        variant="outline"
                        size="sm"
                        data-testid="sync-wizard-open"
                        disabled={busy || run?.state === 'running'}
                        aria-expanded={open}
                        onClick={() => {
                            if (open) {
                                clearDraft();
                                setProvider('sample');
                                setGrants([]);
                                setLoaded(false);
                                setFailed(false);
                            }
                            setOpen(!open);
                        }}
                    >
                        {open ? t('syncWizard.close') : t('syncWizard.start')}
                    </Button>
                </div>
            </CardHeader>
            {open && (
                <CardContent className="space-y-5">
                    {/* Quick 3-step guide */}
                    <div className="grid gap-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5 text-xs sm:grid-cols-3">
                        <div className="flex items-start gap-2.5">
                            <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-[var(--accent-soft)] font-semibold text-[var(--accent-fg)]">
                                1
                            </span>
                            <div>
                                <p className="font-medium text-[var(--text-primary)]">
                                    {vi ? 'Cài & bật Sync app' : 'Install & enable connector'}
                                </p>
                                <p className="mt-0.5 text-[var(--text-muted)]">
                                    {vi ? 'Cài đặt và bật nguồn trong ' : 'Install and enable in '}
                                    <a
                                        href="/admin/integrations?tab=marketplace"
                                        className="font-medium text-[var(--accent-fg)] hover:underline"
                                    >
                                        Marketplace &amp; Apps
                                    </a>
                                </p>
                            </div>
                        </div>
                        <div className="flex items-start gap-2.5">
                            <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-[var(--accent-soft)] font-semibold text-[var(--accent-fg)]">
                                2
                            </span>
                            <div>
                                <p className="font-medium text-[var(--text-primary)]">
                                    {vi ? 'Chọn nguồn & kết nối' : 'Select source & connect'}
                                </p>
                                <p className="mt-0.5 text-[var(--text-muted)]">
                                    {vi
                                        ? 'Nhập URL và API key để đọc danh sách dự án nguồn.'
                                        : 'Enter URL and API key to discover remote projects.'}
                                </p>
                            </div>
                        </div>
                        <div className="flex items-start gap-2.5">
                            <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-[var(--accent-soft)] font-semibold text-[var(--accent-fg)]">
                                3
                            </span>
                            <div>
                                <p className="font-medium text-[var(--text-primary)]">
                                    {vi ? 'Duyệt phạm vi & Quét' : 'Approve scope & scan'}
                                </p>
                                <p className="mt-0.5 text-[var(--text-muted)]">
                                    {vi
                                        ? 'Chọn dự án cần import, bấm Duyệt rồi chạy Quét.'
                                        : 'Pick projects to import, approve scope, and run scan.'}
                                </p>
                            </div>
                        </div>
                    </div>

                    {loaded && grants.length === 0 && (
                        <div
                            role="status"
                            className={`flex items-start gap-2.5 rounded-md border px-3.5 py-2.5 text-xs ${
                                failed
                                    ? 'border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] text-[var(--danger-fg)]'
                                    : 'border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] text-[var(--warning-fg)]'
                            }`}
                        >
                            {failed ? (
                                <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                            ) : (
                                <Info className="mt-0.5 size-4 shrink-0" />
                            )}
                            <p>
                                {failed
                                    ? t('syncWizard.failure')
                                    : vi
                                      ? 'Chưa có nguồn đồng bộ thật nào được bật (Redmine, Jira, …). Hãy cài, cấp quyền sync:read, chọn Có cho source_verified và bật trong '
                                      : 'No live sync connectors are enabled yet (Redmine, Jira, etc.). Install, approve sync:read, set source_verified to Yes, and enable in '}
                                <a
                                    className="inline-flex items-center gap-1 font-medium underline"
                                    href="/admin/integrations?tab=marketplace"
                                >
                                    <span>Marketplace &amp; Apps</span>
                                    <ExternalLink className="size-3" />
                                </a>
                            </p>
                        </div>
                    )}

                    <div className="flex flex-wrap items-end gap-3">
                        <div className="min-w-[240px] flex-1 space-y-1.5">
                            <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                {t('syncWizard.source')}
                            </span>
                            <Select
                                value={provider}
                                disabled={busy || run?.state === 'running'}
                                onValueChange={(val) => {
                                    clearDraft();
                                    setProvider(val);
                                }}
                            >
                                <SelectTrigger data-testid="sync-source">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {enabled('redmine') && (
                                        <SelectItem value="redmine">{sourceLabel(grants, 'redmine')}</SelectItem>
                                    )}
                                    {enabled('jira') && (
                                        <SelectItem value="jira">{sourceLabel(grants, 'jira')}</SelectItem>
                                    )}
                                    {providers.filter(enabled).map((key) => (
                                        <SelectItem value={key} key={key}>
                                            {sourceLabel(grants, key)}
                                        </SelectItem>
                                    ))}
                                    <SelectItem value="sample">
                                        {vi ? 'Dữ liệu mẫu (Chỉ dùng thử nghiệm)' : 'Sample data (Demo / Testing only)'}
                                    </SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        {provider === 'sample' && !source && (
                            <Button
                                variant="outline"
                                disabled={busy || failed || !loaded}
                                data-testid="sync-connect"
                                onClick={() => void perform(connect)}
                            >
                                {t('syncWizard.connect')}
                            </Button>
                        )}
                    </div>

                    {provider === 'sample' && !source && (
                        <p className="text-xs text-[var(--text-muted)]">
                            {vi
                                ? 'Đang chọn nguồn dữ liệu mẫu (Sample) để chạy thử quy trình ánh xạ và đồng bộ mà không cần kết nối server thật. Để import dự án thật (như Redmine), hãy chọn nguồn tương ứng ở ô trên sau khi đã bật app trong Marketplace & Apps.'
                                : 'Using built-in sample data to dry-run the sync workflow without an external server. To import a real tracker (e.g. Redmine), enable it in Marketplace & Apps and select it above.'}
                        </p>
                    )}

                    {provider === 'redmine' ? (
                        <RedmineSetup
                            key={grantKey(grants, provider)}
                            scopes={grants.filter((g) => g.provider === 'redmine')}
                            busy={busy}
                            setBusy={setBusy}
                        />
                    ) : provider === 'jira' ? (
                        <JiraSetup key={grantKey(grants, provider)} busy={busy} setBusy={setBusy} />
                    ) : isProvider(provider) ? (
                        <CollaborationSetup
                            key={grantKey(grants, provider)}
                            provider={provider}
                            busy={busy}
                            setBusy={setBusy}
                        />
                    ) : null}

                    {error && (
                        <p
                            role="alert"
                            className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3.5 py-2.5 text-xs text-[var(--danger-fg)]"
                        >
                            <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                            <span>{error}</span>
                        </p>
                    )}

                    {source && mapping && !run && (
                        <>
                            <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                                <fieldset disabled={busy} className="m-0 min-w-0 space-y-4 border-0 p-0">
                                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
                                        <span className="text-sm font-semibold text-[var(--text-primary)]">
                                            {t('syncWizard.readOnly')}
                                        </span>
                                        <Badge variant="outline">
                                            {mode === 'cutover' ? t('syncWizard.cutover') : t('syncWizard.mirror')}
                                        </Badge>
                                    </div>

                                    <div className="grid gap-4 sm:grid-cols-2">
                                        {choice('project_id', t('syncWizard.target'), source.projects, 'target')}
                                        <div className="space-y-1.5">
                                            <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                                {t('syncWizard.mode')}
                                            </span>
                                            <Select
                                                value={mode}
                                                disabled={busy}
                                                onValueChange={(val) => {
                                                    setMode(val);
                                                    setPreview(undefined);
                                                }}
                                            >
                                                <SelectTrigger data-testid="sync-mode">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="mirror">{t('syncWizard.mirror')}</SelectItem>
                                                    <SelectItem value="cutover">{t('syncWizard.cutover')}</SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    </div>

                                    <details className="group rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)]">
                                        <summary className="flex cursor-pointer list-none items-center justify-between gap-2 px-3 py-2 text-xs font-medium text-[var(--text-primary)] select-none hover:bg-[var(--bg-hover)]/50">
                                            <span className="flex items-center gap-1.5">
                                                <FolderPlus className="size-3.5 text-[var(--accent-fg)]" />
                                                <span>{t('syncWizard.newProject')}</span>
                                            </span>
                                            <ChevronDown className="size-3.5 text-[var(--text-muted)] transition-transform group-open:rotate-180" />
                                        </summary>
                                        <div className="flex flex-wrap items-center gap-2 border-t border-[var(--border-subtle)] p-3">
                                            <Input
                                                className="max-w-36"
                                                aria-label={t('syncWizard.key')}
                                                placeholder={t('syncWizard.key')}
                                                value={projectKey}
                                                maxLength={10}
                                                onChange={(e) => setProjectKey(e.target.value.toUpperCase())}
                                            />
                                            <Input
                                                className="max-w-64"
                                                aria-label={t('syncWizard.name')}
                                                placeholder={t('syncWizard.name')}
                                                value={projectName}
                                                maxLength={120}
                                                onChange={(e) => setProjectName(e.target.value)}
                                            />
                                            <Button
                                                variant="outline"
                                                size="sm"
                                                disabled={!projectName.trim() || projectKey.length < 2}
                                                onClick={() =>
                                                    void perform(async () => {
                                                        const project = await request<Choice>('projects', {
                                                            connection_id: source.connection_id,
                                                            name: projectName,
                                                            key: projectKey,
                                                        });
                                                        setSource({
                                                            ...source,
                                                            projects: [...source.projects, project],
                                                        });
                                                        setMapping({ ...mapping, project_id: project.id });
                                                        setPreview(undefined);
                                                        setProjectKey('');
                                                        setProjectName('');
                                                    })
                                                }
                                            >
                                                {t('syncWizard.createProject')}
                                            </Button>
                                        </div>
                                    </details>

                                    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                                        {choice(
                                            'user_id',
                                            t('syncWizard.user'),
                                            source.users,
                                            'user',
                                            t('syncWizard.historical'),
                                        )}
                                        {choice(
                                            'role_id',
                                            t('syncWizard.role'),
                                            source.roles,
                                            'role',
                                            t('syncWizard.none'),
                                        )}
                                        {choice('status_id', t('syncWizard.status'), source.statuses, 'status')}
                                        {choice('tracker_id', t('syncWizard.tracker'), source.trackers, 'tracker')}
                                        {choice('priority_id', t('syncWizard.priority'), source.priorities, 'priority')}
                                        {choice(
                                            'custom_field_id',
                                            t('syncWizard.field'),
                                            source.fields,
                                            'field',
                                            t('syncWizard.none'),
                                        )}
                                    </div>

                                    <div className="flex justify-end pt-1">
                                        <Button
                                            data-testid="sync-preview"
                                            disabled={
                                                !mapping.project_id ||
                                                !mapping.status_id ||
                                                !mapping.tracker_id ||
                                                !mapping.priority_id
                                            }
                                            onClick={() => void perform(showPreview)}
                                        >
                                            <span>{t('syncWizard.preview')}</span>
                                            <ArrowRight className="size-4" />
                                        </Button>
                                    </div>
                                </fieldset>
                            </div>

                            {preview && (
                                <div className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                                            {t('syncWizard.changes')} · #{preview.revision_id}
                                        </h3>
                                        <Badge variant="default">{preview.items.length}</Badge>
                                    </div>
                                    <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                                        {preview.items.map((item) => (
                                            <div
                                                key={item.kind + item.source_id}
                                                className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                                            >
                                                <span className="font-mono text-[var(--text-primary)]">
                                                    {item.kind} #{item.source_id}
                                                </span>
                                                <Badge variant={decisionVariant(item.decision)}>
                                                    {t(`syncWizard.${item.decision}`)}
                                                </Badge>
                                            </div>
                                        ))}
                                    </div>
                                    <p className="flex items-start gap-2 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3 py-2 text-xs text-[var(--warning-fg)]">
                                        <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                                        <span>{t('syncWizard.warning')}</span>
                                    </p>
                                    <div className="flex justify-end">
                                        <Button
                                            data-testid="sync-confirm"
                                            disabled={
                                                busy ||
                                                preview.items.some(
                                                    (it) => !['create', 'unchanged'].includes(it.decision),
                                                )
                                            }
                                            onClick={() =>
                                                void perform(async () => {
                                                    setRun(
                                                        await request<Run>('runs', {
                                                            revision_id: preview.revision_id,
                                                            seal: preview.seal,
                                                        }),
                                                    );
                                                    setPreview(undefined);
                                                })
                                            }
                                        >
                                            {t('syncWizard.confirm')}
                                        </Button>
                                    </div>
                                </div>
                            )}
                        </>
                    )}

                    {run && (
                        <div
                            className="space-y-4 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4"
                            data-testid="sync-run"
                        >
                            <div aria-live="polite" className="space-y-2.5">
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <div className="flex flex-wrap items-center gap-2">
                                        <span className="font-mono text-xs text-[var(--text-muted)]">#{run.id}</span>
                                        <Badge variant={runStateVariant(run.state)}>
                                            {t(`syncWizard.${run.state}`)}
                                        </Badge>
                                        <span className="text-xs text-[var(--text-secondary)]">
                                            {t('syncWizard.target')} #{run.project_id} · {run.processed}/{run.total} ·{' '}
                                            {t('syncWizard.matched')} {run.matched}/{run.total}
                                        </span>
                                    </div>
                                    <span className="text-xs font-medium text-[var(--text-muted)]">{runPercent}%</span>
                                </div>
                                <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                    <div
                                        className="h-full bg-[var(--accent-primary)] transition-all duration-300"
                                        style={{ width: `${runPercent}%` }}
                                    />
                                </div>
                            </div>

                            {Object.keys(run.by_type).length > 0 && (
                                <div className="grid gap-2 sm:grid-cols-2">
                                    {Object.entries(run.by_type).map(([kind, row]) => (
                                        <div
                                            key={kind}
                                            className="space-y-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-3 text-xs"
                                        >
                                            <div className="flex items-center justify-between gap-2">
                                                <strong className="font-semibold text-[var(--text-primary)]">
                                                    {kind}
                                                </strong>
                                                <span className="text-[var(--text-muted)]">
                                                    {row.matched}/{row.source} · {row.operations}{' '}
                                                    {t('syncWizard.operations')}
                                                </span>
                                            </div>
                                            {problems
                                                .filter((key) => row[key].length > 0)
                                                .map((key) => (
                                                    <p key={key} className="text-[var(--warning-fg)]">
                                                        {t(`syncWizard.${key}`)}: {row[key].join(', ')}
                                                    </p>
                                                ))}
                                        </div>
                                    ))}
                                </div>
                            )}

                            {run.state === 'completed' && (
                                <p
                                    className={`flex items-center gap-2 rounded-md border px-3 py-2 text-xs font-medium ${
                                        run.reconciled
                                            ? 'border-[var(--status-done-fg)]/25 bg-[var(--status-done-bg)] text-[var(--status-done-fg)]'
                                            : 'border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] text-[var(--warning-fg)]'
                                    }`}
                                >
                                    {run.reconciled ? (
                                        <CheckCircle2 className="size-4 shrink-0" />
                                    ) : (
                                        <AlertTriangle className="size-4 shrink-0" />
                                    )}
                                    <span>{run.reconciled ? t('syncWizard.clean') : t('syncWizard.mismatch')}</span>
                                </p>
                            )}

                            <div className="flex flex-wrap items-center gap-2">
                                {run.state !== 'completed' && (
                                    <Button
                                        size="sm"
                                        disabled={busy}
                                        data-testid={run.state === 'running' ? 'sync-pause' : 'sync-resume'}
                                        onClick={() =>
                                            void perform(async () =>
                                                setRun(
                                                    await request<Run>(
                                                        'runs/' +
                                                            run.id +
                                                            '/control/' +
                                                            (run.state === 'running' ? 'pause' : 'resume'),
                                                        {},
                                                    ),
                                                ),
                                            )
                                        }
                                    >
                                        {run.state === 'running' ? t('syncWizard.pause') : t('syncWizard.resume')}
                                    </Button>
                                )}
                                <Button
                                    size="sm"
                                    variant="outline"
                                    disabled={busy}
                                    onClick={() =>
                                        void perform(async () =>
                                            setRun(await request<Run>('runs/' + run.id + '/report')),
                                        )
                                    }
                                >
                                    {t('syncWizard.refresh')}
                                </Button>
                                {run.state !== 'running' && run.state !== 'blocked' && (
                                    <Button
                                        size="sm"
                                        variant="outline"
                                        disabled={busy}
                                        onClick={() => {
                                            setRun(undefined);
                                            setError('');
                                        }}
                                    >
                                        {t('syncWizard.again')}
                                    </Button>
                                )}
                                <Button asChild size="sm" variant="outline">
                                    <a
                                        data-testid="sync-report"
                                        href={'/admin/sync/runs/' + run.id + '/report'}
                                        download={'sync-' + run.id + '.json'}
                                    >
                                        <Download className="size-3.5" />
                                        {t('syncWizard.report')}
                                    </a>
                                </Button>
                            </div>
                        </div>
                    )}
                </CardContent>
            )}
        </Card>
    );
}
