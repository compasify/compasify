import { Link, router } from '@inertiajs/react';
import {
    Check,
    Copy,
    Globe,
    History,
    ListChecks,
    Lock,
    Maximize2,
    MessageSquarePlus,
    Minimize2,
    Plus,
    Share2,
    Shield,
    Star,
    Trash2,
    UserPlus,
    Zap,
} from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { ProjectChatButton } from '@/components/chat/ProjectChatButton';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { useProjectFullscreen } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import type { Project, ProjectAccessLevel, ProjectFeedbackCategory, ProjectShareData } from '@/types/org';

export function ProjectHeaderActions({ project, canAdminister }: { project: Project; canAdminister: boolean }) {
    const { t } = useTranslation();
    const { isFullscreen, toggleFullscreen } = useProjectFullscreen();

    // Share Modal state
    const [shareOpen, setShareOpen] = useState(false);
    const [shareData, setShareData] = useState<ProjectShareData | null>(null);
    const [shareLoading, setShareLoading] = useState(false);
    const [accessUpdating, setAccessUpdating] = useState(false);
    const [copiedLink, setCopiedLink] = useState(false);

    // Add role inside Share modal
    const [roleId, setRoleId] = useState('');
    const [subjectType, setSubjectType] = useState<'user' | 'group'>('user');
    const [subjectId, setSubjectId] = useState('');
    const [roleSubmitting, setRoleSubmitting] = useState(false);

    // Feedback Dialog state
    const [feedbackOpen, setFeedbackOpen] = useState(false);
    const [feedbackCategory, setFeedbackCategory] = useState<ProjectFeedbackCategory>('improvement');
    const [feedbackRating, setFeedbackRating] = useState<number | null>(null);
    const [feedbackMessage, setFeedbackMessage] = useState('');
    const [feedbackSubmitting, setFeedbackSubmitting] = useState(false);

    const loadShareData = useCallback(async () => {
        setShareLoading(true);
        try {
            const res = await fetch(`/projects/${project.id}/share`, {
                credentials: 'same-origin',
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) return;
            const data = (await res.json()) as ProjectShareData;
            setShareData(data);
            setRoleId((prev) =>
                prev && data.roles.some((r) => String(r.id) === prev)
                    ? prev
                    : data.roles[0]?.id
                      ? String(data.roles[0].id)
                      : '',
            );
        } finally {
            setShareLoading(false);
        }
    }, [project.id]);

    useEffect(() => {
        if (!shareData) return;
        const candidates = subjectType === 'user' ? shareData.users : shareData.groups;
        setSubjectId((prev) => {
            if (prev && candidates.some((item) => String(item.id) === prev)) {
                return prev;
            }
            return candidates[0]?.id ? String(candidates[0].id) : '';
        });
    }, [shareData, subjectType]);

    useEffect(() => {
        if (shareOpen) {
            void loadShareData();
        }
    }, [shareOpen, loadShareData]);

    const handleAccessChange = async (level: ProjectAccessLevel) => {
        if (!canAdminister || accessUpdating || shareData?.access_level === level) return;
        setAccessUpdating(true);
        try {
            const res = await fetch(`/projects/${project.id}/share/access`, {
                method: 'PATCH',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ access_level: level }),
            });
            if (!res.ok) {
                toast.error(t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('projects.share.accessUpdated'));
            await loadShareData();
            router.reload();
        } finally {
            setAccessUpdating(false);
        }
    };

    const handleAssignRole = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!roleId || !subjectId || roleSubmitting) return;
        setRoleSubmitting(true);
        try {
            const res = await fetch(`/projects/${project.id}/roles`, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    project_role_id: Number(roleId),
                    subject_type: subjectType,
                    subject_id: Number(subjectId),
                }),
            });
            if (!res.ok) {
                toast.error(t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('projects.header.personAdded'));
            await loadShareData();
            router.reload();
        } finally {
            setRoleSubmitting(false);
        }
    };

    const handleRemoveRole = async (assignmentId: number) => {
        const res = await fetch(`/projects/${project.id}/roles`, {
            method: 'DELETE',
            credentials: 'same-origin',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ assignment_id: assignmentId }),
        });
        if (!res.ok) {
            toast.error(t('errors.serverErrorTitle'));
            return;
        }
        toast.success(t('projects.header.personRemoved'));
        await loadShareData();
        router.reload();
    };

    const handleCopyLink = async () => {
        const shareUrl =
            typeof window !== 'undefined'
                ? window.location.pathname.startsWith(`/projects/${project.id}`)
                    ? window.location.href
                    : `${window.location.origin}/projects/${project.id}/board`
                : `/projects/${project.id}/board`;
        try {
            await navigator.clipboard?.writeText(shareUrl);
        } catch {
            // Best-effort clipboard copy
        }
        setCopiedLink(true);
        toast.success(t('projects.share.linkCopied'));
        setTimeout(() => setCopiedLink(false), 1800);
    };

    const submitFeedback = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!feedbackMessage.trim() || feedbackSubmitting) return;
        setFeedbackSubmitting(true);
        try {
            const res = await fetch(`/projects/${project.id}/feedback`, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    category: feedbackCategory,
                    rating: feedbackRating,
                    message: feedbackMessage.trim(),
                    page_url: typeof window !== 'undefined' ? window.location.pathname : null,
                }),
            });
            if (!res.ok) {
                toast.error(t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('projects.feedback.submitted'));
            setFeedbackMessage('');
            setFeedbackRating(null);
            setFeedbackCategory('improvement');
            setFeedbackOpen(false);
        } finally {
            setFeedbackSubmitting(false);
        }
    };

    const accessOptions: Array<{
        value: ProjectAccessLevel;
        label: string;
        desc: string;
        icon: typeof Globe;
    }> = [
        {
            value: 'open',
            label: t('projects.share.openLabel'),
            desc: t('projects.share.openDesc'),
            icon: Globe,
        },
        {
            value: 'limited',
            label: t('projects.share.limitedLabel'),
            desc: t('projects.share.limitedDesc'),
            icon: Shield,
        },
        {
            value: 'private',
            label: t('projects.share.privateLabel'),
            desc: t('projects.share.privateDesc'),
            icon: Lock,
        },
    ];

    return (
        <div className="flex flex-wrap items-center gap-1.5" data-testid="project-header-actions">
            <ProjectChatButton projectId={project.id} />
            <Tooltip>
                <TooltipTrigger asChild>
                    <Button
                        type="button"
                        variant="outline"
                        size="icon"
                        onClick={() => setShareOpen(true)}
                        aria-label={t('projects.share.button')}
                        data-testid="project-share-btn"
                        className="size-8 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    >
                        <Share2 className="size-3.5" />
                    </Button>
                </TooltipTrigger>
                <TooltipContent>{t('projects.share.button')}</TooltipContent>
            </Tooltip>

            {canAdminister && (
                <DropdownMenu>
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <DropdownMenuTrigger asChild>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="icon"
                                    aria-label={t('projects.automationMenu.label')}
                                    data-testid="project-automation-menu-btn"
                                    className="size-8 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                                >
                                    <Zap className="size-3.5" />
                                </Button>
                            </DropdownMenuTrigger>
                        </TooltipTrigger>
                        <TooltipContent>{t('projects.automationMenu.label')}</TooltipContent>
                    </Tooltip>
                    <DropdownMenuContent align="end" className="w-48">
                        <DropdownMenuItem asChild data-testid="project-automation-create-rule">
                            <Link href={`/projects/${project.id}/automation/builder`}>
                                <Plus className="h-3.5 w-3.5" />
                                <span>{t('projects.automationMenu.createRule')}</span>
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem asChild data-testid="project-automation-manage-rules">
                            <Link href={`/projects/${project.id}/automation`}>
                                <ListChecks className="h-3.5 w-3.5" />
                                <span>{t('projects.automationMenu.manageRules')}</span>
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem asChild data-testid="project-automation-audit-log">
                            <Link href={`/projects/${project.id}/automation/audit-log`}>
                                <History className="h-3.5 w-3.5" />
                                <span>{t('projects.automationMenu.auditLog')}</span>
                            </Link>
                        </DropdownMenuItem>
                    </DropdownMenuContent>
                </DropdownMenu>
            )}

            <Tooltip>
                <TooltipTrigger asChild>
                    <Button
                        type="button"
                        variant="outline"
                        size="icon"
                        onClick={() => setFeedbackOpen(true)}
                        aria-label={t('projects.feedback.button')}
                        data-testid="project-feedback-btn"
                        className="size-8 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    >
                        <MessageSquarePlus className="size-3.5" />
                    </Button>
                </TooltipTrigger>
                <TooltipContent>{t('projects.feedback.button')}</TooltipContent>
            </Tooltip>

            <Tooltip>
                <TooltipTrigger asChild>
                    <Button
                        type="button"
                        variant="outline"
                        size="icon"
                        onClick={toggleFullscreen}
                        data-testid="project-fullscreen-btn"
                        aria-label={isFullscreen ? t('projects.fullscreen.exit') : t('projects.fullscreen.enter')}
                        className="size-8 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    >
                        {isFullscreen ? <Minimize2 className="size-3.5" /> : <Maximize2 className="size-3.5" />}
                    </Button>
                </TooltipTrigger>
                <TooltipContent>
                    {isFullscreen ? t('projects.fullscreen.exit') : t('projects.fullscreen.enter')}
                </TooltipContent>
            </Tooltip>

            {/* Share Modal */}
            <Dialog open={shareOpen} onOpenChange={setShareOpen}>
                <DialogContent className="max-w-lg" data-testid="project-share-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('projects.share.title', { name: project.name })}</DialogTitle>
                        <DialogDescription>{t('projects.share.desc')}</DialogDescription>
                    </DialogHeader>

                    <div className="space-y-4">
                        <div className="space-y-2">
                            <Label className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('projects.share.accessLevel')}
                            </Label>
                            <div className="grid gap-2">
                                {accessOptions.map((opt) => {
                                    const Icon = opt.icon;
                                    const selected =
                                        (shareData?.access_level ?? project.access_level ?? 'open') === opt.value;
                                    return (
                                        <button
                                            key={opt.value}
                                            type="button"
                                            disabled={!canAdminister || accessUpdating}
                                            onClick={() => void handleAccessChange(opt.value)}
                                            data-testid={`project-share-access-${opt.value}`}
                                            className={`flex items-start gap-3 rounded-lg border p-3 text-left transition-colors ${
                                                selected
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                                                    : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
                                            } ${!canAdminister ? 'cursor-default opacity-80' : 'cursor-pointer'}`}
                                        >
                                            <Icon className="mt-0.5 h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                                            <div className="min-w-0 flex-1">
                                                <div className="flex items-center justify-between gap-2">
                                                    <span className="text-sm font-medium text-[var(--text-primary)]">
                                                        {opt.label}
                                                    </span>
                                                    {selected && <Check className="h-4 w-4 text-[var(--accent-fg)]" />}
                                                </div>
                                                <p className="text-xs text-[var(--text-muted)]">{opt.desc}</p>
                                            </div>
                                        </button>
                                    );
                                })}
                            </div>
                        </div>

                        {canAdminister && shareData && (
                            <form
                                onSubmit={handleAssignRole}
                                className="space-y-2 border-t border-[var(--border-subtle)] pt-3"
                            >
                                <Label className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    {t('projects.header.addPeople')}
                                </Label>
                                <div className="grid gap-2 sm:grid-cols-3">
                                    <Select value={roleId} onValueChange={setRoleId}>
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue placeholder={t('projects.header.selectRole')} />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {shareData.roles.map((r) => (
                                                <SelectItem key={r.id} value={String(r.id)}>
                                                    {r.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>

                                    <Select
                                        value={subjectType}
                                        onValueChange={(val: 'user' | 'group') => {
                                            setSubjectType(val);
                                            const firstId =
                                                val === 'user' ? shareData.users[0]?.id : shareData.groups[0]?.id;
                                            setSubjectId(firstId ? String(firstId) : '');
                                        }}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="user">{t('projects.subjectUser')}</SelectItem>
                                            <SelectItem value="group">{t('projects.subjectGroup')}</SelectItem>
                                        </SelectContent>
                                    </Select>

                                    <Select value={subjectId} onValueChange={setSubjectId}>
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue
                                                placeholder={
                                                    subjectType === 'user'
                                                        ? t('projects.header.selectUser')
                                                        : t('projects.header.selectGroup')
                                                }
                                            />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {subjectType === 'user'
                                                ? shareData.users.map((u) => (
                                                      <SelectItem key={u.id} value={String(u.id)}>
                                                          {u.name}
                                                      </SelectItem>
                                                  ))
                                                : shareData.groups.map((g) => (
                                                      <SelectItem key={g.id} value={String(g.id)}>
                                                          {g.name}
                                                      </SelectItem>
                                                  ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="flex items-center justify-between pt-1">
                                    <Link
                                        href="/organizations/members"
                                        className="text-xs text-[var(--accent-fg)] hover:underline"
                                    >
                                        {t('projects.header.manageAllMembers')}
                                    </Link>
                                    <Button type="submit" size="sm" disabled={roleSubmitting || !roleId || !subjectId}>
                                        <UserPlus className="h-3.5 w-3.5" />
                                        <span>{t('projects.header.addMember')}</span>
                                    </Button>
                                </div>
                            </form>
                        )}

                        <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
                            <Label className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('projects.share.peopleAndGroups')}
                            </Label>
                            {shareLoading && !shareData ? (
                                <p className="text-xs text-[var(--text-muted)]">{t('common.loading')}</p>
                            ) : !shareData || shareData.role_assignments.length === 0 ? (
                                <p className="text-xs text-[var(--text-muted)]">{t('projects.noAssignments')}</p>
                            ) : (
                                <div className="max-h-40 divide-y divide-[var(--border-subtle)] overflow-y-auto rounded-md border border-[var(--border-subtle)]">
                                    {shareData.role_assignments.map((a) => (
                                        <div
                                            key={a.id}
                                            className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                                        >
                                            <div className="flex min-w-0 items-center gap-2">
                                                <Badge variant="primary" className="shrink-0 text-[10px]">
                                                    {a.role_name}
                                                </Badge>
                                                <span className="truncate text-[var(--text-primary)]">
                                                    {a.subject_label}
                                                </span>
                                            </div>
                                            {canAdminister && (
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    size="icon"
                                                    className="h-6 w-6 shrink-0 text-[var(--danger-fg)]"
                                                    onClick={() => void handleRemoveRole(a.id)}
                                                    aria-label={t('common.remove')}
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            )}
                                        </div>
                                    ))}
                                </div>
                            )}
                        </div>

                        <div className="flex justify-end border-t border-[var(--border-subtle)] pt-3">
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={() => void handleCopyLink()}
                                data-testid="project-share-copy-link"
                                className="gap-1.5"
                            >
                                {copiedLink ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                                <span>{copiedLink ? t('common.copied') : t('projects.share.copyLink')}</span>
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            {/* Give Feedback Dialog */}
            <Dialog open={feedbackOpen} onOpenChange={setFeedbackOpen}>
                <DialogContent data-testid="project-feedback-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('projects.feedback.title')}</DialogTitle>
                        <DialogDescription>{t('projects.feedback.desc', { name: project.name })}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitFeedback} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label>{t('projects.feedback.category')}</Label>
                            <Select
                                value={feedbackCategory}
                                onValueChange={(v) => setFeedbackCategory(v as ProjectFeedbackCategory)}
                            >
                                <SelectTrigger data-testid="project-feedback-category">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="improvement">{t('projects.feedback.catImprovement')}</SelectItem>
                                    <SelectItem value="bug">{t('projects.feedback.catBug')}</SelectItem>
                                    <SelectItem value="other">{t('projects.feedback.catOther')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="space-y-1.5">
                            <Label>{t('projects.feedback.rating')}</Label>
                            <div className="flex items-center gap-1">
                                {[1, 2, 3, 4, 5].map((star) => (
                                    <button
                                        key={star}
                                        type="button"
                                        onClick={() => setFeedbackRating((prev) => (prev === star ? null : star))}
                                        data-testid={`project-feedback-star-${star}`}
                                        aria-label={`${star}`}
                                        className="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer"
                                    >
                                        <Star
                                            className={`h-4 w-4 ${
                                                feedbackRating !== null && star <= feedbackRating
                                                    ? 'fill-amber-400 text-amber-400'
                                                    : ''
                                            }`}
                                        />
                                    </button>
                                ))}
                            </div>
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="pf-message">{t('projects.feedback.message')}</Label>
                            <Textarea
                                id="pf-message"
                                value={feedbackMessage}
                                onChange={(e) => setFeedbackMessage(e.target.value)}
                                placeholder={t('projects.feedback.messagePlaceholder')}
                                rows={4}
                                maxLength={2000}
                                required
                                data-testid="project-feedback-message"
                            />
                        </div>

                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setFeedbackOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                disabled={feedbackSubmitting || !feedbackMessage.trim()}
                                data-testid="project-feedback-submit"
                            >
                                {feedbackSubmitting ? t('common.saving') : t('projects.feedback.submit')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );
}
