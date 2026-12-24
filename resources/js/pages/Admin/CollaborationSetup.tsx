import { useId, useEffect, useState } from 'react';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation, type TranslationKey } from '@/i18n';
import {
    applySync,
    canApply,
    catalogs,
    decisions,
    listProfiles,
    previewSync,
    type Profile,
    type Provider,
    type Report,
    type Review,
} from '@/lib/collaborationSync';
import { afterPreview } from '@/lib/syncApps';
import { SettingsField, SettingsNote } from '@/components/settings/SettingsPrimitives';
import { Button } from '@/components/ui/button';

const panel = 'space-y-3 border-t border-[var(--border-subtle)] pt-4 text-sm';
const muted = 'text-sm text-[var(--text-muted)]';

function problem(status: unknown): TranslationKey {
    switch (status) {
        case 401:
        case 403:
        case 404:
            return 'jiraLive.denied';
        case 409:
            return 'syncWizard.stale';
        case 422:
            return 'jiraLive.incomplete';
        case 503:
            return 'collaboration.unavailable';
        default:
            return 'jiraLive.failure';
    }
}

function Breakdown({ provider, counts }: { provider: Provider; counts: (kind: string) => string }) {
    const { t } = useTranslation();
    return (
        <dl className="space-y-1">
            {catalogs[provider].map((kind) => (
                <div key={kind} className="flex justify-between gap-2">
                    <dt>
                        {t(`collaboration.kinds.${kind}`)} ·{' '}
                        {t(kind === 'issue' ? 'jiraLive.native' : 'jiraLive.graph')}
                    </dt>
                    <dd className="tabular-nums">{counts(kind)}</dd>
                </div>
            ))}
        </dl>
    );
}

export function ReviewPanel({ review, apply }: { review: Review; apply: () => void }) {
    const { t } = useTranslation();
    return (
        <div className={panel} data-testid="catalog-review">
            <h3 className="font-semibold text-[var(--text-primary)]">
                {t('jiraLive.visible', { count: review.total })}
            </h3>
            <dl className="flex flex-wrap gap-3">
                {decisions.map((k) => (
                    <div className="flex gap-1" key={k}>
                        <dt>{t(`syncWizard.${k}`)}:</dt>
                        <dd>{review[k]}</dd>
                    </div>
                ))}
            </dl>
            <Breakdown provider={review.profile.provider} counts={(kind) => String(review.kinds[kind])} />
            {!canApply(review) ? (
                <SettingsNote role="alert" tone="danger">
                    {t('jiraLive.blocked')}
                </SettingsNote>
            ) : (
                <p>{t('collaboration.warning', { id: review.profile.target_project_id })}</p>
            )}
            <Button type="button" data-testid="catalog-apply" disabled={!canApply(review)} onClick={apply}>
                {t('syncWizard.confirm')}
            </Button>
        </div>
    );
}

export function ReportPanel({ report }: { report: Report }) {
    const { t } = useTranslation();
    return (
        <div className={panel} aria-live="polite" data-testid="catalog-report">
            <h3 className="font-semibold text-[var(--text-primary)]">
                {t('jiraLive.run', { id: report.run_id })} ·{' '}
                {t('collaboration.target', { id: report.target_project_id })}
            </h3>
            <p>
                {t('syncWizard.matched')}: {report.matched}/{report.expected}. {t('jiraLive.match')}
            </p>
            <h4 className="text-xs font-semibold text-[var(--text-secondary)]">{t('jiraLive.breakdown')}</h4>
            <Breakdown
                provider={report.provider}
                counts={(kind) => report.by_kind[kind].matched + '/' + report.by_kind[kind].expected}
            />
            <a
                className="inline-block font-medium text-[var(--accent-fg)] hover:underline"
                href={'data:application/json;charset=utf-8,' + encodeURIComponent(JSON.stringify(report, null, 2))}
                download={report.provider + '-' + report.run_id + '.json'}
            >
                {t('syncWizard.report')}
            </a>
        </div>
    );
}

type Props = { provider: Provider; busy: boolean; setBusy: (busy: boolean) => void };
export default function CollaborationSetup({ provider, busy, setBusy }: Props) {
    const { t } = useTranslation();
    const fieldId = useId();
    const [refresh, setRefresh] = useState(0);
    const [profiles, setProfiles] = useState<Profile[]>();
    const [alias, setAlias] = useState('');
    const [review, setReview] = useState<Review>();
    const [report, setReport] = useState<Report>();
    const [error, setError] = useState<TranslationKey>();
    const profile = profiles?.find((p) => p.alias === alias && p.provider === provider);

    useEffect(() => {
        let active = true;
        void listProfiles(provider).then(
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
    }, [provider, refresh]);

    function clear() {
        setAlias('');
        setReview(undefined);
        setReport(undefined);
        setProfiles(undefined);
        setError(undefined);
    }

    async function run(work: () => Promise<void>) {
        setBusy(true);
        setReview(undefined);
        try {
            await work();
        } catch (status) {
            clear();
            setError(problem(status));
        } finally {
            setBusy(false);
        }
    }

    const loading = !profiles && !error;
    return (
        <fieldset className="min-w-0 space-y-3 text-sm" disabled={busy || loading} aria-busy={busy || loading}>
            <p>{t(`collaboration.scope.${provider}`)}</p>
            <p className={muted}>{t('collaboration.limits')}</p>
            <p className={muted}>{t('collaboration.locked')}</p>
            <p className={muted}>{t('collaboration.rescan')}</p>
            {(busy || loading) && <p role="status">{t(loading ? 'jiraLive.loading' : 'syncWizard.running')}</p>}
            {error && (
                <SettingsNote role="alert" tone="danger">
                    {t(error)}
                </SettingsNote>
            )}
            {report ? (
                <ReportPanel report={report} />
            ) : (
                profiles &&
                (profiles.length === 0 ? (
                    <p>{t('collaboration.none')}</p>
                ) : (
                    <>
                        <SettingsField id={`${fieldId}-profile`} label={t('jiraLive.profile')}>
                            <Select
                                value={alias}
                                onValueChange={(val) => {
                                    setReview(undefined);
                                    setAlias(val);
                                }}
                            >
                                <SelectTrigger
                                    id={`${fieldId}-profile`}
                                    className="w-full"
                                    data-testid="catalog-profile"
                                >
                                    <SelectValue placeholder={t('jiraLive.choose')} />
                                </SelectTrigger>
                                <SelectContent>
                                    {profiles.map((p) => (
                                        <SelectItem key={p.alias} value={p.alias}>
                                            {p.alias} · {t('collaboration.target', { id: p.target_project_id })}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </SettingsField>
                        {profile && (
                            <Button
                                type="button"
                                data-testid="catalog-preview"
                                onClick={() =>
                                    void run(async () => {
                                        const next = afterPreview(profiles, await previewSync(profile));
                                        setProfiles(next.profiles);
                                        setReview(next.review);
                                    })
                                }
                            >
                                {profile.relink
                                    ? t('collaboration.verifyRelinkPreview')
                                    : t(profile.mirror ? 'collaboration.mirror' : 'collaboration.preview')}
                            </Button>
                        )}
                        {review && review.profile === profile && (
                            <ReviewPanel
                                review={review}
                                apply={() => void run(async () => setReport(await applySync(review)))}
                            />
                        )}
                    </>
                ))
            )}
            {!loading && !busy && (
                <Button
                    type="button"
                    className="block"
                    variant="outline"
                    onClick={() => {
                        clear();
                        setRefresh((n) => n + 1);
                    }}
                >
                    {t(report ? 'syncWizard.again' : 'syncWizard.refresh')}
                </Button>
            )}
        </fieldset>
    );
}
