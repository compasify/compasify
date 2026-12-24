import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, BookOpen, Check, Copy, Pencil, Save, Sparkles } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { IssueTypeIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { MergeRequestBadge } from '@/components/issues/MergeRequestBadge';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { IssueTypeDto, MergeRequestSummary, StatusCategory, VersionDto } from '@/types/issue';
import type { ConfluenceInstanceDto, ConfluenceSpaceMappingDto } from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

interface ReleaseIssueItem {
    id: number;
    key: string;
    summary: string;
    status_name: string;
    status_category: StatusCategory;
    priority_name: string;
    assignee: Pick<UserSummary, 'id' | 'name'> | null;
    merge_requests: MergeRequestSummary[];
}

interface ReleaseNoteGroup {
    issue_type: IssueTypeDto;
    issues: ReleaseIssueItem[];
}

export default function ReleaseShow({
    project,
    version,
    lead,
    members = [],
    progress,
    issues,
    releaseNotes,
    canAdminister,
    confluenceInstances = [],
    confluenceSpaceMappings = [],
}: {
    project: Project;
    version: VersionDto;
    lead?: Pick<UserSummary, 'id' | 'name'> | null;
    members?: Pick<UserSummary, 'id' | 'name'>[];
    progress: { total: number; to_do: number; in_progress: number; done: number };
    issues: ReleaseIssueItem[];
    releaseNotes: ReleaseNoteGroup[];
    canAdminister: boolean;
    confluenceInstances?: ConfluenceInstanceDto[];
    confluenceSpaceMappings?: ConfluenceSpaceMappingDto[];
}) {
    const { t } = useTranslation();
    const [copied, setCopied] = useState(false);
    const [notesDraft, setNotesDraft] = useState(version.release_notes ?? '');
    const [editingNotes, setEditingNotes] = useState(false);
    const [savingNotes, setSavingNotes] = useState(false);
    const [creatingDoc, setCreatingDoc] = useState(false);
    const [editOpen, setEditOpen] = useState(false);
    const [editName, setEditName] = useState(version.name);
    const [editDescription, setEditDescription] = useState(version.description ?? '');
    const [editStartDate, setEditStartDate] = useState(version.start_date ?? '');
    const [editReleaseDate, setEditReleaseDate] = useState(version.release_date ?? '');
    const [editLeadId, setEditLeadId] = useState(version.lead_id ? String(version.lead_id) : 'none');
    const [savingVersion, setSavingVersion] = useState(false);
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

    const buildGeneratedMarkdown = () => {
        const lines: string[] = [`# ${project.name} - ${version.name}`, ''];
        if (version.description) lines.push(version.description, '');
        for (const group of releaseNotes) {
            lines.push(`## ${group.issue_type.name}`);
            for (const iss of group.issues) {
                lines.push(`- **${iss.key}** ${iss.summary} (${iss.status_name})`);
            }
            lines.push('');
        }
        return lines.join('\n').trim();
    };

    const copyMarkdown = async () => {
        const content = notesDraft.trim() || buildGeneratedMarkdown();
        try {
            await navigator.clipboard.writeText(content);
            setCopied(true);
            setTimeout(() => setCopied(false), 1800);
        } catch {
            toast.error(t('projectUi.copyFailed'));
        }
    };

    const saveReleaseNotes = () => {
        setSavingNotes(true);
        router.patch(
            `/projects/${project.id}/releases/${version.id}`,
            { release_notes: notesDraft.trim() || null },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setEditingNotes(false);
                    toast.success(t('agile.releases.notesSaved'));
                },
                onFinish: () => setSavingNotes(false),
            },
        );
    };

    const saveVersionDetails = (e: React.FormEvent) => {
        e.preventDefault();
        if (!editName.trim() || savingVersion) return;
        setSavingVersion(true);
        router.patch(
            `/projects/${project.id}/releases/${version.id}`,
            {
                name: editName.trim(),
                description: editDescription.trim() || null,
                start_date: editStartDate || null,
                release_date: editReleaseDate || null,
                lead_id: editLeadId === 'none' ? null : Number(editLeadId),
            },
            {
                preserveScroll: true,
                onSuccess: () => setEditOpen(false),
                onFinish: () => setSavingVersion(false),
            },
        );
    };

    const createNativeDoc = () => {
        if (creatingDoc) return;
        setCreatingDoc(true);
        const markdown = notesDraft.trim() || buildGeneratedMarkdown();
        router.post(
            `/projects/${project.id}/docs`,
            {
                title: `${project.key} — ${version.name} ${t('agile.releases.releaseNotes')}`,
                content_markdown: markdown,
            } as never,
            {
                onFinish: () => setCreatingDoc(false),
            },
        );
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
                        {lead && (
                            <p className="text-sm text-[var(--text-secondary)]">
                                {t('agile.releases.lead')}: {lead.name}
                            </p>
                        )}
                    </div>

                    {canAdminister && (
                        <div className="flex items-center gap-2">
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => {
                                    setEditName(version.name);
                                    setEditDescription(version.description ?? '');
                                    setEditStartDate(version.start_date ?? '');
                                    setEditReleaseDate(version.release_date ?? '');
                                    setEditLeadId(version.lead_id ? String(version.lead_id) : 'none');
                                    setEditOpen(true);
                                }}
                                className="gap-1.5"
                            >
                                <Pencil className="h-3.5 w-3.5" />
                                <span>{t('common.edit')}</span>
                            </Button>
                            {version.status !== 'released' && (
                                <Button
                                    type="button"
                                    size="sm"
                                    onClick={() =>
                                        router.patch(`/projects/${project.id}/releases/${version.id}`, {
                                            status: 'released',
                                        })
                                    }
                                >
                                    {t('agile.releases.markReleased')}
                                </Button>
                            )}
                        </div>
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
                        <div className="flex flex-wrap gap-4 text-xs text-[var(--text-muted)]">
                            <span>{t('ui.statusToDoCount', { count: progress.to_do })}</span>
                            <span>{t('ui.statusInProgressCount', { count: progress.in_progress })}</span>
                            <span>{t('ui.statusDoneCount', { count: progress.done })}</span>
                            <Link
                                href={`/projects/${project.id}/issues?fix_version_id=${version.id}`}
                                className="text-[var(--accent-fg)] hover:underline"
                            >
                                {t('agile.openInList')}
                            </Link>
                        </div>
                    </CardContent>
                </Card>

                {/* Generated Release Notes */}
                <Card data-testid="release-notes-card">
                    <CardHeader className="flex flex-wrap items-center justify-between gap-2 py-3 px-4 border-b border-[var(--border-default)]">
                        <CardTitle className="text-base">{t('agile.releases.releaseNotes')}</CardTitle>
                        <div className="flex flex-wrap items-center gap-2">
                            {canAdminister && (
                                <>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        onClick={() => setEditingNotes((v) => !v)}
                                        className="gap-1.5"
                                    >
                                        <Pencil className="h-3.5 w-3.5" />
                                        <span>{editingNotes ? t('common.cancel') : t('common.edit')}</span>
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        disabled={creatingDoc}
                                        onClick={createNativeDoc}
                                        className="gap-1.5"
                                    >
                                        <DocsLineIcon className="h-3.5 w-3.5" />
                                        <span>{t('agile.releases.createDoc')}</span>
                                    </Button>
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
                                </>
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
                        {editingNotes && canAdminister ? (
                            <div className="space-y-2.5">
                                <div className="flex items-center justify-between">
                                    <Label className="text-xs text-[var(--text-muted)]">
                                        {t('agile.releases.customNotesLabel')}
                                    </Label>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="h-7 gap-1 text-xs"
                                        onClick={() => setNotesDraft(buildGeneratedMarkdown())}
                                    >
                                        <Sparkles className="h-3.5 w-3.5" />
                                        <span>{t('agile.releases.generateFromIssues')}</span>
                                    </Button>
                                </div>
                                <Textarea
                                    value={notesDraft}
                                    onChange={(e) => setNotesDraft(e.target.value)}
                                    rows={10}
                                    className="font-mono text-xs"
                                    placeholder={t('agile.releases.customNotesPlaceholder')}
                                />
                                <div className="flex justify-end gap-2">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        onClick={() => {
                                            setNotesDraft(version.release_notes ?? '');
                                            setEditingNotes(false);
                                        }}
                                    >
                                        {t('common.cancel')}
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        disabled={savingNotes}
                                        onClick={saveReleaseNotes}
                                        className="gap-1.5"
                                    >
                                        <Save className="h-3.5 w-3.5" />
                                        <span>{savingNotes ? t('common.saving') : t('common.save')}</span>
                                    </Button>
                                </div>
                            </div>
                        ) : version.release_notes ? (
                            <pre className="whitespace-pre-wrap rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 font-sans text-sm text-[var(--text-primary)]">
                                {version.release_notes}
                            </pre>
                        ) : null}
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
                                        <th className="px-4 py-2.5">{t('issues.mergeRequests')}</th>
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
                                            <td className="px-4 py-2.5">
                                                <span className="flex flex-wrap gap-1">
                                                    {iss.merge_requests.map((request) => (
                                                        <a
                                                            key={request.url}
                                                            href={request.url}
                                                            target="_blank"
                                                            rel="noreferrer"
                                                            aria-label={request.title}
                                                        >
                                                            <MergeRequestBadge request={request} />
                                                        </a>
                                                    ))}
                                                </span>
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

            <Dialog open={editOpen} onOpenChange={setEditOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>
                            {t('common.edit')} — {version.name}
                        </DialogTitle>
                    </DialogHeader>
                    <form onSubmit={saveVersionDetails} className="space-y-3 text-xs">
                        <div className="space-y-1">
                            <Label>{t('common.name')}</Label>
                            <Input value={editName} onChange={(e) => setEditName(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('issues.description')}</Label>
                            <Textarea
                                value={editDescription}
                                onChange={(e) => setEditDescription(e.target.value)}
                                rows={3}
                            />
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                            <div className="space-y-1">
                                <Label>{t('issues.startDate')}</Label>
                                <Input
                                    type="date"
                                    value={editStartDate}
                                    onChange={(e) => setEditStartDate(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('agile.releases.releaseDate')}</Label>
                                <Input
                                    type="date"
                                    value={editReleaseDate}
                                    onChange={(e) => setEditReleaseDate(e.target.value)}
                                />
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('agile.releases.lead')}</Label>
                            <Select value={editLeadId} onValueChange={setEditLeadId}>
                                <SelectTrigger className="h-8 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="none">{t('common.none')}</SelectItem>
                                    {members.map((m) => (
                                        <SelectItem key={m.id} value={String(m.id)}>
                                            {m.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" size="sm" variant="ghost" onClick={() => setEditOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" size="sm" disabled={savingVersion || !editName.trim()}>
                                {savingVersion ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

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
