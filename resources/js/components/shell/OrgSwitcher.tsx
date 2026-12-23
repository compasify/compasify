import { Link, router, usePage } from '@inertiajs/react';
import {
    Bell,
    BookOpen,
    Building2,
    Check,
    ChevronsUpDown,
    Columns3,
    FileCode2,
    GitBranch,
    Lock,
    Settings,
    Shield,
    SlidersHorizontal,
    Sparkles,
    Users,
    UsersRound,
    Webhook,
    Zap,
} from 'lucide-react';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';

export function OrgSwitcher() {
    const { t } = useTranslation();
    const { auth, canAccessAdmin } = usePage<SharedPageProps>().props;
    const activeOrg = auth.activeOrganization;
    const organizations = auth.organizations ?? [];
    const showAdmin = canAccessAdmin !== false;

    if (!activeOrg) return null;

    const handleSwitch = (orgId: number) => {
        if (orgId === activeOrg.id) return;
        router.post(`/organizations/switch/${orgId}`);
    };

    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    data-testid="org-switcher"
                    className="h-8 max-w-[96px] gap-1 px-2 text-xs font-medium sm:max-w-[136px] sm:gap-1.5 sm:px-2.5 2xl:max-w-[180px]"
                >
                    {activeOrg.icon_url ? (
                        <img
                            src={activeOrg.icon_url}
                            alt={activeOrg.name}
                            className="h-4 w-4 shrink-0 rounded-sm object-cover"
                        />
                    ) : (
                        <Building2 className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                    )}
                    <span className="truncate">{activeOrg.name}</span>
                    <ChevronsUpDown className="h-3 w-3 shrink-0 opacity-60" />
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-60">
                <DropdownMenuLabel>{t('nav.switchOrg')}</DropdownMenuLabel>
                {organizations.map((org) => (
                    <DropdownMenuItem
                        key={org.id}
                        onClick={() => handleSwitch(org.id)}
                        data-testid={`switch-org-${org.slug}`}
                    >
                        {org.icon_url ? (
                            <img
                                src={org.icon_url}
                                alt={org.name}
                                className="h-4 w-4 shrink-0 rounded-sm object-cover"
                            />
                        ) : (
                            <Building2 className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                        )}
                        <span className="flex-1 truncate font-medium">{org.name}</span>
                        <span className="text-[11px] uppercase text-[var(--text-muted)]">{org.role}</span>
                        {org.id === activeOrg.id && <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />}
                    </DropdownMenuItem>
                ))}
                <DropdownMenuSeparator />
                <DropdownMenuItem asChild>
                    <Link href="/organizations/settings">
                        <Settings className="h-3.5 w-3.5" />
                        <span>{t('nav.orgSettings')}</span>
                    </Link>
                </DropdownMenuItem>
                {showAdmin && (
                    <DropdownMenuItem asChild>
                        <Link href="/organizations/settings?tab=ai" data-testid="org-menu-ai-settings">
                            <Sparkles className="h-3.5 w-3.5" />
                            <span>{t('nav.aiSettings')}</span>
                        </Link>
                    </DropdownMenuItem>
                )}
                <DropdownMenuItem asChild>
                    <Link href="/organizations/members">
                        <Users className="h-3.5 w-3.5" />
                        <span>{t('nav.orgMembers')}</span>
                    </Link>
                </DropdownMenuItem>
                <DropdownMenuItem asChild>
                    <Link href="/organizations/groups">
                        <UsersRound className="h-3.5 w-3.5" />
                        <span>{t('nav.orgGroups')}</span>
                    </Link>
                </DropdownMenuItem>
                <DropdownMenuItem asChild>
                    <Link href="/organizations/permission-schemes">
                        <Shield className="h-3.5 w-3.5" />
                        <span>{t('nav.permissionSchemes')}</span>
                    </Link>
                </DropdownMenuItem>
                <DropdownMenuItem asChild>
                    <Link href="/organizations/notification-schemes">
                        <Bell className="h-3.5 w-3.5" />
                        <span>{t('nav.notificationSchemes')}</span>
                    </Link>
                </DropdownMenuItem>
                {showAdmin && (
                    <>
                        <DropdownMenuSeparator />
                        <DropdownMenuItem asChild>
                            <Link href="/admin/custom-fields">
                                <SlidersHorizontal className="h-3.5 w-3.5" />
                                <span>{t('nav.customFields')}</span>
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem asChild>
                            <Link href="/admin/field-screens">
                                <Columns3 className="h-3.5 w-3.5" />
                                <span>{t('nav.fieldScreens')}</span>
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem asChild>
                            <Link href="/admin/security-schemes">
                                <Lock className="h-3.5 w-3.5" />
                                <span>{t('nav.securitySchemes')}</span>
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuSeparator />
                        <DropdownMenuItem asChild>
                            <Link href="/admin/automation">
                                <Zap className="h-3.5 w-3.5" />
                                <span>{t('nav.automation')}</span>
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem asChild>
                            <Link href="/admin/integrations">
                                <GitBranch className="h-3.5 w-3.5" />
                                <span>{t('nav.integrations')}</span>
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem asChild>
                            <Link href="/admin/audit-log">
                                <FileCode2 className="h-3.5 w-3.5" />
                                <span>{t('nav.auditLog')}</span>
                            </Link>
                        </DropdownMenuItem>
                        <DropdownMenuItem asChild>
                            <Link href="/admin/webhooks">
                                <Webhook className="h-3.5 w-3.5" />
                                <span>{t('nav.webhooks')}</span>
                            </Link>
                        </DropdownMenuItem>
                    </>
                )}
                <DropdownMenuItem asChild>
                    <a href="/api/v1/docs" target="_blank" rel="noreferrer">
                        <BookOpen className="h-3.5 w-3.5" />
                        <span>{t('nav.apiDocs')}</span>
                    </a>
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
