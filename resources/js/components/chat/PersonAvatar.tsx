import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import type { ChatPerson } from '@/lib/chat/types';
import { cn, getInitials } from '@/lib/utils';

export function PersonAvatar({
    person,
    className,
}: {
    person: Pick<ChatPerson, 'name' | 'avatar_url'> | null;
    className?: string;
}) {
    return (
        <Avatar className={cn('size-9 rounded-md text-xs', className)} aria-hidden="true">
            {person?.avatar_url && <AvatarImage src={person.avatar_url} alt="" />}
            <AvatarFallback className="rounded-md bg-[var(--accent-subtle)] text-[length:inherit] text-[var(--accent-fg)]">
                {getInitials(person?.name)}
            </AvatarFallback>
        </Avatar>
    );
}
