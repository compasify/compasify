import { Link, usePage } from '@inertiajs/react';
import { LogOut, Settings, User as UserIcon } from 'lucide-react';
import { clearUnsentEdits, hasUnsentEdits } from '@/components/editor/collab/unsentEditsStore';
import { clearAllCreateDrafts } from '@/components/shell/createDraft';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import { getInitials } from '@/lib/utils';
import type { SharedPageProps } from '@/types/auth';

export function AccountSwitcher() {
    const { t } = useTranslation();
    const { auth } = usePage<SharedPageProps>().props;
    const user = auth.user;

    if (!user) return null;

    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <button
                    type="button"
                    data-testid="account-switcher"
                    className="flex items-center rounded-full focus:outline-none focus:ring-2 focus:ring-[var(--accent-primary)] cursor-pointer"
                >
                    <Avatar className="h-7 w-7">
                        {user.avatar_url && <AvatarImage src={user.avatar_url} alt={user.name} />}
                        <AvatarFallback className="text-[11px]">{getInitials(user.name)}</AvatarFallback>
                    </Avatar>
                </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-60">
                <DropdownMenuLabel className="normal-case tracking-normal">
                    <div className="flex flex-col">
                        <span className="text-sm font-semibold text-[var(--text-primary)]">{user.name}</span>
                        <span className="truncate text-xs font-normal text-[var(--text-muted)]">{user.email}</span>
                    </div>
                </DropdownMenuLabel>
                <DropdownMenuSeparator />
                <DropdownMenuItem asChild>
                    <Link href="/profile">
                        <UserIcon className="h-4 w-4" />
                        <span>{t('nav.profileSettings')}</span>
                    </Link>
                </DropdownMenuItem>
                {user.is_super_admin && (
                    <DropdownMenuItem asChild>
                        <Link href="/admin/system-settings">
                            <Settings className="h-4 w-4" />
                            <span>{t('nav.systemSettings')}</span>
                        </Link>
                    </DropdownMenuItem>
                )}
                <DropdownMenuSeparator />
                <DropdownMenuItem asChild>
                    <Link
                        href="/logout"
                        method="post"
                        as="button"
                        className="w-full text-[var(--danger-fg)]"
                        onBefore={() => !hasUnsentEdits() || window.confirm(t('docs.sync.logoutUnsent'))}
                        onSuccess={() => {
                            clearAllCreateDrafts();
                            void clearUnsentEdits();
                        }}
                    >
                        <LogOut className="h-4 w-4" />
                        <span>{t('nav.logout')}</span>
                    </Link>
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
