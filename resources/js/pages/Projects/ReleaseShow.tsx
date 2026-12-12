import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, BookOpen, Check, Copy } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { IssueTypeIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { IssueTypeDto, StatusCategory, VersionDto } from '@/types/issue';
import type { ConfluenceInstanceDto, ConfluenceSpaceMappingDto } from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';

interface ReleaseIssueItem {
    id: number;
    key: string;
    summary: string;
    status_name: string;
    status_category: StatusCategory;
    priority_name: string;
    assignee: UserSummary | null;
}

interface ReleaseNoteGroup {
    issue_type: IssueTypeDto;
    issues: ReleaseIssueItem[];
}

export default function ReleaseShow({
    project,
    version,
    progress,
    issues,
    releaseNotes,
    canAdminister,
    confluenceInstances = [],
    confluenceSpaceMappings = [],
}: {
    project: Project;
    version: VersionDto;
    progress: { total: number; to_do: number; in_progress: number; done: number };
    issues: ReleaseIssueItem[];
    releaseNotes: ReleaseNoteGroup[];
    canAdminister: boolean;
    confluenceInstances?: ConfluenceInstanceDto[];
    confluenceSpaceMappings?: ConfluenceSpaceMappingDto[];
}) {
    const { t } = useTranslation();
    const [copied, setCopied] = useState(false);
    const [publishOpen, setPublishOpen] = useState(false);
    const [pubInstanceId, setPubInstanceId] = useState(
        confluenceSpaceMappings[0]?.confluence_instance_id
            ? String(confluenceSpaceMappings[0].confluence_instance_id)
            : confluenceInstances[0]?.id
              ? String(confluenceInstances[0].id)
              : '',
    );
    const [pubSpaceKey, setPubSpaceKey] = useState(confluenceSpaceMappings[0]?.space_key ?? '');
    const [pubTitle, setPubTitle] = useState(`${project.key} — ${version.name} Release Notes`);
    const [publishing, setPublishing] = useState(false);
    const [publishError, setPublishError] = useState<string | null>(null);

    const copyMarkdown = () => {
        const lines: string[] = [`# ${project.name} - ${version.name}`, ''];
        if (version.description) lines.push(version.description, '');
        for (const group of releaseNotes) {
            lines.push(`## ${group.issue_type.name}`);
            for (const iss of group.issues) {
                lines.push(`- **${iss.key}** ${iss.summary} (${iss.status_name})`);
            }
            lines.push('');
        }
        void navigator.clipboard?.writeText(lines.join('\n'));
        setCopied(true);
        setTimeout(() => setCopied(false), 1800);
    };

    const donePct = progress.total > 0 ? Math.round((progress.done / progress.total) * 100) : 0;

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${version.name}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="space-y-1">
                        <Link
                            href={`/projects/${project.id}/releases`}
                            className="inline-flex items-center gap-1 text-xs text-[var(--text-muted)] hover:underline"
                        >
                            <ArrowLeft className="h-3.5 w-3.5" />
                            <span>{t('agile.releases.title')}</span>
                        </Link>
                        <div className="flex items-center gap-2.5">
                            <h1 className="text-2xl font-bold tracking-tight" data-testid="release-detail-title">
                                {version.name}
                            </h1>
                            <Badge variant={version.status === 'released' ? 'success' : 'primary'}>
                                {version.status}
                            </Badge>
                        </div>
                        {version.description && (
                            <p className="text-sm text-[var(--text-muted)]">{version.description}</p>
                        )}
                    </div>

                    {canAdminister && version.status !== 'released' && (
                        <Button
                            type="button"
                            size="sm"
                            onClick={() =>
                                router.patch(`/projects/${project.id}/releases/${version.id}`, { status: 'released' })
                            }
                        >
                            {t('agile.releases.markReleased')}
                        </Button>
                    )}
                </div>

                {/* Progress summary */}
                <Card>
                    <CardContent className="p-4 space-y-3">
                        <div className="flex items-center justify-between text-xs">
                            <span className="font-semibold">{t('agile.releases.progress')}</span>
                            <span className="text-[var(--text-muted)]">
                                {progress.done} / {progress.total} ({donePct}%)
                            </span>
                        </div>
                        <div className="h-2.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)] flex">
                            <div
                                className="h-full bg-[#1F845A]"
                                style={{
                                    width: `${progress.total > 0 ? (progress.done / progress.total) * 100 : 0}%`,
                                }}
                            />
                            <div
                                className="h-full bg-[#0C66E4]"
                                style={{
                                    width: `${progress.total > 0 ? (progress.in_progress / progress.total) * 100 : 0}%`,
                                }}
                            />
                        </div>
                        <div className="flex gap-4 text-xs text-[var(--text-muted)]">
                            <span>{t('ui.statusToDoCount', { count: progress.to_do })}</span>
                            <span>{t('ui.statusInProgressCount', { count: progress.in_progress })}</span>
                            <span>{t('ui.statusDoneCount', { count: progress.done })}</span>
                        </div>
                    </CardContent>
                </Card>

                {/* Generated Release Notes */}
                <Card data-testid="release-notes-card">
                    <CardHeader className="flex flex-row items-center justify-between py-3 px-4 border-b border-[var(--border-default)]">
                        <CardTitle className="text-base">{t('agile.releases.releaseNotes')}</CardTitle>
                        <div className="flex items-center gap-2">
                            {canAdminister && (
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => {
                                        setPublishError(null);
                                        setPublishOpen(true);
                                    }}
                                    data-testid="publish-release-confluence-btn"
                                    className="gap-1.5"
                                >
                                    <BookOpen className="h-3.5 w-3.5" />
                                    <span>{t('enterpriseIntegrations.confluence.publishReleaseNotes')}</span>
                                </Button>
                            )}
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={copyMarkdown}
                                className="gap-1.5"
                            >
                                {copied ? (
                                    <Check className="h-3.5 w-3.5 text-[#1F845A]" />
                                ) : (
                                    <Copy className="h-3.5 w-3.5" />
                                )}
                                <span>{copied ? t('common.copied') : t('agile.releases.copyMarkdown')}</span>
                            </Button>
                        </div>
                    </CardHeader>
                    <CardContent className="p-4 space-y-4">
                        {releaseNotes.length === 0 ? (
                            <p className="text-sm text-[var(--text-muted)]">{t('common.noResults')}</p>
                        ) : (
                            releaseNotes.map((group) => (
                                <div key={group.issue_type.id} className="space-y-1.5">
                                    <h3 className="flex items-center gap-2 text-xs font-bold uppercase tracking-wider text-[var(--text-secondary)]">
                                        <IssueTypeIcon
                                            slug={group.issue_type.slug}
                                            icon={group.issue_type.icon}
                                            color={group.issue_type.color}
                                            size={13}
                                        />
                                        <span>
                                            {group.issue_type.name} ({group.issues.length})
                                        </span>
                                    </h3>
                                    <ul className="space-y-1 pl-4 text-sm">
                                        {group.issues.map((iss) => (
                                            <li key={iss.id} className="flex items-center gap-2">
                                                <Link
                                                    href={`/browse/${iss.key}`}
                                                    className="font-mono text-xs font-semibold text-[var(--accent-fg)] hover:underline"
                                                >
                                                    [{iss.key}]
                                                </Link>
                                                <span>{iss.summary}</span>
                                                <StatusBadge
                                                    name={iss.status_name}
                                                    category={iss.status_category}
                                                    className="text-[10px]"
                                                />
                                            </li>
                                        ))}
                                    </ul>
                                </div>
                            ))
                        )}
                    </CardContent>
                </Card>

                {/* Issues table */}
                {issues.length > 0 && (
                    <Card className="overflow-hidden">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('ui.colKey')}</th>
                                        <th className="px-4 py-2.5">{t('globalCreate.summaryLabel')}</th>
                                        <th className="px-4 py-2.5">{t('issues.status')}</th>
                                        <th className="px-4 py-2.5">{t('issues.assignee')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {issues.map((iss) => (
                                        <tr key={iss.id}>
                                            <td className="px-4 py-2.5 font-mono text-xs font-semibold">
                                                <Link
                                                    href={`/browse/${iss.key}`}
                                                    className="text-[var(--accent-fg)] hover:underline"
                                                >
                                                    {iss.key}
                                                </Link>
                                            </td>
                                            <td className="px-4 py-2.5">{iss.summary}</td>
                                            <td className="px-4 py-2.5">
                                                <StatusBadge
                                                    name={iss.status_name}
                                                    category={iss.status_category}
                                                    className="text-[10px]"
                                                />
                                            </td>
                                            <td className="px-4 py-2.5 text-xs text-[var(--text-muted)]">
                                                {iss.assignee?.name ?? t('globalCreate.unassigned')}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    </Card>
                )}
            </div>

            <Dialog open={publishOpen} onOpenChange={setPublishOpen}>
                <DialogContent className="max-w-md" data-testid="publish-release-confluence-modal">
                    <DialogHeader>
                        <DialogTitle>{t('enterpriseIntegrations.confluence.publishReleaseNotesTitle')}</DialogTitle>
                    </DialogHeader>
                    <form
                        onSubmit={(e) => {
                            e.preventDefault();
                            setPublishing(true);
                            setPublishError(null);
                            router.post(
                                `/projects/${project.id}/releases/${version.id}/confluence/release-notes`,
                                {
                                    ...(pubInstanceId ? { confluence_instance_id: Number(pubInstanceId) } : {}),
                                    ...(pubSpaceKey.trim() ? { space_key: pubSpaceKey.trim() } : {}),
                                    title: pubTitle.trim() || undefined,
                                },
                                {
                                    preserveScroll: true,
                                    onFinish: () => setPublishing(false),
                                    onSuccess: () => setPublishOpen(false),
                                    onError: (errors) => {
                                        const first = Object.values(errors)[0];
                                        const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
                                        setPublishError(msg);
                                        toast.error(msg);
                                    },
                                },
                            );
                        }}
                        className="space-y-4"
                    >
                        {publishError && (
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {publishError}
                            </div>
                        )}
                        {confluenceInstances.length > 0 && (
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.confluence.instanceLabel')}</Label>
                                <Select value={pubInstanceId} onValueChange={setPubInstanceId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {confluenceInstances.map((inst) => (
                                            <SelectItem key={inst.id} value={String(inst.id)}>
                                                {inst.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}
                        <div className="space-y-1">
                            <Label>
                                {t('enterpriseIntegrations.confluence.spaceKey')} ({t('common.optional')})
                            </Label>
                            <Input
                                value={pubSpaceKey}
                                onChange={(e) => setPubSpaceKey(e.target.value)}
                                placeholder="ENG"
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.confluence.pageTitle')}</Label>
                            <Input value={pubTitle} onChange={(e) => setPubTitle(e.target.value)} />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setPublishOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={publishing} data-testid="publish-release-confluence-submit">
                                {publishing
                                    ? t('common.saving')
                                    : t('enterpriseIntegrations.confluence.publishReleaseNotes')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
