import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import {
    applySync,
    canApply,
    decisions,
    kinds,
    listProfiles,
    previewSync,
    type Profile,
    type Report,
    type Review,
    type Variant,
    variants,
} from '@/lib/catalogSync';
import { afterPreview } from '@/lib/syncApps';

const panel = 'space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4';
const muted = 'text-sm text-[var(--text-muted)]';

function problem(status: unknown) {
    switch (status) {
        case 401:
        case 403:
        case 404:
            return 'jiraLive.denied';
        case 409:
            return 'jiraLive.stale';
        case 422:
            return 'jiraLive.incomplete';
        case 503:
            return 'jiraLive.unavailable';
        default:
            return 'jiraLive.failure';
    }
}

export function ReviewPanel({ review, apply }: { review: Review; apply: (confirmed: boolean) => void }) {
    const { t } = useTranslation();
    const [approval, setApproval] = useState<Review>();
    const confirmed = approval === review;
    return (
        <div className={panel} data-testid="jira-review">
            <h3 className="font-medium">{t('jiraLive.visible', { count: review.total })}</h3>
            <dl className="flex flex-wrap gap-3 text-sm">
                {decisions.map((key) => (
                    <div key={key} className="flex gap-1">
                        <dt>{t(`syncWizard.${key}`)}:</dt>
                        <dd className="font-medium">{review[key]}</dd>
                    </div>
                ))}
            </dl>
            {review.relinks.length > 0 && (
                <div className="space-y-2 rounded-md bg-amber-500/10 p-3 text-sm">
                    <p>{t('jiraLive.relinks')}</p>
                    <ul className="max-h-48 overflow-y-auto">
                        {review.relinks.map(({ job_id, source_id, issue_id }) => (
                            <li key={source_id} className="break-words">
                                {t('jiraLive.link', { job: job_id, source: source_id, target: issue_id })}
                            </li>
                        ))}
                    </ul>
                    <label className="flex items-start gap-2">
                        <input
                            type="checkbox"
                            className="mt-1"
                            data-testid="jira-relinks"
                            checked={confirmed}
                            disabled={review.conflict > 0 || review.error > 0}
                            onChange={(event) => setApproval(event.target.checked ? review : undefined)}
                        />
                        {t('jiraLive.confirmRelinks', { count: review.relinks.length })}
                    </label>
                </div>
            )}
            {review.conflict > 0 || review.error > 0 ? (
                <p role="alert" className="text-sm text-red-600">
                    {t('jiraLive.blocked')}
                </p>
            ) : (
                <p className={muted}>{t('jiraLive.warning', { id: review.profile.target_project_id })}</p>
            )}
            <Button
                type="button"
                data-testid="jira-apply"
                disabled={!canApply(review, confirmed)}
                onClick={() => apply(confirmed)}
            >
                {t('syncWizard.confirm')}
            </Button>
        </div>
    );
}

export function ReportPanel({ report }: { report: Report }) {
    const { t } = useTranslation();
    const { expected, matched, missing, extra, duplicates } = report;
    const mismatch =
        expected !== matched ||
        missing > 0 ||
        extra > 0 ||
        duplicates > 0 ||
        kinds.some((kind) => report.by_kind[kind].duplicate_expected > 0);
    return (
        <div className={panel} data-testid="jira-report" aria-live="polite">
            <h3 className="font-medium">
                {t('jiraLive.run', { id: report.run_id })} ·{' '}
                {t(report.incremental ? 'jiraLive.incremental' : 'jiraLive.full')}
            </h3>
            <p className="text-sm">
                {t(`jiraLive.${report.variant}`)} ·{' '}
                {t('jiraLive.projects', { from: report.project_id, to: report.target_project_id })}
            </p>
            <p className="text-sm">
                {t('syncWizard.matched')}: {matched}/{expected} · {t('syncWizard.missing')}: {missing} ·{' '}
                {t('syncWizard.extra')}: {extra} · {t('syncWizard.duplicate')}: {duplicates}
            </p>
            <p className="text-sm">{t(mismatch ? 'syncWizard.mismatch' : 'jiraLive.match')}</p>
            <details className="text-sm">
                <summary className="cursor-pointer">{t('jiraLive.breakdown')}</summary>
                <dl className="mt-2 space-y-1">
                    {kinds.map((kind) => {
                        const { matched, expected } = report.by_kind[kind];
                        const projection = kind === 'project' ? 'mapped' : kind === 'issue' ? 'native' : 'graph';
                        return (
                            <div key={kind} className="flex justify-between gap-2">
                                <dt>
                                    {t(`jiraLive.kinds.${kind}`)} · {t(`jiraLive.${projection}`)}
                                </dt>
                                <dd>
                                    {matched}/{expected}
                                </dd>
                            </div>
                        );
                    })}
                </dl>
            </details>
            <a
                className="text-sm underline"
                href={'data:application/json;charset=utf-8,' + encodeURIComponent(JSON.stringify(report, null, 2))}
                download={`jira-${report.run_id}.json`}
            >
                {t('syncWizard.report')}
            </a>
        </div>
    );
}

export default function JiraSetup({ busy, setBusy }: { busy: boolean; setBusy: (busy: boolean) => void }) {
    const { t, locale } = useTranslation();
    const [version, setVersion] = useState(0);
    const [profiles, setProfiles] = useState<Profile[]>();
    const [variant, setVariant] = useState<Variant>('cloud');
    const [alias, setAlias] = useState('');
    const [incremental, setIncremental] = useState(false);
    const [review, setReview] = useState<Review>();
    const [report, setReport] = useState<Report>();
    const [error, setError] = useState<ReturnType<typeof problem>>();
    const options = profiles?.filter((item) => item.variant === variant);
    const profile = options?.find((item) => item.alias === alias);

    useEffect(() => {
        let active = true;
        void listProfiles().then(
            (data) => {
                if (active) setProfiles(data);
            },
            (status: unknown) => {
                if (active) setError(problem(status));
            },
        );
        return () => {
            active = false;
        };
    }, [version]);

    function select(next: string) {
        setAlias(next);
        setIncremental(false);
        setReview(undefined);
    }

    function reload() {
        select('');
        setProfiles(undefined);
        setReport(undefined);
        setError(undefined);
        setVersion((current) => current + 1);
    }

    async function perform(work: () => Promise<void>) {
        if (busy) return;
        setBusy(true);
        // A confirmation belongs only to the preview currently on screen.
        // Never retry a mutation or retain its seal after an uncertain result.
        setReview(undefined);
        try {
            await work();
        } catch (status) {
            select('');
            setProfiles(undefined);
            setReport(undefined);
            setError(problem(status));
        } finally {
            setBusy(false);
        }
    }

    const loading = !profiles && !error;
    return (
        <fieldset className="min-w-0 space-y-4" disabled={busy || loading} aria-busy={busy || loading}>
            <p className="text-sm">{t('jiraLive.note')}</p>
            <p className={muted}>{t('jiraLive.scope')}</p>
            {(loading || busy) && (
                <p role="status" className={muted}>
                    {t(loading ? 'jiraLive.loading' : 'syncWizard.running')}
                </p>
            )}
            {error && (
                <p role="alert" className="text-sm text-red-600">
                    {t(error)}
                </p>
            )}
            {report ? (
                <ReportPanel report={report} />
            ) : (
                profiles &&
                options && (
                    <>
                        <div className="grid gap-3 text-sm sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    {t('jiraLive.variant')}
                                </span>
                                <Select
                                    value={variant}
                                    onValueChange={(val) => {
                                        setVariant(val as Variant);
                                        select('');
                                    }}
                                >
                                    <SelectTrigger className="w-full" data-testid="jira-variant">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {variants.map((key) => (
                                            <SelectItem key={key} value={key}>
                                                {t(`jiraLive.${key}`)} (
                                                {profiles?.filter((item) => item.variant === key).length})
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1.5">
                                <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    {t('jiraLive.profile')}
                                </span>
                                <Select disabled={!options.length} value={alias} onValueChange={(val) => select(val)}>
                                    <SelectTrigger className="w-full" data-testid="jira-profile">
                                        <SelectValue
                                            placeholder={t(
                                                options.length ? 'jiraLive.choose' : 'syncWizard.unavailable',
                                            )}
                                        />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {options.map((item) => (
                                            <SelectItem key={item.alias} value={item.alias}>
                                                {item.alias} ·{' '}
                                                {t('jiraLive.projects', {
                                                    from: item.project_id,
                                                    to: item.target_project_id,
                                                })}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>
                        {!options.length && <p className={muted}>{t('jiraLive.none')}</p>}
                        {profile && (
                            <>
                                <strong className="block text-sm">
                                    {t('jiraLive.projects', {
                                        from: profile.project_id,
                                        to: profile.target_project_id,
                                    })}
                                </strong>
                                <div className="flex flex-wrap items-end gap-3 text-sm">
                                    <div className="min-w-[200px] space-y-1.5">
                                        <span className="block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            {t('syncWizard.mode')}
                                        </span>
                                        <Select
                                            value={incremental ? 'incremental' : 'full'}
                                            onValueChange={(val) => {
                                                setIncremental(val === 'incremental');
                                                setReview(undefined);
                                            }}
                                        >
                                            <SelectTrigger className="w-full" data-testid="jira-mode">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="full">{t('jiraLive.full')}</SelectItem>
                                                <SelectItem value="incremental" disabled={!profile.incremental}>
                                                    {t('jiraLive.incremental')}
                                                </SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </div>
                                    <Button
                                        type="button"
                                        data-testid="jira-preview"
                                        onClick={() =>
                                            void perform(async () => {
                                                const next = afterPreview(
                                                    profiles,
                                                    await previewSync(profile, incremental),
                                                );
                                                setProfiles(next.profiles);
                                                setReview(next.review);
                                            })
                                        }
                                    >
                                        {profile.relink
                                            ? locale === 'vi'
                                                ? 'Xác thực, liên kết lại và xem trước'
                                                : 'Verify, relink and preview'
                                            : t('jiraLive.preview')}
                                    </Button>
                                </div>
                                {!profile.incremental && <p className={muted}>{t('jiraLive.first')}</p>}
                                {review && (
                                    <ReviewPanel
                                        review={review}
                                        apply={(confirmed) =>
                                            void perform(async () => setReport(await applySync(review, confirmed)))
                                        }
                                    />
                                )}
                            </>
                        )}
                    </>
                )
            )}
            {!loading && (
                <Button type="button" variant="outline" data-testid="jira-refresh" onClick={reload}>
                    {t(report ? 'syncWizard.again' : 'syncWizard.refresh')}
                </Button>
            )}
        </fieldset>
    );
}
