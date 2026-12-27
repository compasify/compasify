import { Link } from '@inertiajs/react';
import { Download, FileText } from 'lucide-react';
import { useTranslation } from '@/i18n';
import type { ChatFile, IssueCard, PageCard } from '@/lib/chat/types';
import { formatBytes } from '@/lib/docsApi';

const CARD =
    'flex max-w-lg items-center gap-2.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-sm hover:bg-[var(--bg-hover)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none';

export function ReferenceCards({ issues, pages }: { issues: IssueCard[]; pages: PageCard[] }) {
    const { t } = useTranslation();
    if (issues.length === 0 && pages.length === 0) return null;
    return (
        <div className="mt-1.5 space-y-1.5">
            {issues.map((issue) => (
                <Link key={`issue-${issue.id}`} href={issue.url} className={CARD} data-testid="chat-issue-card">
                    <span className="shrink-0 font-mono text-xs text-[var(--text-muted)]">{issue.key}</span>
                    <span className="min-w-0 flex-1 truncate font-medium">{issue.summary}</span>
                    <span className="shrink-0 rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--text-secondary)]">
                        {issue.status.name}
                    </span>
                    <span className="hidden max-w-28 shrink-0 truncate text-xs text-[var(--text-muted)] sm:block">
                        {issue.assignee?.name ?? t('chat.unassigned')}
                    </span>
                </Link>
            ))}
            {pages.map((page) => (
                <Link key={`page-${page.id}`} href={page.url} className={CARD} data-testid="chat-page-card">
                    {page.emoji ? (
                        <span aria-hidden="true">{page.emoji}</span>
                    ) : (
                        <FileText className="size-4 shrink-0" />
                    )}
                    <span className="min-w-0 flex-1 truncate font-medium">{page.title || t('chat.untitledPage')}</span>
                </Link>
            ))}
        </div>
    );
}

const SHOWN_IMAGES = new Set(['image/png', 'image/jpeg', 'image/gif', 'image/webp']);

export function FileCards({ files }: { files: ChatFile[] }) {
    const { t } = useTranslation();
    if (files.length === 0) return null;
    return (
        <div className="mt-1.5 flex flex-wrap items-start gap-2">
            {files.map((file) =>
                SHOWN_IMAGES.has(file.mime_type) ? (
                    <a
                        key={file.id}
                        href={file.url}
                        target="_blank"
                        rel="noreferrer"
                        className="block overflow-hidden rounded-md border border-[var(--border-default)]"
                    >
                        {/* A fixed height keeps the list still while pictures load. */}
                        <img
                            src={file.url}
                            alt={file.filename}
                            loading="lazy"
                            className="h-48 max-w-full object-contain"
                        />
                    </a>
                ) : (
                    <a
                        key={file.id}
                        href={`${file.url}?download=1`}
                        className={`${CARD} w-72`}
                        aria-label={t('chat.downloadFile', { name: file.filename })}
                    >
                        <FileText className="size-5 shrink-0 text-[var(--text-muted)]" />
                        <span className="min-w-0 flex-1">
                            <span className="block truncate font-medium">{file.filename}</span>
                            <span className="text-xs text-[var(--text-muted)]">{formatBytes(file.size_bytes)}</span>
                        </span>
                        <Download className="size-4 shrink-0 text-[var(--text-muted)]" />
                    </a>
                ),
            )}
        </div>
    );
}
