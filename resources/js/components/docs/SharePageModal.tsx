import { Check, Copy, Globe, Lock, Trash2, UserPlus } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { PageAccess, PageDto, PageShareDto } from '@/types/docs';
import type { MentionSearchResponse, MentionUserItem } from '@/types/issue';

type Role = 'viewer' | 'editor';

export function SharePageModal({
    open,
    onOpenChange,
    page,
    shares,
    projectRoles,
    canManage,
    onAccessChange,
    onSharesChange,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    page: PageDto;
    shares: PageShareDto[];
    projectRoles: { id: number; name: string }[];
    canManage: boolean;
    onAccessChange: (page: PageDto) => void;
    onSharesChange: (shares: PageShareDto[]) => void;
}) {
    const { t } = useTranslation();
    const [subjectType, setSubjectType] = useState<'user' | 'project_role'>('user');
    const [role, setRole] = useState<Role>('viewer');
    const [pickerOpen, setPickerOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [users, setUsers] = useState<MentionUserItem[]>([]);
    const [copied, setCopied] = useState(false);
    const canShareRoles = page.scope === 'project' && projectRoles.length > 0;

    useEffect(() => {
        if (!pickerOpen || subjectType !== 'user') return;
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
    }, [pickerOpen, query, subjectType]);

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

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-lg" data-testid="share-page-modal">
                <DialogHeader>
                    <DialogTitle>{t('docs.share.title')}</DialogTitle>
                    <DialogDescription>{t('docs.share.description')}</DialogDescription>
                </DialogHeader>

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

                {canManage && (
                    <div className="space-y-2">
                        <Label>{t('docs.share.addPeople')}</Label>
                        <div className="flex flex-wrap items-center gap-2">
                            {canShareRoles && (
                                <Select
                                    value={subjectType}
                                    onValueChange={(v) => setSubjectType(v as 'user' | 'project_role')}
                                >
                                    <SelectTrigger className="h-9 w-32">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="user">{t('docs.share.subjectUser')}</SelectItem>
                                        <SelectItem value="project_role">{t('docs.share.subjectRole')}</SelectItem>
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
                                        <UserPlus className="h-4 w-4" />
                                        {subjectType === 'user' ? t('docs.share.pickUser') : t('docs.share.pickRole')}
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
                                    <span className="min-w-0 flex-1 truncate text-[var(--text-primary)]">
                                        {share.label}
                                    </span>
                                    <span className="text-xs text-[var(--text-muted)]">
                                        {share.role === 'editor'
                                            ? t('docs.share.roleEditor')
                                            : t('docs.share.roleViewer')}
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
            </DialogContent>
        </Dialog>
    );
}
