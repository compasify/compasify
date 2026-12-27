import {
    Brush,
    AppWindow,
    Database,
    FileSpreadsheet,
    Folder,
    FolderOpen,
    Link2,
    Newspaper,
    PenTool,
    Presentation,
} from 'lucide-react';
import type { PageContentType } from '@/types/docs';
import { DocPageIcon } from '@/components/icons/DocsIcons';

export function PageTypeIcon({
    iconEmoji,
    contentType,
    isOpen = false,
    className = 'h-3.5 w-3.5',
    emojiClassName = 'w-4 shrink-0 text-center text-sm leading-none',
}: {
    iconEmoji?: string | null;
    contentType?: PageContentType | null;
    isOpen?: boolean;
    className?: string;
    emojiClassName?: string;
}) {
    if (iconEmoji) {
        return <span className={emojiClassName}>{iconEmoji}</span>;
    }
    switch (contentType) {
        case 'folder':
            return isOpen ? (
                <FolderOpen className={`${className} shrink-0 text-[var(--accent-fg)]`} />
            ) : (
                <Folder className={`${className} shrink-0 text-[var(--text-muted)]`} />
            );
        case 'database':
            return <Database className={`${className} shrink-0 text-[var(--accent-fg)]`} />;
        case 'whiteboard':
            return <PenTool className={`${className} shrink-0 text-[var(--accent-fg)]`} />;
        case 'spreadsheet':
            return <FileSpreadsheet className={`${className} shrink-0 text-[var(--accent-fg)]`} />;
        case 'design':
            return <Brush className={`${className} shrink-0 text-[var(--accent-fg)]`} />;
        case 'interface':
            return <AppWindow className={`${className} shrink-0 text-[var(--accent-fg)]`} />;
        case 'presentation':
            return <Presentation className={`${className} shrink-0 text-[var(--accent-fg)]`} />;
        case 'smart_link':
            return <Link2 className={`${className} shrink-0 text-[var(--text-muted)]`} />;
        case 'blog_post':
            return <Newspaper className={`${className} shrink-0 text-[var(--text-muted)]`} />;
        default:
            return <DocPageIcon className={`${className} shrink-0`} />;
    }
}
