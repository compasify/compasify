import { ChevronsUpDown } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Command, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import type { GitLabProjectDto } from '@/types/enterprise-integrations';

/** Searches the repositories the GitLab connection can read, so nobody has to type a path. */
export function GitLabRepoPicker({
    instanceId,
    onSelect,
}: {
    instanceId: string;
    onSelect: (repo: GitLabProjectDto) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [search, setSearch] = useState('');
    const [repos, setRepos] = useState<GitLabProjectDto[]>([]);
    const [status, setStatus] = useState<'loading' | 'ready' | 'failed'>('loading');

    useEffect(() => {
        if (!open || !instanceId) return;
        const controller = new AbortController();
        setStatus('loading');
        const timer = setTimeout(async () => {
            try {
                const query = search.trim() ? `?search=${encodeURIComponent(search.trim())}` : '';
                const res = await fetch(`/admin/gitlab-instances/${instanceId}/projects${query}`, {
                    headers: { Accept: 'application/json' },
                    signal: controller.signal,
                });
                if (!res.ok) throw new Error(String(res.status));
                const data = (await res.json()) as { projects: GitLabProjectDto[] };
                setRepos(data.projects);
                setStatus('ready');
            } catch {
                if (!controller.signal.aborted) setStatus('failed');
            }
        }, 250);
        return () => {
            clearTimeout(timer);
            controller.abort();
        };
    }, [open, instanceId, search]);

    const message =
        status === 'loading'
            ? t('common.loading')
            : status === 'failed'
              ? t('enterpriseIntegrations.gitlab.browseReposFailed')
              : repos.length === 0
                ? t('common.noResults')
                : null;

    return (
        // Modal, because the surrounding dialog otherwise blocks scrolling the list with the wheel.
        <Popover modal open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    variant="outline"
                    disabled={!instanceId}
                    className="shrink-0"
                    data-testid="gitlab-repo-picker"
                >
                    {t('enterpriseIntegrations.gitlab.browseRepos')}
                    <ChevronsUpDown className="ml-1 size-3.5 text-[var(--text-muted)]" />
                </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className="w-80 p-0">
                <Command shouldFilter={false}>
                    <CommandInput
                        value={search}
                        onValueChange={setSearch}
                        placeholder={t('enterpriseIntegrations.gitlab.searchRepos')}
                    />
                    <CommandList>
                        {message ? (
                            <p role="status" className="px-3 py-4 text-center text-xs text-[var(--text-muted)]">
                                {message}
                            </p>
                        ) : (
                            repos.map((repo) => (
                                <CommandItem
                                    key={repo.id}
                                    value={String(repo.id)}
                                    onSelect={() => {
                                        onSelect(repo);
                                        setOpen(false);
                                    }}
                                >
                                    <span className="truncate font-mono text-xs">{repo.path_with_namespace}</span>
                                </CommandItem>
                            ))
                        )}
                    </CommandList>
                </Command>
            </PopoverContent>
        </Popover>
    );
}
