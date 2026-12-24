import { Link } from '@inertiajs/react';
import { AlertTriangle, CheckCircle2, ExternalLink, Link2, Loader2, RotateCcw, ShieldAlert } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation, type TranslationKey } from '@/i18n';
import { request } from '@/lib/sync';

const POLL_MS = 2000;

const COUNTERS = [
    'created',
    'skipped',
    'comments_imported',
    'changes_imported',
    'links_imported',
    'custom_values_imported',
    'versions_created',
    'components_created',
    'projects_nested',
    'older_issues_completed',
    'private_issues_restricted',
    'wiki_pages_imported',
    'time_entries_imported',
    'attachments_imported',
    'descriptions_updated',
    'comments_updated',
    'descriptions_skipped_edited',
] as const;

const PROBLEMS = [
    'private_notes_skipped',
    'private_issues_skipped',
    'private_issues_exposed',
    'issues_failed',
    'issues_unmapped',
    'issues_unavailable',
    'issues_without_details',
    'status_fallbacks',
    'custom_values_skipped',
    'hidden_fields_skipped',
    'hidden_changes_skipped',
    'field_definitions_unavailable',
    'version_details_unavailable',
    'project_parents_skipped',
    'wiki_unavailable',
    'wiki_not_allowed',
    'projects_without_wiki',
    'wiki_pages_failed',
    'wiki_pages_unsupported',
    'time_entries_unavailable',
    'time_entries_without_issue',
    'time_entries_invalid',
    'attachments_failed',
] as const;

const PHASES = ['setup', 'issues', 'content', 'finish', 'wiki', 'time_entries', 'attachments', 'links'] as const;
const RUN_ERRORS = ['permission', 'conflict', 'mapping', 'stalled', 'internal'] as const;
const REASONS = [
    'permission',
    'missing',
    'timeout',
    'transport',
    'retry_later',
    'invalid_response',
    'source_limit',
    'unstable_inventory',
    'rejected',
    'empty',
    'not_saved',
] as const;

type Counters = Record<string, number>;

export type ImportRun = {
    warnings: { code: string; project: number; item: string; detail: string }[];
    counters: Counters;
    projects: { id: number; counters: Counters }[];
    target_projects: { id: number; key: string; name: string; url: string }[];
    run: {
        id: number;
        kind: 'issues' | 'extras';
        state: 'queued' | 'running' | 'complete' | 'failed';
        phase: string;
        processed: number;
        total: number;
        pages_left: number | null;
        error: string | null;
        resumable: boolean;
    };
};

type Runs = { issues: ImportRun | null; extras: ImportRun | null };

const isActive = (view: ImportRun | null) =>
    view !== null && !view.run.resumable && (view.run.state === 'queued' || view.run.state === 'running');

/** Keeps the latest import runs of a connection up to date while one is in progress. */
export function useImportRuns(connectionId: number, onFinished: (view: ImportRun) => void) {
    const [runs, setRuns] = useState<Runs>({ issues: null, extras: null });
    const active = isActive(runs.issues) || isActive(runs.extras);
    const finished = useRef(onFinished);
    finished.current = onFinished;

    useEffect(() => {
        let cancelled = false;
        void request<Runs>(`redmine/${connectionId}/import/run`)
            .then((latest) => !cancelled && setRuns(latest))
            .catch(() => {});
        return () => {
            cancelled = true;
        };
    }, [connectionId]);

    useEffect(() => {
        if (!active) return;
        let cancelled = false;
        let timer = 0;
        const poll = async () => {
            try {
                const latest = await request<Runs>(`redmine/${connectionId}/import/run`);
                if (cancelled) return;
                for (const kind of ['issues', 'extras'] as const) {
                    const view = latest[kind];
                    if (view && isActive(runs[kind]) && !isActive(view)) finished.current(view);
                }
                setRuns(latest);
            } catch {
                // A missed poll is harmless: the run continues on the server.
                if (!cancelled) timer = window.setTimeout(poll, POLL_MS * 2);
            }
        };
        timer = window.setTimeout(poll, POLL_MS);
        return () => {
            cancelled = true;
            window.clearTimeout(timer);
        };
    }, [active, connectionId, runs]);

    const accept = (view: ImportRun) => {
        setRuns((previous) => ({ ...previous, [view.run.kind]: view }));
        if (!isActive(view)) finished.current(view);
    };
    const resume = async (view: ImportRun) => {
        setRuns(await request<Runs>(`redmine/${connectionId}/import/run/${view.run.id}/resume`, {}));
    };
    return { runs, active, accept, resume };
}

function known<T extends string>(list: readonly T[], value: string): T | undefined {
    return list.find((item) => item === value);
}

export function ImportRunCard({
    view,
    projectNames,
    onResume,
}: {
    view: ImportRun;
    projectNames: Record<number, string>;
    onResume: () => Promise<void>;
}) {
    const { t } = useTranslation();
    const [resuming, setResuming] = useState(false);
    const [resumeFailed, setResumeFailed] = useState(false);
    const { run } = view;
    const active = isActive(view);
    const phase = known(PHASES, run.phase);
    const problems = PROBLEMS.filter((code) => (view.counters[code] ?? 0) > 0);
    const tone = active
        ? 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-primary)]'
        : run.resumable
          ? 'border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] text-[var(--danger-fg)]'
          : 'border-[var(--status-done-fg)]/25 bg-[var(--status-done-bg)] text-[var(--status-done-fg)]';
    const title: TranslationKey = active
        ? run.kind === 'issues'
            ? 'redmine.import.run.issuesActive'
            : 'redmine.import.run.extrasActive'
        : run.resumable
          ? run.kind === 'issues'
              ? 'redmine.import.run.issuesStopped'
              : 'redmine.import.run.extrasStopped'
          : run.kind === 'issues'
            ? 'redmine.import.run.issuesDone'
            : 'redmine.import.run.extrasDone';

    const describe = (warning: ImportRun['warnings'][number]) => {
        const reason = known(REASONS, warning.detail);
        const detail = reason
            ? t(`redmine.import.run.reasons.${reason}`)
            : known(PHASES, warning.detail)
              ? ''
              : warning.detail;
        return [projectNames[warning.project], warning.item, detail].filter(Boolean).join(' · ');
    };

    return (
        <div className={`space-y-3 rounded-lg border p-4 ${tone}`} data-testid={`redmine-import-run-${run.kind}`}>
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-sm font-semibold" role="status">
                    {active ? (
                        <Loader2 className="size-4 shrink-0 animate-spin" />
                    ) : run.resumable ? (
                        <ShieldAlert className="size-4 shrink-0" />
                    ) : (
                        <CheckCircle2 className="size-4 shrink-0" />
                    )}
                    <span>{t(title)}</span>
                </div>
                {run.resumable && (
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        disabled={resuming}
                        onClick={async () => {
                            setResuming(true);
                            setResumeFailed(false);
                            try {
                                await onResume();
                            } catch {
                                setResumeFailed(true);
                            } finally {
                                setResuming(false);
                            }
                        }}
                    >
                        <RotateCcw className={`size-3.5 ${resuming ? 'animate-spin' : ''}`} />
                        {t('redmine.import.run.resume')}
                    </Button>
                )}
            </div>

            {active && (
                <div className="space-y-1.5">
                    <p className="text-[var(--text-secondary)]">
                        {phase && t(`redmine.import.run.phases.${phase}`)}
                        {run.total > 0 &&
                            ` · ${t('redmine.import.run.progress', {
                                processed: run.processed.toLocaleString(),
                                total: run.total.toLocaleString(),
                            })}`}
                        {run.pages_left !== null &&
                            ` · ${t('redmine.import.run.pagesLeft', { count: run.pages_left.toLocaleString() })}`}
                    </p>
                    {run.total > 0 && (
                        <progress
                            className="h-1.5 w-full accent-[var(--accent-primary)]"
                            max={run.total}
                            value={run.processed}
                        />
                    )}
                    <p className="text-[var(--text-muted)]">{t('redmine.import.run.background')}</p>
                </div>
            )}
            {run.resumable && (
                <p>
                    {t(`redmine.import.run.errors.${known(RUN_ERRORS, run.error ?? 'stalled') ?? 'internal'}`)}{' '}
                    {t('redmine.import.run.resumeHint')}
                </p>
            )}
            {resumeFailed && <p role="alert">{t('redmine.import.run.resumeFailed')}</p>}

            <div className="flex flex-wrap gap-x-3 gap-y-1">
                {COUNTERS.filter((code) => (view.counters[code] ?? 0) > 0 || code === 'created').map((code) =>
                    code === 'created' && run.kind === 'extras' ? null : (
                        <span key={code}>
                            {t(`redmine.import.run.counters.${code}`)}:{' '}
                            <strong>{(view.counters[code] ?? 0).toLocaleString()}</strong>
                        </span>
                    ),
                )}
            </div>

            {problems.length > 0 && (
                <details
                    open={!active}
                    className="rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-2.5 text-[var(--text-secondary)]"
                >
                    <summary className="cursor-pointer font-medium">
                        <AlertTriangle className="mr-1.5 inline size-3.5 text-[var(--warning-fg)]" />
                        {t('redmine.import.run.notImported')}
                    </summary>
                    <ul className="mt-2 space-y-2">
                        {problems.map((code) => {
                            const samples = view.warnings.filter((warning) => warning.code === code);
                            return (
                                <li key={code}>
                                    <span>{t(`redmine.import.run.problems.${code}`)}</span>:{' '}
                                    <strong>{view.counters[code].toLocaleString()}</strong>
                                    {samples.length > 0 && (
                                        <ul className="mt-1 list-disc space-y-0.5 pl-5 text-[var(--text-muted)]">
                                            {samples
                                                .map(describe)
                                                .filter(Boolean)
                                                .map((text, index) => (
                                                    <li key={index} className="break-words">
                                                        {text}
                                                    </li>
                                                ))}
                                        </ul>
                                    )}
                                </li>
                            );
                        })}
                    </ul>
                </details>
            )}

            {view.projects.length > 1 && (
                <details className="rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-2.5 text-[var(--text-secondary)]">
                    <summary className="cursor-pointer font-medium">{t('redmine.import.run.byProject')}</summary>
                    <ul className="mt-2 space-y-2">
                        {view.projects.map((project) => (
                            <li key={project.id}>
                                <strong>
                                    {project.id === 0
                                        ? t('redmine.import.run.wholeImport')
                                        : (projectNames[project.id] ?? `#${project.id}`)}
                                </strong>
                                <p>
                                    {[
                                        ...COUNTERS.filter((code) => project.counters[code]).map(
                                            (code) =>
                                                `${t(`redmine.import.run.counters.${code}`)}: ${project.counters[code].toLocaleString()}`,
                                        ),
                                        ...PROBLEMS.filter((code) => project.counters[code]).map(
                                            (code) =>
                                                `${t(`redmine.import.run.problems.${code}`)}: ${project.counters[code].toLocaleString()}`,
                                        ),
                                    ].join(' · ')}
                                </p>
                            </li>
                        ))}
                    </ul>
                </details>
            )}

            {!active && view.target_projects.length > 0 && run.kind === 'issues' && (
                <div className="flex flex-wrap gap-2 pt-1">
                    {view.target_projects.map((project) => (
                        <Button key={project.id} asChild size="sm" variant="outline">
                            <a href={project.url}>
                                <span>
                                    {t('redmine.import.openProject')} {project.key} · {project.name}
                                </span>
                                <ExternalLink className="size-3.5" />
                            </a>
                        </Button>
                    ))}
                </div>
            )}
        </div>
    );
}

/** Explains how links to the old Redmine issues keep working after the import. */
export function LegacyLinksNotice({ connectionId, baseUrl }: { connectionId: number; baseUrl?: string | null }) {
    const { t } = useTranslation();
    const origin = typeof window === 'undefined' ? '' : window.location.origin;
    return (
        <div
            className="space-y-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-[var(--text-secondary)]"
            data-testid="redmine-legacy-links"
        >
            <p className="flex items-center gap-2 font-medium text-[var(--text-primary)]">
                <Link2 className="size-3.5 shrink-0" />
                {t('redmine.import.legacy.title')}
            </p>
            <p>{t('redmine.import.legacy.description')}</p>
            <p className="break-all font-mono text-[11px]">
                {(baseUrl ?? 'https://redmine.example').replace(/\/+$/, '')}/issues/1234
                <br />→ {origin}/legacy/redmine/{connectionId}/issues/1234
            </p>
            <p className="text-[var(--text-muted)]">{t('redmine.import.legacy.setup')}</p>
        </div>
    );
}

/** What an administrator can check when the server refuses access. */
export function RedmineAccessHelp() {
    const { t } = useTranslation();
    return (
        <span className="mt-1 block" data-testid="redmine-access-help">
            {t('redmine.accessHelp.text')}{' '}
            <Link href="/admin/integrations" className="font-medium underline underline-offset-2">
                {t('redmine.accessHelp.link')}
            </Link>
        </span>
    );
}
