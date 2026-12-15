import { ArrowRight, RefreshCw } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { isProvider, providers } from '@/lib/collaborationSync';
import { request as send } from '@/lib/sync';
import { grantKey, loadGrants, selectedGrant, type SourceGrant } from '@/lib/syncApps';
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
const selectStyle =
    'block w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-sm';

export default function SyncWizard() {
    const { t, locale } = useTranslation();
    const [open, setOpen] = useState(false);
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
                setProvider((selected) => selectedGrant(next, selected));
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
            <label className="space-y-1 text-sm">
                <span>{label}</span>
                <select
                    className={selectStyle}
                    data-testid={'sync-' + test}
                    value={mapping[field]}
                    onChange={(event) => {
                        setPreview(undefined);
                        setMapping({ ...mapping, [field]: Number(event.target.value) });
                    }}
                >
                    {(none || !options.length) && <option value={0}>{none ?? t('syncWizard.unavailable')}</option>}
                    {options.map((item) => (
                        <option key={item.id} value={item.id}>
                            {item.name} · #{item.id}
                        </option>
                    ))}
                </select>
            </label>
        );
    }

    return (
        <Card>
            <CardHeader>
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <CardTitle className="flex items-center gap-2 text-base">
                        <RefreshCw size={16} />
                        {t('syncWizard.title')}
                    </CardTitle>
                    <Button
                        variant="outline"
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
                <CardContent className="space-y-4">
                    {loaded && grants.length === 0 && (
                        <p role="status" className="text-sm">
                            {failed
                                ? t('syncWizard.failure')
                                : locale === 'vi'
                                  ? 'Chưa có nguồn khả dụng. Cài, cấu hình và bật nguồn trong '
                                  : 'No available sources. Install, configure and enable a source in '}
                            <a className="underline" href="/admin/integrations?tab=sync">
                                Apps &amp; Integrations → Sync
                            </a>
                        </p>
                    )}
                    <div className="flex flex-wrap items-end gap-3">
                        <label className="flex-1 space-y-1 text-sm">
                            {t('syncWizard.source')}
                            <select
                                className={selectStyle}
                                data-testid="sync-source"
                                value={provider}
                                disabled={busy || run?.state === 'running'}
                                onChange={(event) => {
                                    clearDraft();
                                    setProvider(event.target.value);
                                }}
                            >
                                <option value="sample">{t('syncWizard.sample')}</option>
                                {enabled('redmine') && <option value="redmine">{t('redmine.source')}</option>}
                                {enabled('jira') && <option value="jira">{t('jiraLive.source')}</option>}
                                {providers.filter(enabled).map((key) => (
                                    <option value={key} key={key}>
                                        {t(`collaboration.sources.${key}`)}
                                    </option>
                                ))}
                            </select>
                        </label>
                        {provider === 'sample' && !source && (
                            <Button
                                disabled={busy || failed || !loaded}
                                data-testid="sync-connect"
                                onClick={() => void perform(connect)}
                            >
                                {t('syncWizard.connect')}
                            </Button>
                        )}
                    </div>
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
                    ) : (
                        <p className="text-sm text-[var(--text-muted)]">{t('syncWizard.note')}</p>
                    )}
                    {error && (
                        <p role="alert" className="text-sm text-red-600">
                            {error}
                        </p>
                    )}
                    {source && mapping && !run && (
                        <>
                            <fieldset disabled={busy} className="space-y-4">
                                <legend className="mb-2 font-medium">{t('syncWizard.readOnly')}</legend>
                                <div className="grid gap-3 sm:grid-cols-2">
                                    {choice('project_id', t('syncWizard.target'), source.projects, 'target')}
                                    <label className="space-y-1 text-sm">
                                        {t('syncWizard.mode')}
                                        <select
                                            data-testid="sync-mode"
                                            className={selectStyle}
                                            value={mode}
                                            onChange={(e) => {
                                                setMode(e.target.value);
                                                setPreview(undefined);
                                            }}
                                        >
                                            <option value="mirror">{t('syncWizard.mirror')}</option>
                                            <option value="cutover">{t('syncWizard.cutover')}</option>
                                        </select>
                                    </label>
                                </div>
                                <details>
                                    <summary className="cursor-pointer text-sm">{t('syncWizard.newProject')}</summary>
                                    <div className="mt-2 flex flex-wrap gap-2">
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
                                            disabled={!projectName.trim() || projectKey.length < 2}
                                            onClick={() =>
                                                void perform(async () => {
                                                    const project = await request<Choice>('projects', {
                                                        connection_id: source.connection_id,
                                                        name: projectName,
                                                        key: projectKey,
                                                    });
                                                    setSource({ ...source, projects: [...source.projects, project] });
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
                                <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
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
                                    {t('syncWizard.preview')}
                                    <ArrowRight size={16} />
                                </Button>
                            </fieldset>
                            {preview && (
                                <div className="space-y-3 rounded-md border border-[var(--border-default)] p-4">
                                    <h3 className="font-medium">
                                        {t('syncWizard.changes')} · #{preview.revision_id}
                                    </h3>
                                    {preview.items.map((item) => (
                                        <div key={item.kind + item.source_id} className="flex justify-between text-sm">
                                            <span>
                                                {item.kind} #{item.source_id}
                                            </span>
                                            <strong>{t(`syncWizard.${item.decision}`)}</strong>
                                        </div>
                                    ))}
                                    <p className="text-sm">{t('syncWizard.warning')}</p>
                                    <Button
                                        data-testid="sync-confirm"
                                        disabled={
                                            busy ||
                                            preview.items.some((it) => !['create', 'unchanged'].includes(it.decision))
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
                            )}
                        </>
                    )}
                    {run && (
                        <div className="space-y-3" data-testid="sync-run">
                            <div aria-live="polite">
                                <strong>
                                    #{run.id} · {t(`syncWizard.${run.state}`)}
                                </strong>
                                <p className="text-sm">
                                    {t('syncWizard.target')} #{run.project_id} · {run.processed}/{run.total} ·{' '}
                                    {t('syncWizard.matched')} {run.matched}/{run.total}
                                </p>
                                <progress className="w-full" max={run.total} value={run.processed} />
                            </div>
                            {Object.entries(run.by_type).map(([kind, row]) => (
                                <div key={kind} className="text-sm">
                                    <strong>
                                        {kind}: {row.matched}/{row.source} · {row.operations}{' '}
                                        {t('syncWizard.operations')}
                                    </strong>
                                    {problems
                                        .filter((key) => row[key].length > 0)
                                        .map((key) => (
                                            <p key={key}>
                                                {t(`syncWizard.${key}`)}: {row[key].join(', ')}
                                            </p>
                                        ))}
                                </div>
                            ))}
                            {run.state === 'completed' && (
                                <strong>{run.reconciled ? t('syncWizard.clean') : t('syncWizard.mismatch')}</strong>
                            )}
                            <div className="flex flex-wrap items-center gap-3">
                                {run.state !== 'completed' && (
                                    <Button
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
                                <a
                                    className="text-sm underline"
                                    data-testid="sync-report"
                                    href={'/admin/sync/runs/' + run.id + '/report'}
                                    download={'sync-' + run.id + '.json'}
                                >
                                    {t('syncWizard.report')}
                                </a>
                            </div>
                        </div>
                    )}
                </CardContent>
            )}
        </Card>
    );
}
