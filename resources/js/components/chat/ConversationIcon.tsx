import { FolderKanban, Hash, Lock, Users } from 'lucide-react';
import type { ChatPerson, ConversationKind } from '@/lib/chat/types';
import { cn } from '@/lib/utils';
import { PersonAvatar } from './PersonAvatar';

const ICONS = { public: Hash, private: Lock, project: FolderKanban, group: Users };

export function ConversationIcon({
    kind,
    people = [],
    className,
}: {
    kind: ConversationKind;
    people?: ChatPerson[];
    className?: string;
}) {
    if (kind === 'direct')
        return <PersonAvatar person={people[0] ?? null} className={cn('size-5 text-[9px]', className)} />;
    const Icon = ICONS[kind];
    return <Icon aria-hidden="true" className={cn('size-4 shrink-0', className)} />;
}
