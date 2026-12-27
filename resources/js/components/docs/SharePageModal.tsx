import { Link } from '@inertiajs/react';
import {
    Check,
    Copy,
    ExternalLink,
    Globe,
    Link2,
    Lock,
    Play,
    SearchCheck,
    ShieldAlert,
    Trash2,
    UserPlus,
    Users,
} from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { refusalText } from '@/components/approvals/refusals';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type {
    DocsGroupSummary,
    PageAccess,
    PageDto,
    PagePublicLinkDto,
    PageShareDto,
    RestrictedAncestorInfo,
} from '@/types/docs';
import type { MentionSearchResponse, MentionUserItem } from '@/types/issue';

type Role = 'viewer' | 'editor';
type SubjectType = 'user' | 'group' | 'project_role';
type ExpiryPreset = 'never' | '7' | '30' | '90';

export function SharePageModal({
    open,
    onOpenChange,
    page,
    shares,
    projectRoles,
    groups = [],
    restrictedAncestor = null,
    initialPublicLinks = [],
    allowPublicLinks = true,
    canManage,
    isGuest = false,
    onAccessChange,
    onSharesChange,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    page: PageDto;
    shares: PageShareDto[];
    projectRoles: { id: number; name: string }[];
    groups?: DocsGroupSummary[];
    restrictedAncestor?: RestrictedAncestorInfo | null;
    initialPublicLinks?: PagePublicLinkDto[];
    allowPublicLinks?: boolean;
    canManage: boolean;
    isGuest?: boolean;
    onAccessChange: (page: PageDto) => void;
    onSharesChange: (shares: PageShareDto[]) => void;
}) {
    const { t, locale } = useTranslation();
    const [activeTab, setActiveTab] = useState<'people' | 'public'>('people');
    const [subjectType, setSubjectType] = useState<SubjectType>('user');
    const [role, setRole] = useState<Role>('viewer');
    const [pickerOpen, setPickerOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [users, setUsers] = useState<MentionUserItem[]>([]);
    const [copied, setCopied] = useState(false);

    // Public links state
    const [publicLinks, setPublicLinks] = useState<PagePublicLinkDto[]>(initialPublicLinks);
    const [linksLoading, setLinksLoading] = useState(false);
    const [linkLabel, setLinkLabel] = useState('');
    const [linkPassword, setLinkPassword] = useState('');
    const [includeSubpages, setIncludeSubpages] = useState(false);
    const [allowSearchIndex, setAllowSearchIndex] = useState(false);
    const [expiryPreset, setExpiryPreset] = useState<ExpiryPreset>('never');
    const [creatingLink, setCreatingLink] = useState(false);
    const [copiedLinkId, setCopiedLinkId] = useState<number | null>(null);

    const canShareRoles = page.scope === 'project' && projectRoles.length > 0;
    const canShareGroups = groups.length > 0;
    const ancestorInfo = restrictedAncestor ?? page.restricted_ancestor ?? null;
    const showRestrictedBanner = Boolean(ancestorInfo || page.has_restricted_ancestor);
    const showPublicLinksTab = canManage && !isGuest;

    useEffect(() => {
        setPublicLinks(initialPublicLinks);
    }, [initialPublicLinks]);

    const fetchPublicLinks = useCallback(async () => {
        if (!showPublicLinksTab) return;
        setLinksLoading(true);
        const res = await docsRequest<{ links?: PagePublicLinkDto[] } | PagePublicLinkDto[]>(
            'GET',
            `/docs/${page.id}/public-links`,
        );
        setLinksLoading(false);
        if (res.ok && res.data) {
            const list = Array.isArray(res.data) ? res.data : (res.data.links ?? []);
            setPublicLinks(list);
        }
    }, [page.id, showPublicLinksTab]);

    useEffect(() => {
        if (!open) return;
        if (activeTab === 'public' && showPublicLinksTab) {
            void fetchPublicLinks();
        }
    }, [open, activeTab, showPublicLinksTab, fetchPublicLinks]);

    useEffect(() => {
        if (!pickerOpen || subjectType !== 'user' || isGuest) return;
        const controller = new AbortController();
        const timer = setTimeout(async () => {
            try {
                const res = await fetch(`/mentions/search?q=${encodeURIComponent(query)}`, {
                    headers: { Accept: 'application/json' },
                    signal: controller.signal,
                });
                if (res.ok) setUsers(((await res.json()) as MentionSearchResponse).users);
            } catch {
                // aborted
            }
        }, 150);
        return () => {
            clearTimeout(timer);
            controller.abort();
        };
    }, [pickerOpen, query, subjectType, isGuest]);

    const setAccess = async (access: PageAccess) => {
        if (access === page.access) return;
        const res = await docsRequest<PageDto>('PATCH', `/docs/${page.id}/access`, { access });
        if (res.ok && res.data) {
            onAccessChange(res.data);
            toast.success(t('docs.share.accessUpdated'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const addShare = async (subjectId: number) => {
        setPickerOpen(false);
        const res = await docsRequest<{ shares: PageShareDto[] }>('POST', `/docs/${page.id}/shares`, {
            subject_type: subjectType,
            subject_id: subjectId,
            role,
        });
        if (res.ok && res.data) {
            onSharesChange(res.data.shares);
            toast.success(t('docs.share.added'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const removeShare = async (share: PageShareDto) => {
        const res = await docsRequest<{ shares: PageShareDto[] }>('DELETE', `/docs/${page.id}/shares/${share.id}`);
        if (res.ok && res.data) onSharesChange(res.data.shares);
        else toast.error(res.message ?? t('docs.errors.generic'));
    };

    const copyLink = async () => {
        try {
            await navigator.clipboard.writeText(new URL(page.url, window.location.origin).toString());
            setCopied(true);
            setTimeout(() => setCopied(false), 1500);
        } catch {
            toast.error(t('docs.errors.generic'));
        }
    };

    const handleCreatePublicLink = async (e: React.FormEvent) => {
        e.preventDefault();
        if (creatingLink || !allowPublicLinks) return;
        setCreatingLink(true);
        let expiresAt: string | null = null;
        if (expiryPreset !== 'never') {
            const d = new Date();
            d.setDate(d.getDate() + Number(expiryPreset));
            expiresAt = d.toISOString();
        }
        const res = await docsRequest<{ link?: PagePublicLinkDto; approval_required?: boolean } & PagePublicLinkDto>(
            'POST',
            `/docs/${page.id}/public-links`,
            {
                label: linkLabel.trim() || null,
                include_subpages: includeSubpages,
                allow_search_index: allowSearchIndex,
                password: linkPassword.trim() || null,
                expires_at: expiresAt,
            },
        );
        setCreatingLink(false);
        if (res.ok && res.data) {
            const created = res.data.link ?? res.data;
            setPublicLinks((prev) => [created, ...prev]);
            setLinkLabel('');
            setLinkPassword('');
            setIncludeSubpages(false);
            setAllowSearchIndex(false);
            setExpiryPreset('never');
            toast.success(t('docs.publicLink.createdToast'));
        } else if (res.data?.approval_required) {
            toast.warning(t('docs.publish.shareNeedsApproval'));
        } else {
            toast.error(res.message ? refusalText(res.message, t) : t('docs.errors.generic'));
        }
    };

    const handleRevokePublicLink = async (linkId: number) => {
        const res = await docsRequest('DELETE', `/docs/${page.id}/public-links/${linkId}`);
        if (res.ok) {
            setPublicLinks((prev) => prev.filter((l) => l.id !== linkId));
            toast.success(t('docs.publicLink.revokedToast'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const copyPublicLinkUrl = async (link: PagePublicLinkDto, plays = false) => {
        const address = new URL(link.url || `/public/docs/${link.token}`, window.location.origin);
        if (plays) address.searchParams.set('play', '1');
        const absolute = address.toString();
        try {
            await navigator.clipboard.writeText(absolute);
            if (plays) toast.success(t('common.copied'));
            else setCopiedLinkId(link.id);
            setTimeout(() => setCopiedLinkId(null), 1500);
        } catch {
            toast.error(t('docs.errors.generic'));
        }
    };

    const accessOptions: { key: PageAccess; icon: React.ReactNode; label: string; desc: string }[] = [
        {
            key: 'public',
            icon: <Globe className="h-4 w-4" />,
            label: t('docs.access.public'),
            desc: page.scope === 'project' ? t('docs.share.publicProjectDesc') : t('docs.share.publicWorkspaceDesc'),
        },
        {
            key: 'private',
            icon: <Lock className="h-4 w-4" />,
            label: t('docs.access.private'),
            desc: t('docs.share.privateDesc'),
        },
    ];

    const peopleContent = (
        <div className="space-y-4">
            {showRestrictedBanner && (
                <div
                    className="flex items-start gap-2 rounded-lg border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] p-3 text-xs text-[var(--warning-fg)]"
                    data-testid="share-inherited-restriction-notice"
                >
                    <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0" />
                    <div className="min-w-0 flex-1 space-y-1">
                        <p className="font-semibold">{t('docs.restrictions.inheritedBadge')}</p>
                        <p>
                            {t('docs.restrictions.inheritedNotice', {
                                title: ancestorInfo?.title ?? t('docs.restrictions.inheritedParentLabel'),
                            })}
                        </p>
                        {ancestorInfo?.url && (
                            <Link href={ancestorInfo.url} className="inline-flex items-center gap-1 underline">
                                {ancestorInfo.title}
                                <ExternalLink className="h-3 w-3" />
                            </Link>
                        )}
                    </div>
                </div>
            )}

            <div className="grid grid-cols-2 gap-2" role="radiogroup" aria-label={t('docs.share.accessLabel')}>
                {accessOptions.map((opt) => (
                    <button
                        key={opt.key}
                        type="button"
                        role="radio"
                        aria-checked={page.access === opt.key}
                        disabled={!canManage}
                        data-testid={`share-access-${opt.key}`}
                        onClick={() => void setAccess(opt.key)}
                        className={`flex cursor-pointer flex-col gap-1 rounded-lg border p-3 text-left disabled:cursor-not-allowed disabled:opacity-70 ${
                            page.access === opt.key
                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        <span className="flex items-center gap-1.5 text-sm font-semibold text-[var(--text-primary)]">
                            {opt.icon}
                            {opt.label}
                        </span>
                        <span className="text-[11px] text-[var(--text-secondary)]">{opt.desc}</span>
                    </button>
                ))}
            </div>

            {canManage && !isGuest && (
                <div className="space-y-2">
                    <Label>{t('docs.share.addPeople')}</Label>
                    <div className="flex flex-wrap items-center gap-2">
                        {(canShareRoles || canShareGroups) && (
                            <Select value={subjectType} onValueChange={(v) => setSubjectType(v as SubjectType)}>
                                <SelectTrigger className="h-9 w-36" data-testid="share-subject-type">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="user">{t('docs.share.subjectUser')}</SelectItem>
                                    {canShareGroups && (
                                        <SelectItem value="group">{t('docs.publicLink.subjectGroup')}</SelectItem>
                                    )}
                                    {canShareRoles && (
                                        <SelectItem value="project_role">{t('docs.share.subjectRole')}</SelectItem>
                                    )}
                                </SelectContent>
                            </Select>
                        )}
                        <Popover open={pickerOpen} onOpenChange={setPickerOpen}>
                            <PopoverTrigger asChild>
                                <Button
                                    type="button"
                                    variant="outline"
                                    className="flex-1 justify-start"
                                    data-testid="share-add-subject"
                                >
                                    {subjectType === 'group' ? (
                                        <Users className="h-4 w-4" />
                                    ) : (
                                        <UserPlus className="h-4 w-4" />
                                    )}
                                    {subjectType === 'user'
                                        ? t('docs.share.pickUser')
                                        : subjectType === 'group'
                                          ? t('docs.publicLink.pickGroup')
                                          : t('docs.share.pickRole')}
                                </Button>
                            </PopoverTrigger>
                            <PopoverContent align="start" className="w-72 p-0">
                                <Command shouldFilter={subjectType !== 'user'}>
                                    <CommandInput
                                        value={query}
                                        onValueChange={setQuery}
                                        placeholder={t('common.search')}
                                    />
                                    <CommandList>
                                        <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                                        <CommandGroup>
                                            {subjectType === 'user'
                                                ? users.map((u) => (
                                                      <CommandItem
                                                          key={u.id}
                                                          value={`${u.name} ${u.email}`}
                                                          onSelect={() => void addShare(u.id)}
                                                      >
                                                          <span className="min-w-0 flex-1">
                                                              <span className="block truncate">{u.name}</span>
                                                              <span className="block truncate text-[11px] text-[var(--text-muted)]">
                                                                  {u.email}
                                                              </span>
                                                          </span>
                                                      </CommandItem>
                                                  ))
                                                : subjectType === 'group'
                                                  ? groups.map((g) => (
                                                        <CommandItem
                                                            key={g.id}
                                                            value={`${g.name} ${g.slug}`}
                                                            onSelect={() => void addShare(g.id)}
                                                        >
                                                            <Users className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                                            <span className="truncate">{g.name}</span>
                                                        </CommandItem>
                                                    ))
                                                  : projectRoles.map((r) => (
                                                        <CommandItem
                                                            key={r.id}
                                                            value={r.name}
                                                            onSelect={() => void addShare(r.id)}
                                                        >
                                                            {r.name}
                                                        </CommandItem>
                                                    ))}
                                        </CommandGroup>
                                    </CommandList>
                                </Command>
                            </PopoverContent>
                        </Popover>
                        <Select value={role} onValueChange={(v) => setRole(v as Role)}>
                            <SelectTrigger className="h-9 w-28" data-testid="share-role">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="viewer">{t('docs.share.roleViewer')}</SelectItem>
                                <SelectItem value="editor">{t('docs.share.roleEditor')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </div>
                </div>
            )}

            <div className="space-y-1">
                <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    {t('docs.share.sharedWith')}
                </p>
                {shares.length === 0 ? (
                    <p className="text-xs text-[var(--text-muted)]">{t('docs.share.noShares')}</p>
                ) : (
                    <ul className="divide-y divide-[var(--border-subtle)]" data-testid="share-list">
                        {shares.map((share) => (
                            <li key={share.id} className="flex items-center gap-2 py-1.5 text-sm">
                                {share.subject_type === 'group' && (
                                    <Users className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                )}
                                <span className="min-w-0 flex-1 truncate text-[var(--text-primary)]">
                                    {share.label}
                                </span>
                                <span className="text-xs text-[var(--text-muted)]">
                                    {share.role === 'editor' ? t('docs.share.roleEditor') : t('docs.share.roleViewer')}
                                </span>
                                {canManage && (
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        className="h-7 w-7 text-[var(--danger-fg)]"
                                        aria-label={t('common.remove')}
                                        onClick={() => void removeShare(share)}
                                    >
                                        <Trash2 className="h-3.5 w-3.5" />
                                    </Button>
                                )}
                            </li>
                        ))}
                    </ul>
                )}
            </div>

            <div className="flex justify-end">
                <Button type="button" variant="outline" onClick={() => void copyLink()}>
                    {copied ? <Check className="h-4 w-4" /> : <Copy className="h-4 w-4" />}
                    {copied ? t('common.copied') : t('docs.share.copyLink')}
                </Button>
            </div>
        </div>
    );

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-h-[85dvh] max-w-xl overflow-y-auto" data-testid="share-page-modal">
                <DialogHeader>
                    <DialogTitle>{t('docs.share.title')}</DialogTitle>
                    <DialogDescription>{t('docs.share.description')}</DialogDescription>
                </DialogHeader>

                {showPublicLinksTab ? (
                    <Tabs value={activeTab} onValueChange={(v) => setActiveTab(v as 'people' | 'public')}>
                        <TabsList className="w-full justify-start">
                            <TabsTrigger value="people" data-testid="share-tab-people">
                                {t('docs.publicLink.tabPeople')}
                            </TabsTrigger>
                            <TabsTrigger value="public" data-testid="share-tab-public">
                                {t('docs.publicLink.tabPublicLinks')}
                            </TabsTrigger>
                        </TabsList>

                        <TabsContent value="people">{peopleContent}</TabsContent>

                        <TabsContent value="public" className="space-y-4">
                            <div>
                                <h3 className="flex items-center gap-1.5 text-sm font-semibold text-[var(--text-primary)]">
                                    <Link2 className="h-4 w-4 text-[var(--accent-fg)]" />
                                    {t('docs.publicLink.title')}
                                </h3>
                                <p className="text-xs text-[var(--text-secondary)]">
                                    {t('docs.publicLink.description')}
                                </p>
                            </div>

                            {!allowPublicLinks ? (
                                <p className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 text-xs text-[var(--text-secondary)]">
                                    {t('docs.publicLink.disabledBySpace')}
                                </p>
                            ) : (
                                <form
                                    onSubmit={(e) => void handleCreatePublicLink(e)}
                                    className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3"
                                >
                                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                                        <Input
                                            value={linkLabel}
                                            maxLength={120}
                                            placeholder={t('docs.publicLink.labelPlaceholder')}
                                            onChange={(e) => setLinkLabel(e.target.value)}
                                            data-testid="public-link-label"
                                        />
                                        <Input
                                            type="password"
                                            value={linkPassword}
                                            maxLength={72}
                                            placeholder={t('docs.publicLink.passwordPlaceholder')}
                                            onChange={(e) => setLinkPassword(e.target.value)}
                                            data-testid="public-link-password"
                                        />
                                    </div>
                                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                                        <div className="flex items-center justify-between rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1.5">
                                            <span className="text-xs text-[var(--text-primary)]">
                                                {t('docs.publicLink.includeSubpages')}
                                            </span>
                                            <Switch
                                                checked={includeSubpages}
                                                onCheckedChange={setIncludeSubpages}
                                                data-testid="public-link-include-subpages"
                                            />
                                        </div>
                                        <div className="flex items-center justify-between rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1.5">
                                            <span className="text-xs text-[var(--text-primary)]">
                                                {t('docs.publicLink.allowSearchIndex')}
                                            </span>
                                            <Switch checked={allowSearchIndex} onCheckedChange={setAllowSearchIndex} />
                                        </div>
                                    </div>
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <div className="flex items-center gap-2">
                                            <Label className="text-xs">{t('docs.publicLink.expiryLabel')}</Label>
                                            <Select
                                                value={expiryPreset}
                                                onValueChange={(v) => setExpiryPreset(v as ExpiryPreset)}
                                            >
                                                <SelectTrigger className="h-8 w-36 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="never">
                                                        {t('docs.publicLink.expiryNever')}
                                                    </SelectItem>
                                                    <SelectItem value="7">{t('docs.publicLink.expiry7d')}</SelectItem>
                                                    <SelectItem value="30">{t('docs.publicLink.expiry30d')}</SelectItem>
                                                    <SelectItem value="90">{t('docs.publicLink.expiry90d')}</SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </div>
                                        <Button
                                            type="submit"
                                            size="sm"
                                            disabled={creatingLink}
                                            data-testid="public-link-create-btn"
                                        >
                                            <Link2 className="h-3.5 w-3.5" />
                                            {t('docs.publicLink.createButton')}
                                        </Button>
                                    </div>
                                </form>
                            )}

                            {linksLoading ? (
                                <p className="text-xs text-[var(--text-muted)]">{t('common.loading')}</p>
                            ) : publicLinks.length === 0 ? (
                                <p className="text-xs text-[var(--text-muted)]">{t('docs.publicLink.empty')}</p>
                            ) : (
                                <ul className="space-y-2" data-testid="public-links-list">
                                    {publicLinks.map((link) => (
                                        <li
                                            key={link.id}
                                            className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-2.5 text-xs"
                                        >
                                            <div className="min-w-0 flex-1 space-y-1">
                                                <div className="flex flex-wrap items-center gap-1.5">
                                                    <span className="truncate font-semibold text-[var(--text-primary)]">
                                                        {link.label || link.url || `/public/docs/${link.token}`}
                                                    </span>
                                                    {link.has_password && (
                                                        <Badge variant="outline" className="text-[10px]">
                                                            <Lock className="h-2.5 w-2.5" />
                                                            {t('docs.publicLink.passwordProtected')}
                                                        </Badge>
                                                    )}
                                                    {link.include_subpages && (
                                                        <Badge variant="primary" className="text-[10px]">
                                                            {t('docs.publicLink.includesSubpagesBadge')}
                                                        </Badge>
                                                    )}
                                                    <Badge variant="default" className="text-[10px]">
                                                        <SearchCheck className="h-2.5 w-2.5" />
                                                        {link.allow_search_index
                                                            ? t('docs.publicLink.indexableBadge')
                                                            : t('docs.publicLink.noindexBadge')}
                                                    </Badge>
                                                </div>
                                                <p className="truncate font-mono text-[11px] text-[var(--text-muted)]">
                                                    {link.url || `/public/docs/${link.token}`}
                                                </p>
                                                {link.expires_at && (
                                                    <p className="text-[11px] text-[var(--text-secondary)]">
                                                        {t('docs.publicLink.expiresAt', {
                                                            date: new Date(link.expires_at).toLocaleDateString(
                                                                locale === 'vi' ? 'vi-VN' : 'en-US',
                                                            ),
                                                        })}
                                                    </p>
                                                )}
                                            </div>
                                            <div className="flex items-center gap-1">
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className="h-7 text-xs"
                                                    onClick={() => void copyPublicLinkUrl(link)}
                                                >
                                                    {copiedLinkId === link.id ? (
                                                        <Check className="h-3 w-3" />
                                                    ) : (
                                                        <Copy className="h-3 w-3" />
                                                    )}
                                                    {copiedLinkId === link.id
                                                        ? t('common.copied')
                                                        : t('docs.share.copyLink')}
                                                </Button>
                                                {page.content_type === 'interface' && (
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        className="h-7 text-xs"
                                                        onClick={() => void copyPublicLinkUrl(link, true)}
                                                    >
                                                        <Play className="h-3 w-3" />
                                                        {t('interface.public.copyPrototype')}
                                                    </Button>
                                                )}
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-7 text-xs text-[var(--danger-fg)]"
                                                    onClick={() => void handleRevokePublicLink(link.id)}
                                                    data-testid={`public-link-revoke-${link.id}`}
                                                >
                                                    {t('docs.publicLink.revoke')}
                                                </Button>
                                            </div>
                                        </li>
                                    ))}
                                </ul>
                            )}
                        </TabsContent>
                    </Tabs>
                ) : (
                    peopleContent
                )}
            </DialogContent>
        </Dialog>
    );
}
