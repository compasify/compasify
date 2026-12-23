import { AlertTriangle, ChevronDown, ChevronRight, Loader2, RefreshCw } from 'lucide-react';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { type TranslationKey, useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { ConfluenceImportBatchDto } from '@/types/enterprise-integrations';

const POLL_INTERVAL_MS = 3000;
/** A worker saves progress far more often than this, so silence means it stopped. */
const STALLED_AFTER_MS = 25 * 60 * 1000;

const REASON_KEYS: Record<string, TranslationKey> = {
    rejected: 'enterpriseIntegrations.confluence.reasons.rejected',
    download_failed: 'enterpriseIntegrations.confluence.reasons.downloadFailed',
    missing: 'enterpriseIntegrations.confluence.reasons.missing',
    timed_out: 'enterpriseIntegrations.confluence.reasons.timedOut',
    restricted_source: 'enterpriseIntegrations.confluence.reasons.restrictedSource',
    attachments_incomplete: 'enterpriseIntegrations.confluence.reasons.attachmentsIncomplete',
    comments_unavailable: 'enterpriseIntegrations.confluence.reasons.commentsUnavailable',
    oversized: 'enterpriseIntegrations.confluence.reasons.oversized',
    unreadable: 'enterpriseIntegrations.confluence.reasons.unreadable',
    access_unknown: 'enterpriseIntegrations.confluence.reasons.accessUnknown',
    access_partly_matched: 'enterpriseIntegrations.confluence.reasons.accessPartlyMatched',
    restricted_to_importer: 'enterpriseIntegrations.confluence.reasons.restrictedToImporter',
    edited_here: 'enterpriseIntegrations.confluence.reasons.editedHere',
    no_permission: 'enterpriseIntegrations.confluence.reasons.noPermission',
    change_request_required: 'enterpriseIntegrations.confluence.reasons.changeRequestRequired',
};

const NOTE_KEYS: Record<string, TranslationKey> = {
    archive_without_access: 'enterpriseIntegrations.confluence.reportArchiveAccess',
    archive_without_history: 'enterpriseIntegrations.confluence.reportArchiveHistory',
};

export function isImportRunning(batch: ConfluenceImportBatchDto): boolean {
    return batch.status === 'queued' || batch.status === 'running' || batch.status === 'promoting';
}

export function ConfluenceImportStatus({
    projectId,
    batch,
    canAdminister,
    onChange,
    onFinished,
}: {
    projectId: number;
    batch: ConfluenceImportBatchDto;
    canAdminister: boolean;
    onChange: (batch: ConfluenceImportBatchDto) => void;
    onFinished: () => void;
}) {
    const { t } = useTranslation();
    const [resuming, setResuming] = useState(false);
    const isRunning = isImportRunning(batch);
    const callbacks = useRef({ onChange, onFinished });
    callbacks.current = { onChange, onFinished };

    useEffect(() => {
        if (!isRunning) return;
        let isActive = true;
        let timer: ReturnType<typeof setTimeout> | undefined;
        const poll = async () => {
            const res = await docsRequest<{ batch: ConfluenceImportBatchDto }>(
                'GET',
                `/projects/${projectId}/confluence/imports/${batch.id}`,
            );
            if (!isActive) return;
            if (res.ok && res.data) {
                callbacks.current.onChange(res.data.batch);
                if (!isImportRunning(res.data.batch)) {
                    callbacks.current.onFinished();
                    return;
                }
            }
            timer = setTimeout(() => void poll(), POLL_INTERVAL_MS);
        };
        timer = setTimeout(() => void poll(), POLL_INTERVAL_MS);
        return () => {
            isActive = false;
            clearTimeout(timer);
        };
    }, [isRunning, projectId, batch.id]);

    const resume = async () => {
        setResuming(true);
        const res = await docsRequest<{ batch: ConfluenceImportBatchDto }>(
            'POST',
            `/projects/${projectId}/confluence/imports/${batch.id}/resume`,
            {},
        );
        setResuming(false);
        if (res.ok && res.data) {
            onChange(res.data.batch);
            if (!isImportRunning(res.data.batch)) onFinished();
        } else {
            toast.error(res.message ?? t('errors.serverErrorTitle'));
        }
    };

    const isPromoting = batch.status === 'promoting';
    const total = isPromoting ? batch.pages_imported : (batch.total_pages ?? null);
    const done = isPromoting ? (batch.pages_promoted ?? 0) : batch.pages_imported;
    const percent = total ? Math.min(100, Math.round((done / total) * 100)) : null;
    const isStalled = isRunning && Date.now() - new Date(batch.updated_at).getTime() > STALLED_AFTER_MS;
    const canResume = canAdminister && (batch.status === 'failed' || isStalled);

    if (!isRunning && batch.status !== 'failed' && !batch.report) return null;

    const progressLabel = isPromoting
        ? t('enterpriseIntegrations.confluence.progressPromoting', { done, total: total ?? 0 })
        : total
          ? t('enterpriseIntegrations.confluence.progressReading', { done, total })
          : t('enterpriseIntegrations.confluence.progressReadingUnknown', { done });

    return (
        <div
            className="space-y-3 border-b border-[var(--border-default)] px-4 py-3 text-xs"
            data-testid={`confluence-import-status-${batch.id}`}
        >
            {isRunning && !isStalled && (
                <div className="space-y-1.5" role="status">
                    <div className="flex items-center gap-2 text-[var(--text-primary)]">
                        <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin" />
                        <span className="min-w-0 truncate tabular-nums">{progressLabel}</span>
                    </div>
                    <div
                        role="progressbar"
                        aria-label={progressLabel}
                        aria-valuemin={0}
                        aria-valuemax={100}
                        aria-valuenow={percent ?? undefined}
                        className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]"
                    >
                        <div
                            className={`h-full rounded-full bg-[var(--accent-primary)] ${percent === null ? 'w-1/4 animate-pulse' : ''}`}
                            style={percent === null ? undefined : { width: `${percent}%` }}
                        />
                    </div>
                    <p className="text-[var(--text-muted)]">
                        {t('enterpriseIntegrations.confluence.progressLeaveHint')}
                    </p>
                </div>
            )}

            {(batch.status === 'failed' || isStalled) && (
                <div
                    role="alert"
                    className="flex flex-wrap items-start justify-between gap-2 rounded-md bg-[var(--danger-bg)] px-3 py-2 text-[var(--danger-fg)]"
                >
                    <div className="min-w-0 flex-1 space-y-0.5">
                        <p className="font-medium">
                            {t('enterpriseIntegrations.confluence.importStopped', { count: batch.pages_imported })}
                        </p>
                        {batch.error_message && <p className="break-words">{batch.error_message}</p>}
                    </div>
                    {canResume && (
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            className="h-7 gap-1.5 text-xs"
                            disabled={resuming}
                            onClick={() => void resume()}
                            data-testid={`resume-confluence-import-${batch.id}`}
                        >
                            <RefreshCw className={`h-3 w-3 ${resuming ? 'animate-spin' : ''}`} />
                            {t('enterpriseIntegrations.confluence.resumeImport')}
                        </Button>
                    )}
                </div>
            )}

            {!isRunning && batch.report && <ConfluenceImportReport report={batch.report} />}
        </div>
    );
}

function ConfluenceImportReport({ report }: { report: NonNullable<ConfluenceImportBatchDto['report']> }) {
    const { t } = useTranslation();
    const reason = (code: string) => (REASON_KEYS[code] ? t(REASON_KEYS[code]) : code);
    const macros = Object.entries(report.unsupported_macros);
    const macroCount = macros.reduce((sum, [, count]) => sum + count, 0);
    const notes = report.notes.flatMap((note) => (NOTE_KEYS[note] ? [t(NOTE_KEYS[note])] : []));
    if (report.is_limit_reached) notes.push(t('enterpriseIntegrations.confluence.reportLimitReached'));

    const results = [
        t('enterpriseIntegrations.confluence.reportFiles', { count: report.files_imported }),
        report.pages_created > 0 &&
            t('enterpriseIntegrations.confluence.reportCreated', { count: report.pages_created }),
        report.pages_updated > 0 &&
            t('enterpriseIntegrations.confluence.reportUpdated', { count: report.pages_updated }),
        report.pages_already_imported > 0 &&
            t('enterpriseIntegrations.confluence.reportAlreadyImported', { count: report.pages_already_imported }),
        report.comments_imported > 0 &&
            t('enterpriseIntegrations.confluence.reportComments', { count: report.comments_imported }),
        report.restricted_pages > 0 &&
            t('enterpriseIntegrations.confluence.reportRestricted', { count: report.restricted_pages }),
    ].filter((line): line is string => Boolean(line));

    return (
        <div className="space-y-2" data-testid="confluence-import-report">
            <p className="text-[var(--text-secondary)] tabular-nums">{results.join(' · ')}</p>
            {notes.map((note) => (
                <p key={note} className="text-[var(--text-secondary)]">
                    {note}
                </p>
            ))}
            {!report.is_complete &&
                report.files_not_imported + report.page_issue_count + report.unmatched_people_count > 0 && (
                    <p className="text-[var(--text-muted)]">
                        {t('enterpriseIntegrations.confluence.reportImporterOnly')}
                    </p>
                )}

            <ReportSection
                title={t('enterpriseIntegrations.confluence.reportFilesMissing', { count: report.files_not_imported })}
                count={report.files_not_imported}
                shown={report.files.length}
            >
                {report.files.map((issue, index) => (
                    <ReportRow
                        key={`${issue.page}-${issue.file}-${index}`}
                        title={`${issue.page} / ${issue.file}`}
                        reason={reason(issue.reason)}
                        detail={issue.detail}
                    />
                ))}
            </ReportSection>
            <ReportSection
                title={t('enterpriseIntegrations.confluence.reportPageIssues', { count: report.page_issue_count })}
                count={report.page_issue_count}
                shown={report.pages.length}
            >
                {report.pages.map((issue, index) => (
                    <ReportRow
                        key={`${issue.page}-${issue.reason}-${index}`}
                        title={issue.page}
                        reason={reason(issue.reason)}
                        detail={issue.detail}
                    />
                ))}
            </ReportSection>
            <ReportSection
                title={t('enterpriseIntegrations.confluence.reportMacros', { count: macroCount })}
                count={macroCount}
                shown={macroCount}
            >
                {macros.map(([name, count]) => (
                    <li key={name} className="flex justify-between gap-2">
                        <span className="min-w-0 truncate font-mono">{name}</span>
                        <span className="tabular-nums">{count}</span>
                    </li>
                ))}
            </ReportSection>
            <ReportSection
                title={t('enterpriseIntegrations.confluence.reportPeople', { count: report.unmatched_people_count })}
                count={report.unmatched_people_count}
                shown={report.unmatched_people.length}
            >
                {report.unmatched_people.map((name) => (
                    <li key={name} className="truncate">
                        {name}
                    </li>
                ))}
            </ReportSection>
        </div>
    );
}

function ReportSection({
    title,
    count,
    shown,
    children,
}: {
    title: string;
    count: number;
    shown: number;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    if (count === 0) return null;
    if (shown === 0) {
        return (
            <p className="flex items-center gap-1.5 text-[var(--text-primary)]">
                <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-[var(--warning-fg)]" />
                {title}
            </p>
        );
    }
    return (
        <div>
            <button
                type="button"
                aria-expanded={open}
                onClick={() => setOpen((value) => !value)}
                className="inline-flex cursor-pointer items-center gap-1.5 text-left font-medium text-[var(--text-primary)] hover:underline"
            >
                {open ? (
                    <ChevronDown className="h-3.5 w-3.5 shrink-0" />
                ) : (
                    <ChevronRight className="h-3.5 w-3.5 shrink-0" />
                )}
                <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-[var(--warning-fg)]" />
                <span className="min-w-0">{title}</span>
            </button>
            {open && (
                <ul className="mt-1.5 max-h-60 space-y-1 overflow-y-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2 text-[var(--text-secondary)]">
                    {children}
                    {shown < count && (
                        <li className="text-[var(--text-muted)]">
                            {t('enterpriseIntegrations.confluence.reportMore', { count: count - shown })}
                        </li>
                    )}
                </ul>
            )}
        </div>
    );
}

function ReportRow({ title, reason, detail }: { title: string; reason: string; detail: string | null }) {
    return (
        <li className="min-w-0 break-words">
            <span className="font-medium text-[var(--text-primary)]">{title}</span>: {reason}
            {detail && <span className="text-[var(--text-muted)]"> ({detail})</span>}
        </li>
    );
}
