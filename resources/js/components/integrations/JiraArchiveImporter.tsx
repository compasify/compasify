import { router } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import { FileUp, Upload } from 'lucide-react';
import { type FormEvent, useEffect, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { ImportJobDto } from '@/types/automation';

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
        <div
            className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4"
            data-testid={`import-job-${job.id}`}
        >
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                    <span className="font-mono text-xs text-[var(--text-muted)]">#{job.id}</span>
                    <Badge variant="outline" className="uppercase">
                        {job.source_type === 'jira_json' ? 'Jira JSON' : 'Jira CSV'}
                    </Badge>
                    <Badge
                        variant={
                            job.status === 'completed' ? 'success' : job.status === 'failed' ? 'danger' : 'warning'
                        }
                    >
                        {job.status}
                    </Badge>
                </div>
                <span className="text-xs font-medium text-[var(--text-muted)]">{job.progress_percent}%</span>
            </div>

            <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                <div
                    className="h-full bg-[var(--accent-primary)] transition-all duration-300"
                    style={{ width: `${Math.min(100, Math.max(0, job.progress_percent))}%` }}
                />
            </div>

            <div className="flex flex-wrap gap-4 text-xs text-[var(--text-muted)]">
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
                <pre className="max-h-56 overflow-auto rounded bg-amber-500/10 p-2.5 font-sans text-xs break-words whitespace-pre-wrap text-[var(--text-primary)]">
                    {job.error_log.join('\n')}
                </pre>
            )}
        </div>
    );
}

export function JiraArchiveImporter({ initialJobs }: { initialJobs: ImportJobDto[] }) {
    const { t } = useTranslation();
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
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <FileUp className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('platform.importer.title')}</span>
                    </CardTitle>
                    <CardDescription>{t('platform.importer.subtitle')}</CardDescription>
                </CardHeader>
                <CardContent>
                    <form onSubmit={submit} className="space-y-4">
                        <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
                            <div>
                                <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    {t('platform.importer.sourceType')}
                                </label>
                                <Select
                                    value={sourceType}
                                    onValueChange={(val) => setSourceType(val as 'jira_json' | 'jira_csv')}
                                >
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="jira_json">{t('ui.importerSourceJson')}</SelectItem>
                                        <SelectItem value="jira_csv">{t('ui.importerSourceCsv')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div>
                                <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    {t('platform.importer.fileLabel')}
                                </label>
                                <Input
                                    type="file"
                                    accept=".json,.csv,application/json,text/csv"
                                    onChange={(e) => setFile(e.target.files?.[0] ?? null)}
                                />
                            </div>
                            <div>
                                <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    {t('platform.importer.defaultProjectKey')}
                                </label>
                                <Input
                                    value={defaultProjectKey}
                                    onChange={(e) => setDefaultProjectKey(e.target.value)}
                                    placeholder="IMP"
                                />
                            </div>
                        </div>

                        <div>
                            <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                {t('platform.importer.payloadLabel')}
                            </label>
                            <textarea
                                rows={6}
                                value={payload}
                                onChange={(e) => setPayload(e.target.value)}
                                placeholder='{"projects":[{"key":"LEGACY","name":"Legacy Jira","issues":[...]}]}'
                                className="w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 font-mono text-xs text-[var(--text-primary)]"
                            />
                        </div>

                        <div className="flex justify-end">
                            <Button type="submit" disabled={submitting || (!file && !payload.trim())}>
                                <Upload className="mr-1.5 h-4 w-4" />
                                {t('platform.importer.startImport')}
                            </Button>
                        </div>
                    </form>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle className="text-base">{t('platform.importer.historyTitle')}</CardTitle>
                </CardHeader>
                <CardContent className="space-y-3">
                    {jobs.length === 0 ? (
                        <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                            {t('platform.importer.empty')}
                        </p>
                    ) : (
                        jobs.map((job) => <ImportJobLiveRow key={job.id} job={job} onProgress={handleProgress} />)
                    )}
                </CardContent>
            </Card>
        </div>
    );
}
