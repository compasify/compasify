import { router } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import { useId, type FormEvent, useEffect, useState } from 'react';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { ImportJobDto } from '@/types/automation';
import { Upload } from 'lucide-react';
import {
    SettingsBody,
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsFooter,
    SettingsNote,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { stateLabel } from '@/components/integrations/ConnectionParts';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { Input } from '@/components/ui/input';

interface ImportProgressPayload {
    import_job_id: number;
    status: ImportJobDto['status'];
    progress_percent: number;
    summary: ImportJobDto['summary'];
}

function ImportJobLiveRow({
    job,
    onProgress,
}: {
    job: ImportJobDto;
    onProgress: (payload: ImportProgressPayload) => void;
}) {
    const { t } = useTranslation();
    useEcho<ImportProgressPayload>(`imports.${job.id}`, '.import.progress', (payload) => {
        onProgress(payload);
        if (payload.status === 'completed' || payload.status === 'failed') {
            router.reload({ only: ['importJobs'] });
        }
    });

    const summary = job.summary ?? {};

    return (
        <li className="space-y-2.5 px-5 py-3.5" data-testid={`import-job-${job.id}`}>
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2 text-sm font-medium text-[var(--text-primary)]">
                    <span>
                        #{job.id} · {job.source_type === 'jira_json' ? 'Jira JSON' : 'Jira CSV'}
                    </span>
                    <Badge
                        variant={
                            job.status === 'completed' ? 'success' : job.status === 'failed' ? 'danger' : 'warning'
                        }
                    >
                        {stateLabel(t, job.status)}
                    </Badge>
                </div>
                <span className="text-xs text-[var(--text-muted)] tabular-nums">{job.progress_percent}%</span>
            </div>

            <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                <div
                    className="h-full bg-[var(--accent-primary)] transition-all duration-300"
                    style={{ width: `${Math.min(100, Math.max(0, job.progress_percent))}%` }}
                />
            </div>

            <div className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-[var(--text-muted)]">
                <span>
                    {t('ui.importerProjectsCreated')} {summary.projects_created ?? 0}
                </span>
                <span>
                    {t('ui.importerProjectsReused')} {summary.projects_reused ?? 0}
                </span>
                <span>
                    {t('ui.importerUsersCreated')} {summary.users_created ?? 0}
                </span>
                <span>
                    {t('ui.importerIssuesImported')} {summary.issues_imported ?? 0}
                </span>
                <span>
                    {t('ui.importerComments')} {summary.comments_imported ?? 0}
                </span>
                <span>
                    {t('ui.importerLinks')} {summary.links_imported ?? 0}
                </span>
                <span>
                    {t('ui.importerAttachments')} {summary.attachments_imported ?? 0}
                </span>
            </div>

            {Array.isArray(job.error_log) && job.error_log.length > 0 && (
                <SettingsNote tone="warning" className="max-h-56 overflow-auto whitespace-pre-wrap wrap-anywhere">
                    {job.error_log.join('\n')}
                </SettingsNote>
            )}
        </li>
    );
}

export function JiraArchiveImporter({ initialJobs }: { initialJobs: ImportJobDto[] }) {
    const { t } = useTranslation();
    const id = useId();
    const [jobs, setJobs] = useState<ImportJobDto[]>(initialJobs);
    const [sourceType, setSourceType] = useState<'jira_json' | 'jira_csv'>('jira_json');
    const [file, setFile] = useState<File | null>(null);
    const [payload, setPayload] = useState('');
    const [defaultProjectKey, setDefaultProjectKey] = useState('');
    const [submitting, setSubmitting] = useState(false);

    useEffect(() => {
        setJobs(initialJobs);
    }, [initialJobs]);

    const handleProgress = (update: ImportProgressPayload) => {
        setJobs((prev) =>
            prev.map((j) =>
                j.id === update.import_job_id
                    ? {
                          ...j,
                          status: update.status,
                          progress_percent: update.progress_percent,
                          summary: update.summary,
                      }
                    : j,
            ),
        );
    };

    const submit = (e: FormEvent) => {
        e.preventDefault();
        setSubmitting(true);

        const formData = new FormData();
        formData.append('source_type', sourceType);
        if (file) {
            formData.append('file', file);
        } else if (payload.trim()) {
            formData.append('payload', payload);
        }
        if (defaultProjectKey.trim()) {
            formData.append(
                'mapping_config_json',
                JSON.stringify({ default_project_key: defaultProjectKey.trim().toUpperCase() }),
            );
        }

        router.post('/admin/importer', formData, {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => {
                setFile(null);
                setPayload('');
                router.reload({ only: ['importJobs'] });
            },
            onFinish: () => setSubmitting(false),
        });
    };

    return (
        <div className="space-y-6" data-testid="jira-archive-importer">
            <SettingsCard title={t('platform.importer.title')} description={t('platform.importer.subtitle')}>
                <form onSubmit={submit}>
                    <SettingsBody>
                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField id={`${id}-format`} label={t('platform.importer.sourceType')}>
                                <Select
                                    value={sourceType}
                                    onValueChange={(val) => setSourceType(val as 'jira_json' | 'jira_csv')}
                                >
                                    <SelectTrigger id={`${id}-format`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="jira_json">{t('ui.importerSourceJson')}</SelectItem>
                                        <SelectItem value="jira_csv">{t('ui.importerSourceCsv')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                            <SettingsField id={`${id}-project`} label={t('platform.importer.defaultProjectKey')}>
                                <Input
                                    id={`${id}-project`}
                                    value={defaultProjectKey}
                                    onChange={(e) => setDefaultProjectKey(e.target.value)}
                                    placeholder="IMP"
                                />
                            </SettingsField>
                        </div>
                        <SettingsField id={`${id}-file`} label={t('platform.importer.fileLabel')}>
                            <Input
                                id={`${id}-file`}
                                type="file"
                                accept=".json,.csv,application/json,text/csv"
                                onChange={(e) => setFile(e.target.files?.[0] ?? null)}
                            />
                        </SettingsField>
                        <SettingsField id={`${id}-payload`} label={t('platform.importer.payloadLabel')}>
                            <Textarea
                                id={`${id}-payload`}
                                rows={6}
                                value={payload}
                                onChange={(e) => setPayload(e.target.value)}
                                placeholder='{"projects":[{"key":"LEGACY","name":"Legacy Jira","issues":[...]}]}'
                                className="font-mono text-xs"
                            />
                        </SettingsField>
                    </SettingsBody>
                    <SettingsFooter>
                        <Button
                            type="submit"
                            size="sm"
                            className="max-sm:h-11"
                            disabled={submitting || (!file && !payload.trim())}
                        >
                            <Upload className="mr-1.5 h-4 w-4" />
                            {t('platform.importer.startImport')}
                        </Button>
                    </SettingsFooter>
                </form>
            </SettingsCard>

            <SettingsCard title={t('platform.importer.historyTitle')} count={jobs.length > 0 ? jobs.length : undefined}>
                {jobs.length === 0 ? (
                    <SettingsEmpty>{t('platform.importer.empty')}</SettingsEmpty>
                ) : (
                    <SettingsRows>
                        {jobs.map((job) => (
                            <ImportJobLiveRow key={job.id} job={job} onProgress={handleProgress} />
                        ))}
                    </SettingsRows>
                )}
            </SettingsCard>
        </div>
    );
}
