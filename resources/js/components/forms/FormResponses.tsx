import { Link } from '@inertiajs/react';
import { Download, Paperclip } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { downloadCsv } from '@/lib/csv';
import type { FormSubmissionDto, ProjectFormDto } from '@/types/views';
import { answerText, orderedAnswers, responseRows } from './formAnswers';
import type { FormMetadata } from './FormFieldCard';

/** The page loads this many of the latest responses. */
const LOADED_LIMIT = 250;

export function FormResponses({
    tabs,
    projectKey,
    forms,
    submissions,
    formFilter,
    onFormFilter,
    metadata,
}: {
    tabs: ReactNode;
    projectKey: string;
    forms: ProjectFormDto[];
    submissions: FormSubmissionDto[];
    formFilter: string;
    onFormFilter: (value: string) => void;
    metadata: FormMetadata;
}) {
    const { t, locale } = useTranslation();
    const search = useProjectSearch();
    const [channel, setChannel] = useState('all');
    const [openId, setOpenId] = useState<number | null>(null);
    const boolLabels = { yes: t('ui.yes'), no: t('ui.no') };
    const formOf = (submission: FormSubmissionDto) => forms.find((form) => form.id === submission.project_form_id);
    const formTitle = (submission: FormSubmissionDto) => formOf(submission)?.title ?? `#${submission.project_form_id}`;
    const sentAt = (submission: FormSubmissionDto) =>
        new Date(submission.created_at).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' });
    const channelName = (submission: FormSubmissionDto) =>
        t(submission.channel === 'public' ? 'views.forms.channelPublic' : 'views.forms.channelInternal');

    const visible = submissions.filter(
        (submission) =>
            (formFilter === 'all' || String(submission.project_form_id) === formFilter) &&
            (channel === 'all' || submission.channel === channel) &&
            search.matches(
                submission.issue_key,
                submission.submitter_name,
                submission.submitter_email,
                formTitle(submission),
                ...orderedAnswers(submission, formOf(submission)).map((answer) =>
                    answerText(answer.key, answer.value, metadata, boolLabels),
                ),
            ),
    );
    const open = submissions.find((submission) => submission.id === openId);

    const exportCsv = () =>
        downloadCsv(
            `${projectKey}-form-responses.csv`,
            responseRows(visible, forms, metadata, boolLabels, {
                fixed: [
                    t('ui.colIssue'),
                    t('views.forms.tabs.forms'),
                    t('views.forms.channel'),
                    t('views.forms.senderName'),
                    t('views.forms.senderEmail'),
                    t('views.forms.attachments'),
                    t('views.forms.sentAt'),
                ],
                answers: t('views.forms.answers'),
            }),
        );

    const filter = (value: string, onChange: (next: string) => void, label: string, options: [string, string][]) => (
        <Select value={value} onValueChange={onChange}>
            <SelectTrigger className="h-8 w-44 text-[13px]" aria-label={label}>
                <SelectValue />
            </SelectTrigger>
            <SelectContent>
                {options.map(([key, name]) => (
                    <SelectItem key={key} value={key}>
                        {name}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );

    return (
        <div className="space-y-4">
            <div className="flex flex-wrap items-center gap-2">
                {tabs}
                {submissions.length > 0 && (
                    <>
                        <div>
                            <ProjectSearch {...search.controls} />
                        </div>
                        {filter(formFilter, onFormFilter, t('views.forms.tabs.forms'), [
                            ['all', t('views.forms.allForms')],
                            ...forms.map((form): [string, string] => [String(form.id), form.title]),
                        ])}
                        {filter(channel, setChannel, t('views.forms.channel'), [
                            ['all', t('views.forms.allChannels')],
                            ['internal', t('views.forms.channelInternal')],
                            ['public', t('views.forms.channelPublic')],
                        ])}
                        <Button
                            size="sm"
                            variant="outline"
                            className="ml-auto"
                            disabled={visible.length === 0}
                            onClick={exportCsv}
                        >
                            <Download className="size-3.5" />
                            {t('views.forms.exportCsv')}
                        </Button>
                    </>
                )}
            </div>

            {submissions.length === 0 ? (
                <EmptyState title={t('views.forms.noSubmissions')} description={t('views.forms.noSubmissionsDesc')} />
            ) : visible.length === 0 ? (
                <EmptyState variant="filters" title={t('common.noResults')} />
            ) : (
                <div className="overflow-x-auto rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)]">
                    <table className="w-full min-w-[640px] text-left text-[13px]">
                        <thead className="border-b border-[var(--border-default)] bg-[var(--bg-subtle)] text-xs text-[var(--text-secondary)]">
                            <tr>
                                {(
                                    [
                                        'views.forms.tabs.forms',
                                        'views.forms.sender',
                                        'views.forms.createdWork',
                                        'views.forms.sentAt',
                                    ] as const
                                ).map((key) => (
                                    <th key={key} className="px-4 py-2 font-semibold">
                                        {t(key)}
                                    </th>
                                ))}
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-[var(--border-subtle)]">
                            {visible.map((submission) => (
                                <tr
                                    key={submission.id}
                                    onClick={() => setOpenId(submission.id)}
                                    className="cursor-pointer hover:bg-[var(--bg-hover)]"
                                    data-testid={`form-response-${submission.id}`}
                                >
                                    <td className="px-4 py-2.5">
                                        <div className="flex items-center gap-2">
                                            <button
                                                type="button"
                                                className="cursor-pointer truncate rounded text-left font-medium focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                                                aria-label={`${t('views.forms.viewResponse')}: ${formTitle(submission)}`}
                                            >
                                                {formTitle(submission)}
                                            </button>
                                            <Badge>{channelName(submission)}</Badge>
                                            {submission.attachment_count > 0 && (
                                                <span
                                                    className="inline-flex items-center gap-1 text-xs text-[var(--text-muted)]"
                                                    title={t('views.forms.attachments')}
                                                >
                                                    <Paperclip className="size-3" />
                                                    {submission.attachment_count}
                                                </span>
                                            )}
                                        </div>
                                    </td>
                                    <td className="px-4 py-2.5">
                                        {submission.submitter_name ||
                                            submission.submitter_email ||
                                            t('views.forms.anonymous')}
                                        {submission.submitter_name && submission.submitter_email && (
                                            <span className="block text-xs text-[var(--text-muted)]">
                                                {submission.submitter_email}
                                            </span>
                                        )}
                                    </td>
                                    <td className="px-4 py-2.5">
                                        {submission.issue_key ? (
                                            <Link
                                                href={`/browse/${submission.issue_key}`}
                                                onClick={(event) => event.stopPropagation()}
                                                className="font-medium text-[var(--accent-fg)] hover:underline"
                                            >
                                                {submission.issue_key}
                                            </Link>
                                        ) : (
                                            '—'
                                        )}
                                    </td>
                                    <td className="px-4 py-2.5 whitespace-nowrap text-[var(--text-muted)]">
                                        {sentAt(submission)}
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            )}
            {submissions.length >= LOADED_LIMIT && (
                <p className="text-xs text-[var(--text-muted)]">{t('views.forms.latestOnly', { n: LOADED_LIMIT })}</p>
            )}

            <Dialog open={Boolean(open)} onOpenChange={(isOpen) => !isOpen && setOpenId(null)}>
                {open && (
                    <DialogContent
                        className="max-w-xl"
                        header={
                            <DialogHeader>
                                <DialogTitle>{formTitle(open)}</DialogTitle>
                                <DialogDescription>
                                    {[
                                        open.submitter_name || open.submitter_email || t('views.forms.anonymous'),
                                        channelName(open),
                                        sentAt(open),
                                    ].join(' · ')}
                                </DialogDescription>
                            </DialogHeader>
                        }
                    >
                        <dl className="divide-y divide-[var(--border-subtle)]">
                            {orderedAnswers(open, formOf(open)).map((answer) => (
                                <div key={answer.key} className="space-y-0.5 py-2.5">
                                    <dt className="text-xs text-[var(--text-muted)]">{answer.label}</dt>
                                    <dd className="text-sm wrap-anywhere whitespace-pre-wrap">
                                        {answerText(answer.key, answer.value, metadata, boolLabels) || '—'}
                                    </dd>
                                </div>
                            ))}
                        </dl>
                        {open.issue_key && (
                            <div className="flex justify-end pt-3">
                                <Button asChild size="sm">
                                    <Link href={`/browse/${open.issue_key}`}>
                                        {t('views.forms.viewCreatedIssue', { key: open.issue_key })}
                                    </Link>
                                </Button>
                            </div>
                        )}
                    </DialogContent>
                )}
            </Dialog>
        </div>
    );
}
